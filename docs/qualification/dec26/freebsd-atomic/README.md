# Verify guest media before publication

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Separate staging deadline](../freebsd-stage/)

## Failure and change

Two earlier workflows timed out while transferring the same FreeBSD
DVD in the block isolation step
([first job](https://github.com/jordanhubbard/agentos/actions/runs/52001058757/job/160783034454),
[second job](https://github.com/jordanhubbard/agentos/actions/runs/52004601832/job/160793380836)).
Those branches lacked the [staging change](https://github.com/jordanhubbard/agentos/pull/529).
A [third job](https://github.com/jordanhubbard/agentos/actions/runs/52007258787/job/160801899435)
reached only 0.5% in nearly 28 minutes. FreeBSD CI now asks curl
to abandon transfers below 65,536 bytes/s for 120 seconds.
On its base c9e8b9c1 a [bad override](before.log.gz) failed SHA-256
verification with [exit 1](before.rc) but had already redirected a
working DVD symlink to [the invalid file](before.link).

The [acquisition executor](../../../../xtask/src/cmd_fetch_guest.rs)
now gives each curl invocation a distinct file in the selected cache.
It limits protocols to HTTPS, allows two retries on transient errors,
and sets a 30-second connection timeout. The workflow retains a
60-minute staging limit. The transfer can still exceed it. Each
download is checked against configured digests before claiming its
cache name without overwriting another publisher. A stage validates
the actual candidate copy or link before a same-filesystem rename.
A concurrent winner must pass the stage checks too.

This provides atomic path replacement on the Linux lab filesystem.
It does not guarantee power-loss durability, pin unpinned recipes,
prevent host writes through a symlink or serialize downstream kernel
extraction. Keep independent output directories for concurrent builds.
A corrupt existing cache file fails validation and is left in place.
Use a fresh AGENTOS_ISO_DIR and output directory for a new download.
An abrupt process kill can leave temporary files behind.

## Tests

The [loopback test](../../../../xtask/tests/media_stage.rs) uses a
temporary OpenSSL server, a generated certificate, real curl and
the guest profile CLI. Its miniature profile tests acquisition only.
The [run](https.log.gz) rejected bad bytes with no cache entry or stage,
exhausted three attempts on incomplete bodies and recovered on the
second attempt of a fresh transfer. It used a one-second low-speed
timeout. The CLI staged again after the server stopped.
Cache corruption was detected. After conversion to a regular copy,
a changed cache left it intact and corrupting the copy failed validation.
The [Rust suite](final-unit.log.gz) passed 552 tests with 25 ignored.
Unit cases include interrupted fills, interleaved publishers, malformed
cache names and failure of either SHA-256 or SHA-512. The
[host suite](host-final.log.gz) passed.

The real [FreeBSD profile](../../../../guest-profiles/freebsd.toml)
used the existing local 4,121,202,688-byte DVD. Both [link](symlink-valid.log.gz)
and [copy](copy-valid.log.gz) matched the ISO pin and extracted kernel
digest. The [four failures](final.txt) preserved the device, inode and
size of each destination. Each rejection used a different source from
the valid DVD. [Link to link](symlink-0-reject.log.gz),
[link to copy](symlink-1-reject.log.gz), [copy to link](copy-0-reject.log.gz)
and [copy to copy](copy-1-reject.log.gz) all failed SHA-256.
No ISO or private TLS keys are in this evidence.

On QEMU virt AArch64 the [cached fetch](fetch-guest.log.gz) preceded
eight [block](test-block-isolation.log.gz) and eight
[network](test-network-isolation.log.gz) expected VMM faults.
Both [authority checks](test-virtualizer-authority.log.gz) passed.
See [start times](order.txt) and [exit codes](status.txt).
Host-side cache and copy checks changed during the block run and
the optional curl timeout was added during the network run. These
probes used already staged media with unchanged VMM and guest code.
The final CLI was tested separately over loopback. These runs do
not establish hosted mirror speed or physical device isolation.

## Reproduction

Use the [four-board lab setup](../../runbook.md), curl, bsdtar,
OpenSSL, and an existing verified DVD. Set REMOTEOS_SDL_BIN to the
[pinned operator build](../cm5-join/remoteos-sdl.digest) for test-host.
The loopback test uses no external media. The DVD exercise needs
space for a second copy. Use a fresh directory for each run.

    make GUEST_OS=none test-guest-media-stage
    cargo test --locked --offline -p xtask --lib
    make test-host
    ISO="$HOME/.cache/agentos/isos/FreeBSD-15.0-RELEASE-arm64-aarch64-dvd1.iso"
    W=$(mktemp -d)
    mkdir "$W/empty" "$W/out"
    printf 'invalid DVD\n' >"$W/bad.iso"
    ln -s "$ISO" "$W/out/freebsd-15.0-aarch64.iso"

For the original failure on c9e8b9c1 set AGENTOS_FREEBSD_IMAGE to
the bad file, run the CLI below once and read the staged link. For
the revised build run the following with a fresh W as above. Both
bad commands per iteration must fail with a digest mismatch.

    for copy in 0 1; do
        AGENTOS_ISO_DIR="$W/empty" AGENTOS_COPY_ISOS=$copy AGENTOS_FREEBSD_IMAGE="$ISO" cargo xtask fetch-guest --profile freebsd.toml --output-dir "$W/out"
        for mode in 0 1; do
            stat -c '%d:%i %s' "$W/out/freebsd-15.0-aarch64.iso"
            AGENTOS_COPY_ISOS=$mode AGENTOS_FREEBSD_IMAGE="$W/bad.iso" cargo xtask fetch-guest --profile freebsd.toml --output-dir "$W/out" && exit 1
            stat -c '%d:%i %s' "$W/out/freebsd-15.0-aarch64.iso"
        done
        sha256sum "$W/out/freebsd-15.0-aarch64.iso" "$W/out/freebsd-15.0-aarch64-kernel"
    done

The QEMU suite uses its ordinary build directory.

    make fetch-guest GUEST_OS=freebsd
    taskset -c 0-7 make test-block-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-7 make test-network-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-7 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120

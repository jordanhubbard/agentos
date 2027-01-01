# Bounded guest source stamp reads

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Acceptance criteria](criteria.txt) · [Inputs](versions.txt)

With the actual FreeBSD 15.0 AArch64 DVD in cache, a named pipe at
the kernel's .source path stopped staging **after** the DVD hash passed.
The [original command](before.log) reached its 22-second external
timeout waiting for a writer. The [same command](after.log) now exits
1 with the offending path. The pipe remained in place and the private
kernel copy still matched the profile digest.

The [fetcher](../../../../xtask/src/cmd_fetch_guest.rs) shares the
check across seven stamp readers, including GPT, ext4, raw image
conversion, initramfs and Arm kernel recipes. When consulting a stamp
it rejects links and nonregular files. It checks the size before and
after opening and reads at most the expected identity length plus one
byte. Unix opens use O_NOFOLLOW and O_NONBLOCK. Missing or mismatched
regular stamps retain each recipe's cache miss behavior. An existing
configured guest disk still requires a matching recipe for reuse.

The stamp is a cache hint. FreeBSD still requires both the DVD and
kernel hashes. The normal ISO staging symlink is supported. The build
host, directory hierarchy and storage remain trusted. Stalled storage,
concurrent directory replacement and modification after verification
are outside this check. Use a private output directory. If a stamp is
invalid, preserve that directory for inspection and rebuild in a fresh
one. Preserve any writable guest disks separately.

## Reproduction

Use the [four-board setup](../../dec27/freebsd-cache/) with the
verified DVD already in the ISO cache and no override variables. Run
the following on the recorded parent and again on this revision with
a new temporary directory, from the repository root.

    make fetch-guest GUEST_OS=freebsd
    lab=$(mktemp -d)
    k=freebsd-15.0-aarch64-kernel
    cp "_build/guest-images/$k" "$lab/"
    mkfifo "$lab/$k.source"
    timeout -k 3 22 cargo xtask fetch-guest --profile freebsd.toml --output-dir "$lab"
    test -p "$lab/$k.source"
    sha256sum "$lab/$k" "_build/guest-images/$k"

The [unit tests](unit.gz) cover missing stamps, exact matches, stale
or invalid bytes, a sparse 1 GiB file, a directory and live and dangling
links. The [real kernel test](test-freebsd-kernel-stage.gz) rejects a
link even when its target contains the right identity, rejects the pipe,
checks the kernel modification time, rebuilds a stale stamp and detects
kernel corruption with a matching stamp. [TLS fault injection](test-guest-media-stage.gz)
and a [full DVD resume](test-freebsd-dvd-resume.gz) at byte 3,221,225,472
passed on loopback. [Ordinary staging](stage.gz) passed from cache.
The [Rust suite](tests.gz) passed 684 tests, with 71 ignored. The
[host tests](host.gz) passed. Run the media tests separately since
they require additional tools, local media and scratch storage.

    cargo fmt -p xtask -- --check
    cargo test --locked --offline -p xtask --lib cmd_fetch_guest::
    taskset -c 16-23 make GUEST_OS=none test-freebsd-kernel-stage test-guest-media-stage test-freebsd-dvd-resume
    AGENTOS_MEDIA_STALL_SECONDS=120 make fetch-guest GUEST_OS=freebsd
    taskset -c 24-30 cargo test --locked --offline -p xtask
    taskset -c 24-30 make test-host BUILD_TMP_DIR="$(mktemp -d)"

## Isolation checks

The [block](test-block-isolation.gz) and [network](test-network-isolation.gz)
runs each observed eight expected VMM data faults. The two
[authority tests](test-virtualizer-authority.gz) rejected spoofed
attachments and accepted assigned clients. These probes use QEMU Arm
virt and exercise the pre-execution boundary. No hardware claim follows.

    taskset -c 0-15 make test-block-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-network-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120

## Hosted dependency

The [earlier hosted run on PR 646](https://github.com/jordanhubbard/agentos/actions/runs/52298337166/job/161740316390)
missed the DVD cache and timed out connecting to archive.freebsd.org
three times. Its [log extract](hosted.log) and [step results](hosted.json)
show nine independent Buildroot checks passed and the full job failed.
This revision keeps the original URL, SHA-256, CI steps and deadlines.
Cold hosted acquisition still requires a reachable archive or a verified
default-branch cache for the same profile.

## Guest session

The [FreeBSD 15.0-RELEASE GENERIC arm64 boot](e2e.gz) used a single
vCPU, 512 MiB guest RAM, the DVD root and temporary writable mounts.
The console prompt appeared at 133,781 ms and the probe completed
at 137,362 ms. The [SSH transcript](session/terminal.log.gz) shows
PID 1, multi-user boot, root on ttyu0, file and process checks, three
gateway replies out of three, DNS and installation, use and removal
of cmark 0.31.1. See the [commands and result](session/).
This is an ephemeral QEMU session. It does not validate installation
on a physical target or persistence across reboot.

    timeout -k 25 2100 taskset -c 0-15 make e2e-freebsd15 QEMU_TEST_TIMEOUT=1800 QEMU_TEST_SSH_PORT=15281

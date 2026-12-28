# Bounded FreeBSD DVD staging

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Preflight](criteria.txt) · [Host tools and base](versions.txt) ·
[Measured DVD](media.txt) · [Recipe](../../../../guest-profiles/freebsd.toml)

## Failure and fix

The [original download](before.gz) consumed all 21 bytes of a
20-byte-budget TLS fixture and rejected the digest only afterwards.
To reproduce, apply the decompressed [test patch](probe.patch.gz) with
git apply in a separate checkout at the first line of versions.txt.
Run the small TLS test below. This patch permits the profile field
and adds the oversized responses without enforcing the limit.

The [fetcher](../../../../xtask/src/cmd_fetch_guest.rs) now gives curl
a transfer ceiling and limits the size of a regular file writable by
the Linux curl process. Only the child receives the reduced hard and
soft limits. A stricter inherited soft limit wins. The absolute file
offset matters when a valid prefix already occupies disk and a server
streams a chunked suffix. The caller still checks the size before
copying local media and checks the candidate and digest before
publication. Local source files and directories must remain trusted
and stable during staging. Simultaneous downloads and copies can
consume separate allocations. This is no aggregate disk quota.

The [profile documentation](../../../guest-profiles.md) covers other
hosts and recipes. The new FreeBSD ceiling equals the byte length of
the locally verified DVD. The URL, full SHA-256, kernel pin, retry
budget and CI deadlines remain unchanged. The profile content change
gives the existing GitHub Actions cache key a new hash.

## Observations

* The [loopback test](test-guest-media-stage.gz) retained the temporary
  inodes outside the private cache. The oversized response with a
  declared length wrote zero bytes without a watchdog. After a 10-byte
  partial transfer, an 11-byte chunked range reply stopped at 20 bytes
  total. Neither case published a cache entry or a staged file.
  [Both transfers with watchdog](watchdog.gz) also passed.
* The [real DVD over local TLS](test-freebsd-dvd-resume.gz) stopped
  after 3,221,225,472 bytes, requested the remaining 899,977,216 bytes
  and passed the complete hash at cache and stage. See also the
  [initial run](initial-resume.gz), [ordinary cached acquisition](fetch-guest.gz)
  and [kernel mutation tests](test-freebsd-kernel-stage.gz).
* [Host regressions](host.gz) and the [xtask suite](tests.gz)
  include coverage for malformed limits and pre-copy refusal with
  otherwise matching digests.

## Reproduction

Use the four-board SDK, Linux, OpenSSL, curl, QEMU and a private build
directory. Place the pinned DVD in the ISO cache, leave source overrides
unset and reserve at least 4 GiB of scratch space for the loopback copy.

```sh
cargo fmt -p xtask -- --check
cargo test --locked --offline -p xtask
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none test-guest-media-stage test-freebsd-dvd-resume test-freebsd-kernel-stage
AGENTOS_MEDIA_STALL_SECONDS=120 make fetch-guest GUEST_OS=freebsd
taskset -c 0-15 make -j1 test-block-isolation test-network-isolation test-virtualizer-authority QEMU_TEST_TIMEOUT=120
```

## Local and hosted coverage

All 18 local QEMU Arm virt probes passed. The [block](test-block-isolation.gz)
and [network](test-network-isolation.gz) tests each verified eight expected
VMM data faults. Both [authority probes](test-virtualizer-authority.gz)
rejected spoofed attachments and accepted assigned clients. These are
pre-execution checks with Buildroot and FreeBSD on the emulator. The
Rust suite passed 686 tests with 74 ignored. The three named media
tests ran separately. None of these results qualifies physical hardware.

The [earlier PR 650 job](https://github.com/jordanhubbard/agentos/actions/runs/52307657033/job/161771400235)
had no cached DVD and timed out connecting to archive.freebsd.org
three times. Its [logs](hosted.log) and [steps](hosted.json) show all
nine independent Buildroot probes passed and the job failed. A working
archive connection or a populated matching default-branch cache is
still needed to exercise hosted FreeBSD. The byte limit cannot restore
connectivity.

# Bounded cache fill for the pinned FreeBSD 15.0 DVD

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Acceptance](criteria.txt) · [Base and tools](versions) ·
[Guest recipe](../../../../guest-profiles/freebsd.toml) ·
[Downloader](../../../../xtask/src/cmd_fetch_guest.rs)

The [parent's hosted job](https://github.com/jordanhubbard/agentos/actions/runs/52387598248/job/162045306707)
[exhausted all three connection attempts](parent-timeouts.txt).
An empty cache prevents the FreeBSD half of the isolation tests from
running even when all independent Buildroot probes succeed.

The profile retains its archive.freebsd.org URL. CI opts into a fixed
[FreeBSD archive mirror](https://ftpmirror.your.org/pub/FreeBSD-Archive/old-releases/ISO-IMAGES/15.0/)
for the same 4,121,202,688-byte DVD. This is a second external source
of untrusted bytes. The SHA-256 in the repository remains authoritative.
The option applies only to this exact origin, size bound and digest
when the bounded transfer watchdog is active.

On a cache miss the downloader starts at the original URL. Only an
initial connection failure or timeout (curl 7 or 28, HTTP 000, empty
private file) permits switching. The two remaining attempts use the
same mirror. No cross-source resumption. A server response, certificate
error, range inconsistency or digest mismatch cannot activate the mirror.
All attempts share the existing three-try limit and 60-minute staging
deadline. Cache publication still requires digest verification. Existing
overrides, cache entries, staged files and kernel checks retain their
validation paths. No media or credentials are committed.

## Reproduce

Use the [build setup](../../runbook.md), a populated Cargo cache,
OpenSSL and curl on Linux. The first test needs no public network.
For a fresh cache test, use a clean build tree with no pre-staged
FreeBSD files or media overrides. Allow at least 5 GiB of free space.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
cargo test --locked --offline -p xtask --lib cmd_fetch_guest::
make GUEST_OS=none test-guest-media-stage
export AGENTOS_ISO_DIR="$(mktemp -d)"
AGENTOS_MEDIA_STALL_SECONDS=120 AGENTOS_FREEBSD_CACHE_MIRROR=1 \
  timeout -k 15 3600 make fetch-guest GUEST_OS=freebsd
make GUEST_OS=none test-freebsd-dvd-resume
make GUEST_OS=none test-freebsd-kernel-stage
make -j1 test-block-isolation test-network-isolation test-virtualizer-authority QEMU_TEST_TIMEOUT=120
```

The [first test failure](mirror1.gz) occurred with stderr redirected
to a file under an eight-byte file limit. With a pipe the
[second run](mirror2.gz) reached the digest assertion. The generic
fixture checked SHA-512 first. The revised fixture uses the DVD's
SHA-256-only policy and routes curl diagnostics to the null device
for that tiny limit. The [24 tests](mirror3.gz) include real curl
over private Unix sockets, an absent origin, TLS and matched and
tampered eight-byte responses. The [loopback transfer](test-guest-media-stage.gz),
[full DVD range resumption](test-freebsd-dvd-resume.gz) and
[kernel tampering tests](test-freebsd-kernel-stage.gz) used local
fixtures and previously cached media. Hosted acceptance requires a
successful workflow including all isolation and tampering steps.

## Hosted acceptance

All 24 checks passed on [19ef83c1](https://github.com/jordanhubbard/agentos/commit/19ef83c1d6326b9f39d5dec5d9c9f59c9fa30434).
The [Ubuntu job](https://github.com/jordanhubbard/agentos/actions/runs/52389799943/job/162052748511)
missed the DVD cache. The primary connection timed out after 30,002 ms.
Attempt two started at offset zero on the mirror. Verified staging
completed in 61 seconds including that timeout. The [selected log
lines](hosted.txt) and [step results](hosted.json) show guest I/O,
eight block faults, eight network faults, two rejected attachment
attempts and the kernel tampering test. The default-branch cache save
and failure-only Buildroot fallback were both inapplicable on this
successful PR job. The primary archive remains an availability risk.

## Local regressions and independent download

The [host and xtask suites](host.gz), [47-check OS gate](gate.gz),
[eight block](test-block-isolation.gz), [eight network](test-network-isolation.gz)
and [two attachment](test-virtualizer-authority.gz) checks passed.
The QEMU runs used the [previously cached media](local.sha256).
These probes test Arm virt guest mappings and administrative IPC.
They do not establish physical DMA isolation.

An [independent curl transfer](direct.txt) to disposable storage hit
its local 1,800-second cutoff at byte 3,240,345,465. A range request
returned HTTP 206 for the remaining 880,857,223 bytes. The complete
file matched the pinned SHA-256 and compared byte for byte with the
original cache. Using only that newly downloaded DVD in a fresh cache,
[extraction into an empty directory](staged.gz) reproduced the kernel
digest. This manual transfer used separate limits from the hosted job.

```sh
work=$(mktemp -d)
iso=FreeBSD-15.0-RELEASE-arm64-aarch64-dvd1.iso
mirror=https://ftpmirror.your.org/pub/FreeBSD-Archive/old-releases/ISO-IMAGES/15.0/$iso
mkdir "$work/cache" "$work/output"
rc=0
curl --disable -fsS --proto '=https' --connect-timeout 10 --max-time 1800 \
  --max-filesize 4121202688 -o "$work/dvd" "$mirror" || rc=$?
if test "$rc" = 28
then
  curl --disable -fsS --proto '=https' --connect-timeout 30 --max-time 1700 \
    --max-filesize 4121202688 --continue-at - -o "$work/dvd" "$mirror" || exit 1
elif test "$rc" != 0
then
  exit "$rc"
fi
echo "e9888362093d7d78911773340b39880657199cc69d955c59a0dfff40447d50d4  $work/dvd" | sha256sum -c || exit 1
cmp "$work/dvd" "$HOME/.cache/agentos/isos/$iso" || exit 1
ln "$work/dvd" "$work/cache/$iso"
AGENTOS_ISO_DIR="$work/cache" cargo xtask fetch-guest --profile freebsd.toml --output-dir "$work/output"
echo "d9878f095ce43d2bd0b0c75ae3085f67ecc74ec9f6e58a0d8c3e4fa29630f597  $work/output/freebsd-15.0-aarch64-kernel" | sha256sum -c
```

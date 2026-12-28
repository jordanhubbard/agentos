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

# Continuing a pinned download across short HTTP ranges

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Scope](criteria.txt) · [Base and tools](versions.txt) ·
[Fetcher](../../../../xtask/src/cmd_fetch_guest.rs) ·
[TLS tests](../../../../xtask/tests/media_stage.rs)

## Failure and correction

After an interrupted GET the server can honor an open-ended range
request by returning only a portion of the remaining bytes. The
[original run](before-test-guest-media-stage.gz) stopped after receiving
bytes 0–3 then 4–10 of the 20-byte fixture. The second transfer was
a successful 206. The complete digest rejected the 11-byte file and
the third attempt was unused. To reproduce at the base revision apply
the decompressed [test-only patch](probe.patch.gz) with git apply in
a disposable checkout and run the small TLS test below.

With the watchdog enabled and a digest pin, the fetcher now reads
the most recent response's Content-Range through
[curl write-out](https://curl.se/docs/manpage.html#-w). This needs
curl 7.84.0 or newer for resumed 206 responses. It checks the actual
file size, forward progress, inclusive end, requested offset and any
advertised total against the profile ceiling. If more bytes remain
and an attempt is available, the next request starts at the private
file's actual length. A total of * supplies no continuation hint.
The full digest is still mandatory before publication. The original
URL, two retries, transfer ceiling, 60-minute staging deadline and
probe timeouts are unchanged.

## Results

The first implementation [failed the overflow regression](run-test-guest-media-stage.gz).
A file-size limit can terminate curl before it emits status metadata.
The missing-status error now retains the ISO download failure category.
The [rerun](second-test-guest-media-stage.gz) and final tests passed.

* [Small TLS fixture](final-test-guest-media-stage.gz) exercised
  inconsistent range length, partial progress on the third attempt,
  oversized data, changed bytes, ignored ranges, last-byte recovery
  and an interrupted response followed by two successful ranges.
  Failed acquisitions must leave no published cache entry or stage.
* [Pinned DVD over loopback TLS](final-test-freebsd-dvd-resume.gz)
  verified the actual 4,121,202,688-byte image. The server cut the
  initial transfer at 3,221,225,472 bytes, capped the next response at
  67,108,864 bytes and served the final 832,868,352 bytes from offset
  3,288,334,336. The test verifies the full profile digest before
  serving and checks publication through the real guest CLI.
* [Kernel extraction](final-test-freebsd-kernel-stage.gz) checked fresh
  and cached artifacts, size limits and corruption.
* [Host checks](host.gz) passed, including 694 xtask tests and 94 ignored
  by default. The Make targets explicitly run the three media tests.

## Reproduction

Follow the [QEMU lab setup](../../runbook.md). Put the pinned DVD in the
ISO cache, leave the media override variables unset and allow at least
4 GiB of extra scratch space. The small TLS test needs no DVD. The
full transfer uses the cached bytes and disposable local credentials.
The .gz logs have matching .rc files. The .time files give elapsed
seconds for each timed Make invocation.

```sh
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
for t in test-guest-media-stage test-freebsd-dvd-resume test-freebsd-kernel-stage
do
    taskset -c 29-31 make -j1 GUEST_OS=none "$t"
done
for t in test-block-isolation test-network-isolation test-virtualizer-authority
do
    taskset -c 0-15 make -j1 "$t" QEMU_TEST_TIMEOUT=120
done
```

## Hosted blocker

An [earlier hosted job](https://github.com/jordanhubbard/agentos/actions/runs/52350137698/job/161916868314)
failed before it could download any bytes. Its [steps](hosted.json)
and [log extract](hosted.log) show three connection timeouts and
nine passing Buildroot fallback probes. The [lab origin check](origin.txt)
also failed over both address families. This range change only applies
after a response arrives. Hosted validation of the current FreeBSD
checks still needs archive connectivity or a matching cache entry.

## Local isolation regressions

All 18 Arm virt QEMU probes passed using the local cache. Both
Buildroot and FreeBSD exercised four expected [block faults](local-test-block-isolation.gz)
and four expected [network faults](local-test-network-isolation.gz).
Both [attachment checks](local-test-virtualizer-authority.gz) rejected
spoofing and accepted the assigned clients. These are regression
results for this acquisition change. No general OS gate or physical
isolation test was run.

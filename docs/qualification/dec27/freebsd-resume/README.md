# Resuming a pinned FreeBSD DVD transfer

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Cache and fallback](../freebsd-cache/)

The [downloader](../../../../xtask/src/cmd_fetch_guest.rs) retries
interrupted pinned media from the length of the private transfer file
when the low-speed watchdog is enabled. Each curl invocation uses one
HTTPS request chain. Range retries require HTTP 206. An ignored range
or HTTP 416 discards the prefix before a remaining full attempt.
The original recipe digest covers the entire candidate. No bytes
survive into the next invocation after an ordinary failed exit.

Three attempts share the unchanged CI wall-clock limit. Delay before
the second attempt is one second and before the third is two seconds.
These explicit retries use fixed delays and ignore local curl config
files. Neither the workflow nor the DVD URL or pin changed. Missing
connectivity and complete exhaustion of the overall time budget still
require another source of verified bytes or restoration of the archive.

## Local validation

The [test](../../../../xtask/tests/media_stage.rs) uses the actual
fetch-guest executable, curl and a loopback TLS server. Run from the
checkout with the pinned DVD in ~/.cache/agentos/isos and at least
4 GiB of free temporary space. No DVD is included in the repository.

    make GUEST_OS=none test-guest-media-stage
    make GUEST_OS=none test-freebsd-dvd-resume
    AGENTOS_MEDIA_STALL_SECONDS=120 make fetch-guest GUEST_OS=freebsd

The [small test](small.log.gz) checked request offsets on twelve
connections, including three stalled responses, a changed suffix,
an ignored range and resumption with just one byte left. A failed
acquisition left no cache entry or staged file. The [first full-size
fixture](first.log.gz) lost its listener because the server's read
timeout expired after the high-throughput burst. It now ends the short
response explicitly. The [full-size rerun](dvd.log.gz) verified the DVD
before serving it. The second request started at byte 3221225472 and
returned only the remaining 899977216 bytes. Both the assembled ISO
and staged symlink passed the original SHA-256. The [standard cached
stage](stage.log.gz) passed using an existing kernel extraction.

[Cold acquisition](cold.log.gz) failed on all three connection attempts
before receiving any bytes. Both private directories remained empty.
The diagnostic command below uses a shorter outer timeout than CI.
All three connection attempts finished within it.

    AGENTOS_ISO_DIR="$(mktemp -d)" AGENTOS_MEDIA_STALL_SECONDS=120 \
      timeout -k 5 210 cargo xtask fetch-guest --profile freebsd.toml --output-dir "$(mktemp -d)"

[Host tests](host.log.gz), [Rust](rust.log.gz), [policy](policy.log.gz)
and formatting passed with the four-board SDK.

    taskset -c 20-27 make test-host
    cargo test --locked --offline -p xtask
    make GUEST_OS=none policy-check
    cargo fmt -p xtask --check

## Hosted baseline at 3bac9fd0

The [earlier hosted job](https://github.com/jordanhubbard/agentos/actions/runs/52201629117/job/161455445377)
ran the fallback from PR #621 before this change. Its [step results](hosted.json)
and [selected log lines](hosted.log) show a cache miss and three TCP
connection timeouts to the archive. The initial block proof and all
nine Buildroot fallback probes passed, covering four block faults,
four network faults and the attachment authorization test. The job
failed and the full mixed-profile steps were skipped. Retrying from
an offset cannot remedy a failed connection before the first byte.
Hosted staging and a complete hosted run remain open.

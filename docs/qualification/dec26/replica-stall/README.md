# An unconfirmed replica write can still reach storage

[Issue 545](https://github.com/jordanhubbard/agentos/issues/545) ·
[Criteria](criteria.txt) · [Inputs](sources.sha256) · [Versions](versions.txt)

The [previous quarantine](../replica-intent/) prevented reuse on failure.
The synchronous exchange could still hold the export gate indefinitely
while waiting for a Unix NBD peer. With that provider and the new
stop test, [negotiation had no reply within five seconds](baseline.log).

The [provider](../../../../tests/platform/epoch_provider.c) now uses
asynchronous libnbd on one serialized lane. One three-second monotonic
deadline covers initial negotiation and write progress. Each poll uses
the remaining time. On failure, close the handle before returning the
borrowed request buffer. Never issue a retry. Leave replica.pending
in the trusted directory and release the gate with EIO.

This limits time spent polling. It cannot bound scheduler delay,
waiting for the gate, local filesystem sync or a blocked host kernel.
The controller has its own three-second gate acquisition limit and
may time out first. The timeout does not revoke a remote write.
[Recovery](../../runbook.md#disk-and-ownership-fault-matrix) requires
independent fencing. This lab assumes one trusted running Linux host
with private roots. It does not test power loss or automatic recovery.

## Fault injection and results

The [client](../../../../tests/platform/test_epoch_replica.c) stops
only its own nbdkit child, first before negotiation and separately
after a successful mirrored write. It verifies process stop, measures
the error, checks the gate with a nonblocking lock and requires a
retained flush and fresh connection to fail before resuming the child.

The [ordinary delay filter](late.log) aborted its sleep on client
disconnect. That run failed to demonstrate a late write. For this
case the [test filter](../../../../tests/platform/epoch_late_filter.c)
waits two seconds after receiving the request, then passes the actual
bytes to nbdkit's file plugin, even after disconnect. A two-second
open delay precedes the write. Both phases fit separately into three
seconds. Resetting the deadline between them would allow success.

| Scenario | [First final run](final.log.gz) | [CI command locally](ci.log.gz) |
|---|---:|---:|
| Stopped negotiation, EIO | 3003 ms | 3003 ms |
| Stopped established write, EIO | 3003 ms | 3003 ms |
| Delayed open and write, EIO | 3001 ms | 3000 ms |
| Changed remote bytes first seen | 4007 ms | 4003 ms |

At offset 512 the remote file still contained zeroes after EIO and
subsequently contained the submitted sector. The local sector remained
zero. This is file visibility, with no inference of crash durability.
The second write at offset 1024 was rejected. Retained reads, flushes,
fresh connections and both mirrored and local-only restart attempts
were denied. The read-only, provider kill, successful delayed write
and pre-grant refusal cases also passed.

## Reproduce

Use a private Linux checkout and the [NBD setup](../../volume.md).
The checks create disposable files under /var/tmp. For unpacked tools
set NBD_FILE_PLUGIN and NBD_DELAY_FILTER to their absolute paths.

    sha256sum -c docs/qualification/dec26/replica-stall/sources.sha256
    make GUEST_OS=none test-epoch-replica test-epoch-identity test-epoch-owner
    make GUEST_OS=none test-efi-fence
    make test-host

For the [host run](host.log.gz) set REMOTEOS_SDL_BIN to the
[pinned operator build](../cm5-join/remoteos-sdl.digest).

An [extra run](ubsan-link.log.gz) exported the C sanitizer flags
to Cargo and failed to link instrumented dependencies. The separate
[C run](ubsan-only.log) and [Rust owner check](owner.log) passed.

    make GUEST_OS=none test-epoch-replica test-epoch-identity CC="gcc -fsanitize=undefined -fno-sanitize-recover=all"
    make GUEST_OS=none test-epoch-owner

## Live transfer regression

Follow the [earlier live setup](../replica-intent/#live-regression)
with one private build root. Use a dedicated BUILD_TMP_DIR. Export
MGMT_DEPS, the four-board MICROKIT_SDK and the lab tool paths.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
    export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
    export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_FENCE_FIRST=storage
    cargo xtask fetch-guest --profile buildroot.toml
    timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"

The first live provider includes the asynchronous deadline. The only source
difference from the final component build is the diagnostic text
"remote write refused at" changed to "remote write unconfirmed at".
Reversing that edit and recompiling reproduced the live provider
byte for byte. Both hashes are in versions.txt. Only the disposable
NBD tests intentionally stop a replica. The transfer exercises the
ordinary mirrored path under load.

The [first run](first/result.json) **failed** the five-second application
limit. [Guest evidence](first/guest.json) shows a successful functional
transfer. [Timing](first/transfer.json) and [ordered observations](first/transfer.jsonl)
place dispatch at 4.457 s and the application receipt at 6.563258 s
from the start of the cut procedure. The final stop through dispatch
was bounded above by 2.579119 s. These endpoints measure different
intervals. The guest workload digest matched. There were 19,716 clock
samples, zero backward steps and a maximum gap of 990,566,784 ns.
[Both remote services](first/remote.jsonl) refused duplicate grants.
The final remote volume hash matched the revoked destination disk.
Both supervisors removed scratch and reported zero remaining children.

The [second run](second/result.json) used the exact final component
provider binary and also **failed** the application limit. The
[guest transfer](second/guest.json) passed. [Dispatch](second/transfer.json)
took 4.263 s and application confirmation took 5.936823 s. Final stop
through dispatch had an upper bound of 2.930955 s. The clock advanced
without a backward step across 16,842 samples. The longest sample gap
was 4,728,252,880 ns. It includes scheduling and is not a pause estimate.
The [workload and destination disk](second/transfer.jsonl) passed
integrity and revocation checks. The [remote volume](second/remote.jsonl)
matched and both supervisors cleaned up.

Both runs used storage-first withdrawal. Host builds overlapped some
measurements. Neither a causal attribution to the transport change nor
a passing series follows. [Issue 556](https://github.com/jordanhubbard/agentos/issues/556)
tracks timing qualification. The [archived series replay](../fence-replay/)
uses different runs.

# Authority at the last Ethernet send

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base](versions) · [Retirement](../cm5-retire-policy/)

A gateway checked its TLS caller before assembling the tile. Signing,
recording a first packet and sending a cross-boot probe can take time.
The [Ethernet gateway](../../../../tools/cm5-pool/gateway.h) now requires
the live session and the original worker deadline on every execution
exchange. It refreshes the certificate and configured revocation policy
after preparing the frame and checks the monotonic deadline immediately
before send. A slow refresh cannot renew the deadline.

This is local admission by a trusted Linux gateway. It cannot withdraw
a transmitted request, guarantee timely network delivery, or bind a
policy change atomically to the kernel send. The worker budget begins
before reading the input payload. The coordinator has its own deadline.
The protocol permits retries of pure computation. Diagnostic replays,
negative requests, finish commands and the UART fixture use separate
paths. No PD, device ownership, wire format or seL4 kernel change.

## Controlled failure

One host ran six AArch64 QEMU virt boards with separate seL4 kernels,
a Linux TLS coordinator and six signed Ethernet gateways. Each fault
trial followed a normal job with fresh signing keys and replayed the
old first packet. Only diagnostic gateway two paused after signing map
five, offset 192. The launcher observed SIGSTOP before replacing just
that gateway's CRL or sleeping 31 seconds with policy unchanged.

Before the fix the board returned its seventeenth signed result. The
gateway logged completion before refusing the TLS send. The coordinator
retried at another slot and returned correct output. That cost 145
executions for 144 credited tiles. The new acceptance test failed as
intended. To reproduce on a disposable checkout of the base in versions,
apply the decompressed probe.patch.gz with git apply and run the first
command below. The probe patch predates the separate deadline trial.

## Results

| Fixed run | Credited tiles | Native executions | Retries | Pause to coordinator exit |
| --- | ---: | ---: | ---: | ---: |
| Normal | 144 | 144 | 0 | No pause |
| Withdrawal at gateway two | 144 | 144 | 1 | 5.540 s |
| Valid credentials, expired deadline | 144 | 144 | 1 | 38.350 s |

Both paused gateways exited 2 before sending the signed work. The
last accepted tile at slot two was on map four. Slot zero completed
the retry in both runs and the coordinator verified all six maps.
Timings start at launcher observation of the stop and include remaining
work. These single-host observations cannot establish physical CM5
performance, DMA isolation or VideoCore support.

A separate v4 run with three etcd voters killed the coordinator after
108 saved tiles. Six fresh gateways and boards restored those tiles,
executed 36 more and confirmed finish on all six slots. Early launch
and reuse were denied. See [quorum results](quorum.gz). This exercises
the ordinary authenticated path with grants. Fault injection above
uses the separate diagnostic configuration.

## Reproduction

Use the [native pool prerequisites](../../../../tools/cm5-pool/README.md)
and private lab directories. The strict recovery run also needs etcd and
etcdctl. Local CPU masks separate the two live jobs.

```
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-dispatch-policy CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 16-29 make -j6 GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12 CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-dispatch-policy-replay
make GUEST_OS=none qualification-cm5-dispatch-policy-replay CC=clang CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all'
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make -k GUEST_OS=none qualification-cm5-uart-replay qualification-cm5-retire-policy-replay qualification-cm5-retire-replay qualification-cm5-quorum-confirm-replay qualification-cm5-confirm-replay qualification-cm5-board-finish-replay qualification-cm5-native-sparse-replay qualification-cm5-fleet-confirm-replay qualification-cm5-signed-value-replay qualification-cm5-tile-retry-replay policy-check
```

dispatch.tar.gz contains public receipts. Replay checks both control
jobs, validates the signed lists without wall-clock expiry and rejects
the old failure under current rules. To verify the old signed exchange
with the existing uncredited-work reader, it checks the three final
lines and relabels the late completion in a temporary log only. The
packet captures stay intact for verification. Replay then checks both
fixed runs, reverses the final two gateway events and separately appends
a byte in scratch to test rejection of traffic past the expected final
frame. The terminal ordering assertion was added after live acquisition
and checked against both captures. Expected negative checks print failed
assertions. The .rc files record top-level exits for the compressed logs.

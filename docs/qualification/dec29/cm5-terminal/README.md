# Revocation between signing and terminal dispatch

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Gateway](../../../../tools/cm5-pool/gateway.h) · [Operator notes](../../../../tools/cm5-pool/README.md#optional-finish-confirmation)

One Linux host ran six seL4 AArch64 virt boards under QEMU with
six authenticated Linux gateways and a TLS coordinator. The supervisor
stopped gateway zero, verified all six map results and the absence of
a final report while the coordinator was still alive, then replaced
that worker's operator list by rename in the withdrawal cases. The
replacement was a signed list revoking the coordinator. All test
stops are compiled out of the standalone pinned gateway.

## What the coordinator could see

| Trial | Slot zero at withdrawal or control pause | Slot zero on the board | Confirmed / missing masks | Launch through coordinator exit |
|---|---|---|---|---:|
| [Before](before-end.gz) | END signed | END accepted | 62 / 1 | Failed assertion |
| [Control](live.gz) | END signed | END accepted | 63 / 0 | 48,731 ms |
| Fixed | END signed | No END sent | 62 / 1 | 44,565 ms |
| Control | END reply verified | END accepted | 63 / 0 | 40,711 ms |
| Fixed | END reply verified | END accepted | 62 / 1 | 55,298 ms |

Every ordinary run verified all 144 tiles. The original gateway
sent END after withdrawal and refused only the TLS send. The
board logged CM5_DONE 24. The corrected gateway checks the caller
again after preparing the wire frame, with the same absolute deadline.
The existing TLS write check independently stops a reply after an
already completed operation. Neither check can cancel bytes in flight.
These are single wall-time samples for whole runs, including startup.
They do not measure the added cost of an individual policy check.

The [baseline patch](before.patch.gz) applies only the stop points
and tests to the base commit. To reproduce in a disposable checkout,
apply the decompressed patch and run the first command below. Expect
Make status 2. Use the remaining commands on the corrected source.
Use the [native lab prerequisites](../cm5-native-lists/) and a fresh
private directory per run. Keep generated signing keys private.

```sh
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
timeout -k 10 560 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-native-auth \
    CM5_LAB="$(mktemp -d)" cm5_native_modes=confirm-end-denied
timeout -k 10 620 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-terminal CM5_LAB="$(mktemp -d)"
timeout -k 10 620 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-retire-signed CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-terminal-replay
make GUEST_OS=none qualification-cm5-terminal-replay CC=clang \
    CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all'
make -k GUEST_OS=none qualification-cm5-board-finish-replay qualification-cm5-confirm-replay \
    qualification-cm5-dispatch-policy-replay qualification-cm5-retire-policy-replay \
    qualification-cm5-native-lists-replay qualification-cm5-retire-replay qualification-cm5-uart-replay
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check test-cm5-revoke CM5_LAB="$(mktemp -d)"
```

## Evidence boundaries

The [archive](boards.tar.gz) includes public verification material,
wire captures, serial and worker logs, coordinator reports and image
hashes. The two unchanged controls and two END withdrawal trials
shared a CA, coordinator certificate, initial signed list and binaries.
The initial list for each is taken from the unchanged END control.
The failing baseline was generated independently. It retained only
its final signed list. The original assertion failed on the wrong
refusal point. A dedicated historical replay requires the signed
END request and response, serial completion and refusal at send.
The fixed verifier must reject that baseline.

The replay checks historical certificate status without wall-clock
expiry against each archived test CA. The live gateway used normal
expiry checks. The host controls provisioning, files, clocks, sockets
and shutdown. Archive replay cannot re-establish those facts or prove
real-time ordering across machines. These results concern the Linux
gateway and test rig. There is no new kernel, PD, physical CM5, DMA,
formal assurance or guest migration claim. The earlier full OS gate's
[serial failure](../cm5-native-transfer/#os-regression-gate) remains
open. This change did not rerun the full OS gate.

## Parked recovery and regression checks

[Parked recovery](parked.gz) used three local mTLS etcd voters. The
launcher killed the coordinator after saving tile 144, reaped six
workers and six boards and resumed under fresh grants with zero new
executions. On slot zero the signed RETIRE was ready when the
supervisor withdrew authority. The worker refused dispatch. No valid
RETIRE reached that board. The other five retired. The coordinator
reported masks 62 and 1 after 8,802 ms from resume launch, including
startup. The launcher still had to terminate the unretired board.

[Replay](replay.gz) and [sanitized replay](sanitized.gz) passed and
rejected trailing wire data, false serial completion, further worker
activity after denial and an altered coordinator mask. Expected
negative assertions are visible in the logs. Adjacent .rc files give
the command exit statuses. The final offline reader additionally
requires the exact last two log lines on withdrawal. The gateway used
in the four END trials matched a rebuild from the final source byte
for byte. [Prior archives](regress2.gz) passed, as did the [host suite](host.gz)
including 657 focused xtask tests with 132 ignored.
The [policy and revocation suite](revoke.gz) passed with 102 successful scenario reports.

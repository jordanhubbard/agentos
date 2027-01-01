# Revocation during parked retirement

[Issue #516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions) · [Protocol](../cm5-retire/)

A TLS coordinator can lose authority while a gateway waits for the
board to reject END. The original gateway checked the caller on receipt
of finish and on sending the acknowledgement. Between those checks it
could still retire the board. The [gateway](../../../../tools/cm5-pool/gateway.h)
now calls the existing session validator before the next command after
each blocking denial. This narrows the race to the interval from check
to dispatch. It cannot cancel traffic already in flight. The gateway,
local policy distribution, launcher and host remain trusted.

## Experiment

One Linux host ran three etcd voters, six TLS gateways and six AArch64
seL4 QEMU virt boards using the software backend. After saving 144 tiles
the harness killed the coordinator, reaped the first fleet and resumed
with fresh boards. All six boards were parked. Only the restart test
build sends a malformed retirement after the rejected END and can pause
slot zero immediately after its reply. The launcher waited for SIGSTOP,
checked six verified maps and an outstanding finish, replaced only that
gateway's CRL with a signed list revoking the coordinator, then resumed it.

| Run | Gateway zero | Board zero | Confirmed / missing bit masks |
| --- | --- | --- | --- |
| Before, Make exit 2 | Refused TLS send | Retired | 62 / 1 |
| After, Make exit 0 | Refused retirement | Four denials, no retirement | 62 / 1 |
| Control, no withdrawal | Accepted retirement | Retired | 63 / 0 |

Both withdrawal runs reported successful computation. The masks alone
hid the bug. After the fix the gateway exited 2 and the coordinator
exited 3. The other five boards retired. The resume used zero new tile
executions. The launcher reaps the unretired board. This does not prove
physical fencing, VideoCore operation, or cluster-wide revocation.

## Reproduction

Use the [same prerequisites](../cm5-retire/) and fresh private lab
directories. The live runs here used CPUs 0–15. To reproduce the failure
in a disposable checkout of the base in versions, apply the decompressed
probe.patch.gz with git apply and run the withdrawal command there.

```
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-retire-withdraw CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24 CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-retire-policy-replay
make GUEST_OS=none qualification-cm5-retire-policy-replay CC=clang CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all'
make -k GUEST_OS=none qualification-cm5-retire-replay qualification-cm5-quorum-confirm-replay qualification-cm5-confirm-replay qualification-cm5-board-finish-replay qualification-cm5-native-sparse-replay qualification-cm5-fleet-confirm-replay policy-check
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check && cargo test --locked --offline -p xtask
```

recovery.tar.gz retains both withdrawal runs' public resume receipts,
image hashes and quorum logs. Offline replay checks the archived CRLs
without wall-clock expiry, rejects the pre-fix console record and verifies
the fixed run's six signed traces through EOF. It rejects added retirement,
trailing data, missing policy denial and an altered mask. It does not
replay the launch or establish an independent trust anchor. The expected
negative tests print failed assertions. Top-level .rc files give command
status alongside gzip logs. uart-failure records the initial missing SSL
type in the UART test, corrected before the passing host rerun.

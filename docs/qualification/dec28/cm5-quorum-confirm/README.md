# Quorum admission and finish confirmation after coordinator loss

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base](versions) ·
[Provisioning](../../../../tools/cm5-pool/README.md#quorum-recovery-with-finish-confirmation)

[Wire v4](../cm5-confirm/) originally changed the TLS profile and
roster without distinguishing quorum grants. The issuer can now
require confirmation at admission. The [gateway](../../../../tools/cm5-pool/checkpoint.c)
checks the local versioned marker. The [start transaction](../../../../tools/cm5-pool/permit.h)
compares the versioned grant and checks that the epoch has no start
record in the same transaction. The start key is common to both versions.

## Observations

Each trial used three local etcd voters, six Linux gateways, one
coordinator and six independent Arm virt seL4 QEMU instances. After
the coordinator died, the launcher reaped the boards and gateways
before transferring the same local directories. It rejected early
resume, issued new grants, started six fresh boards, checked saved
records byte for byte, verified all six maps and denied grant reuse.
There were 24 distinct public link keys per trial across the two boots.

The [early recovery](active.gz) and [fully cached recovery](cached.gz)
also exercised old worker settings before issuing v4 worker grants.
A v3 worker rejected v4 enrollment. A v4 worker rejected an old grant.
Neither contacted the waiting board socket or recorded a worker start.
All v4 trials rejected a v3 coordinator before spending the v4 epoch.
The [first worker test](early.gz) expected a single denial line and
failed on the preceding policy restore record. The corrected test
requires both lines in order.

The [archive](recovery.tar.gz) contains only public link material,
test tile data, logs and packet captures. For cut replay, the harness
uses the durable tile subset identified by the observed saved mask.
Those files were copied from the final checkpoint after the live
test checked the original records were unchanged. The [first replay](replay.gz)
omitted the first signed challenge files. Restoring those original
captures allowed [both initial cases](replay-fixed.gz) to pass.
The [clean SDK-free export](clean-replay.gz) and [Clang ASan and UBSan replay](final-sanitize.gz) checked all three captures and rejected a changed confirmation mask in each.

| Cut | Restored | New executions | Confirmed slots | Coordinator exit | Resume to exit |
| --- | ---: | ---: | --- | ---: | ---: |
| [Map 1 after one save](active.gz) | 1 | 143 | 0–5 | 0 | 30,041 ms |
| [Map 6 after 23 saves](parked.gz) | 143 | 1 | 0 | 3 | 7,079 ms |
| [Map 6 after 24 saves](cached.gz) | 144 | 0 | None | 3 | 6,507 ms |

All three report computation status zero and verify 144 tiles.
Exit 3 means at least one unconfirmed finish. A fresh board with
no assignment refuses the end command. The signed replies from
parked boards establish refusal. Operators must independently
confirm safe reuse. The [v3 control](legacy.gz) restored one tile
and executed 143 with the same gateway, launcher and board binaries.

Timing starts at the resume launcher and includes fresh QEMU startup.
It excludes voter provisioning, crash detection, fencing and issuing
replacement grants. These are single observations on a shared host.
Recovery reuses pure computation results. There is no transfer of
running VMs, device state or live agent memory.

[Host tests](host.gz), [Rust tests and formatting](suite.gz) and
[earlier replays and policy checks](regressions.gz) passed. The main
Rust suite ran 630 tests and ignored 76. Make invokes the live
quorum tests separately.

## Reproduction

Use the [native setup](../cm5-native-bind/#reproduction) with
[these versions](versions). Run sequentially on a local O_TMPFILE
filesystem with etcd and etcdctl on PATH. The job ID is fixed. Use
fresh private labs. Adjust the CPU list for the host.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
for cut in 6-23 1-1 6-24
do
    timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
        qualification-cm5-quorum-confirm CM5_LAB="$(mktemp -d)" \
        CM5_RESTART_MAP="${cut%-*}" CM5_RESTART_AFTER="${cut#*-}"
done
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
    qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-quorum-confirm-replay
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask
```

The archived runs reused the first build's image directory for
subsequent trials via test-cm5-native-pool with CM5_AUTH=1,
CM5_ETHERNET=1, CM5_NATIVE_BOARD set to that absolute directory and
CM5_NATIVE_QUORUM set to confirm or restart. Replay checks the archived
exchanges and masks. The host remains trusted for the voter processes,
key provisioning, logs and QEMU teardown. These trials provide no
physical fencing, VideoCore, DMA containment or multi-host qualification.

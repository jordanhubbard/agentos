# Restart on any of six stencil maps

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Source hashes and versions](versions.txt) ·
[Trust assumptions](../../../TCB.md)

Six fresh jobs on one Linux host recovered after coordinator SIGKILL.
Each job ran six independent Arm virt seL4 systems under QEMU, with six
Linux gateways and three mutually authenticated etcd voters. Six fresh
boards took over after the original processes were reaped. The crash
point was the first synced tile of the selected map, before credit.
This exercises a pure CPU computation. It does not test physical
CM5 hardware, VideoCore, DMA isolation, arbitrary crash points, power
failure or distributed fencing.

## Admission and recovery

The [old parent](../cm5-native-restart/) required the first assignment
to be on map one. A coordinator restoring every tile of a completed
map sends no assignments for it. For a map-four restart, for example,
a fresh parent would refuse the first request for map four.

The [test issuer](../../../../xtask/src/qualification/quorum/cm5.rs)
requires a complete file set for the selected prefix and exactly one
tile from the interrupted map. The [launcher](../../../../tools/cm5-pool/test_native_pool.c)
checks the saved results against the original signed packet captures
and an independent stencil calculation. The issuer checks an early
restart leaves the state unchanged and grants a new resume epoch.
The coordinator revalidates the job-bound files before dispatch.
Only a trusted launcher can provision the completed map count over
the private UART. A board cannot itself establish that a prior
coordinator was fenced.

The [68-byte bootstrap](../../../../kernel/agentos-root-task/include/contracts/compute_link.h)
keeps the original key offsets. The first little-endian word contains
an 8-bit slot, an 8-bit completed map count and a 16-bit mode. Ordinary
boots use zero for count and mode. Counts 1 through 5 require mode
0x5243. The parent initializes empty range history at that count.
The only admissible first tile belongs to the next map. A later map
cannot be selected by an Ethernet request. Once work starts, the
existing overlap and sequence checks still apply. Absolute map numbers
remain in signed requests and replies. The six-map limit cannot be
reached by bootstrap alone.

## Recorded runs

The [pilot runs](pilot/) passed on maps 4, 6, 2, 5, 3 and 1 in that
order. The final series repeated all six with a signed early END
probe on slot 5 for map six. Each map directory includes launch
logs, executable hashes, both grant refusals, coordinator records
and a replay archive. All six final runs used the same gateway and
launcher hashes. The replacement interval starts when the new launcher
starts and ends at coordinator exit. It excludes failure detection,
cleanup, checkpoint transfer between directories and grant rotation.

| Interrupted map | Saved offset | Restored tiles | Fresh results | Replacement ms |
|---|---:|---:|---:|---:|
| [6](map6/) | 480 | 121 | 23 | 18306 |
| [5](map5/) | 288 | 97 | 47 | 11317 |
| [4](map4/) | 288 | 73 | 71 | 16971 |
| [3](map3/) | 480 | 49 | 95 | 35454 |
| [2](map2/) | 0 | 25 | 119 | 46142 |
| [1](map1/) | 480 | 1 | 143 | 47659 |
| [Total](totals.json) | | 366 | 498 | |

Each trial checked 24 distinct link public keys across two boots,
all 144 tile records, per-slot credits and the six output sums.
A premature attempt and reuse of the next epoch both failed before
board launch. The retained records and policy bytes did not change.
Work already issued but uncredited at the cut may have executed
twice. The counts describe recovered outputs and replacement work,
not all pre-crash executions.

On later restarts a signed request for the preceding or a skipped
map replaced the bounds probe. On the final restart one board
instead received END with sequence one. [All six boards](map6/resume.log)
then performed real work on the last map. The four-denial limit,
fresh boot keys, overlap and replay checks were retained.

## Reproduction

Use the [native lab prerequisites](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot)
and the recorded SDK. Keep each lab on a private local filesystem
supporting O_TMPFILE. Disposable lab directories may contain sensitive
material. Only public captures, test output and deterministic tile
payloads are in the replay archives.

```sh
for m in 6 5 4 3 2 1
do
  timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_RESTART_MAP="$m" CM5_LAB="$(mktemp -d)" || exit 1
done
make GUEST_OS=none qualification-cm5-native-later-replay
```

[Replay](replay.log) verifies signed exchanges for the saved prefix
and the replacement computation. It trusts the archived public keys.
The three expected failures per trial substitute the restored slot,
change the map number and damage a saved word. The CI step checks
these captures. Live process fencing and grant exclusion require
the separate QEMU command above.

## Local regressions

* [Policy and capture checks](policy.log.gz) passed. Use
  `make GUEST_OS=none test-cm5-link-ranges policy-check qualification-cm5-native-quorum-replay qualification-cm5-native-restart-replay qualification-cm5-unacked-replay qualification-cm5-idle-replay qualification-cm5-padding-replay qualification-cm5-ranges-replay qualification-cm5-parent-ranges-replay`.
* [Rust](rust.log.gz) passed 665 tests with 62 ignored under
  `cargo test --locked --offline -p xtask`. The live native tests ran
  separately through Make. Formatting and [make test-host](host.log.gz)
  passed. Host tests used CPUs 20–27 during some QEMU trials.
* The [quorum admission race](quorum.log.gz) passed with
  `make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"`.
* [Signed Ethernet](auth.log.gz), [Ethernet](ethernet.log.gz)
  and [UART](pool.log.gz) passed nine regression cases. Repeat the
  quorum command above with suffixes auth, ethernet and pool in place
  of quorum, each with a fresh lab directory.
* [OS gate](gate.log.gz) passed 27 AArch64, ten x86-64 and ten RISC-V
  QEMU checks under `timeout -k 30 2000 taskset -c 0-15 make gate`.

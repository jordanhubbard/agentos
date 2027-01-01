# Native restart with partial and complete CPU checkpoints

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Source hashes and versions](versions.txt) ·
[Trust boundary](../../../TCB.md)

Six fresh QEMU jobs recovered after coordinator SIGKILL. Each job
used three authenticated etcd voters, six Linux gateways and six
independent Arm virt seL4 boards on one Linux host. Recovery launched
a second set of boards with fresh keys after local process fencing.
The workload was a 2,303-point periodic stencil with six maps of
24 tiles each. Only pure CPU work was tested.

## What changed

The [earlier exercise](../cm5-later/) killed the coordinator after
one save per selected map. It assumed one saved offset and work on
every replacement board. The [issuer](../../../../xtask/src/qualification/quorum/cm5.rs)
now derives a 24-bit mask from the files in the interrupted map.
Bit t represents offset 96 × t. The result uses saved_mask in place
of saved_offset. Old single-slot replay arguments still work. A
complete earlier map must have every expected tile. The issuer checks
the number and positions of saved records, the recorded worker
exchanges and independently calculated payloads. The live coordinator
also verifies job-bound digests during restoration.

The [launcher](../../../../tools/cm5-pool/test_native_pool.c) computes
the first assignment of each worker using the queue's ascending
order of pending offsets. Workers without a pending range start on
the following map. When no following map exists, a separate private
[bootstrap mode](../../../../kernel/agentos-root-task/include/contracts/compute_link.h)
parks those boards. A parked parent authenticates requests, then
rejects work and END before dispatch. The gateway verifies signed
denials and reports no completed tile. Parent and gateway keys must
be fresh. No new endpoint or device authority is issued.

## Observations

The [pilot](pilot/) included a 12-save map-three interruption. All
its partial checkpoints happened to be contiguous. For the final
campaign, the map-five 12-save case deliberately stopped gateway 2
after its signed response for offset 192 and before TLS delivery.
Its original board had executed that work. The saved mask included
offsets 0, 96 and 288 but excluded 192. Replacement worker 0 executed
192 again. [Captured packets and worker logs](5-12/restart.tar.gz)
include both executions. The saved count excludes the in-flight
response. This is duplicate execution of pure work with one credit.

| Map and saves in that map | Saved mask | Restored | Fresh | Parked | Replacement ms |
|---|---|---:|---:|---:|---:|
| [5 after 12](5-12/) | x003bfb | 108 | 36 | 0 | 9471 |
| [6 after 24](6-24/) | xffffff | 144 | 0 | 6 | 15094 |
| [6 after 23](6-23/) | x7fffff | 143 | 1 | 5 | 17322 |
| [4 after 21](4-21/) | x1fffff | 93 | 51 | 0 | 27164 |
| [5 after 24](5-24/) | xffffff | 120 | 24 | 0 | 21623 |
| [1 after 1](1-1/) | x000002 | 1 | 143 | 0 | 47026 |
| [Totals](totals.json) | | 609 | 255 | 11 | |

Replacement time spans launcher start to coordinator exit. It excludes
failure detection, cleanup, grant rotation and offline replay. The
trials ran sequentially under variable load. CPU job completion times
do not measure VM migration downtime.

The final pending tile in the 6-23 trial was 95 words at offset 2208.
In 4-21 three boards started on map four and three on map five. In
6-24 all six verified sums came from saved results. All eleven parked
boards refused a signed one-point request and finish request. Their
captures had no result or completion claim. Each live trial checked
24 distinct public keys, six joins, conserved tile credits and all
144 checkpoint files. Early launch and grant reuse were refused
without changing the recorded state or booting boards.

## Reproduction

Use the [native prerequisites](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot)
with the recorded SDK and a local filesystem supporting O_TMPFILE.
Keep the disposable labs private. Each directory here contains a
result, build log, image hashes, coordinator logs and a replay archive
of public captures and deterministic test files. The gateway and
launcher hashes matched across the six runs.

```sh
for trial in 5-12 6-24 6-23 4-21 5-24 1-1
do
  timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-restart \
    CM5_RESTART_MAP="${trial%-*}" CM5_RESTART_AFTER="${trial#*-}" CM5_LAB="$(mktemp -d)" || exit 1
done
make GUEST_OS=none qualification-cm5-native-sparse-replay
```

[Offline replay](replay.log) rejected a substituted mask and a damaged
tile per archive. Partial masks swap one saved and one pending range.
A full mask cannot be permuted, so its control drops a bit and must
fail the count check. The expected failure lines precede each JSON
result. [Invalid counts](count-errors.log.gz) 0, 01, 25 and 1x failed
before setup under the following targeted test.

```sh
CM5_RESTART_MAP=5 CM5_RESTART_AFTER=25 cargo test -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::quorum::cm5::native_restart
```

The replay trusts the public keys and logs. Only live tests exercise
quorum admission, process exit and board behavior. These scenarios
do not establish arbitrary crash timing, repeated failures within a
job, durable fencing on independent machines, power-loss behavior,
physical CM5s, VideoCore or DMA isolation.

## Local regressions

* [Policy, historical captures and range checks](policy.log.gz)
  passed under `make GUEST_OS=none test-cm5-link-ranges policy-check qualification-cm5-native-quorum-replay qualification-cm5-native-restart-replay qualification-cm5-native-later-replay qualification-cm5-unacked-replay qualification-cm5-idle-replay qualification-cm5-padding-replay qualification-cm5-ranges-replay qualification-cm5-parent-ranges-replay`.
* [Rust](rust.log.gz) passed 665 tests with 62 ignored under
  `cargo test --locked --offline -p xtask`. The native labs ran
  separately through Make. Formatting and [make test-host](host.log.gz)
  passed. Host checks ran on CPUs 20–27 during part of the campaign.
* The [quorum admission race](quorum.log.gz), five [signed cases](auth.log.gz),
  two [plain Ethernet cases](ethernet.log.gz) and two [UART cases](pool.log.gz)
  passed. Use a fresh lab for each run as below.
* [OS gate](gate.log.gz) passed 27 AArch64, ten x86-64 and ten RISC-V
  QEMU checks under `timeout -k 30 2000 taskset -c 0-15 make gate`.

```sh
for mode in quorum auth ethernet pool
do
  timeout -k 20 700 taskset -c 0-15 make -j6 GUEST_OS=none "qualification-cm5-native-$mode" CM5_LAB="$(mktemp -d)" || exit 1
done
```

# Reject a complete incorrect Vulkan tile

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent and inputs](versions.txt)

The [earlier board-loss test](../cm5-six-vmm/) interrupts a transfer.
Here the authenticated worker returns the full success frame over TLS.
The [test supervisor](../../../../tools/cm5-pool/network.c) flips bit 0
of the last word after dispatch, fence, readback and child collection.
The frame has the correct header and size. The coordinator reaches
[pool_verify](../../../../tools/cm5-pool/mandelbrot.c) only after
receiving all 8,192 words. Its reference covers every pixel. A mismatch
terminates the map before accepting that tile. Other valid tiles may
already have been copied into coordinator memory. The application never
gets a completed compute field for that job.

## Reproduce

Follow the [Ubuntu, Arm and Vulkan setup](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms).
Set MICROKIT_SDK, CM5_ARM_SYSROOT and CM5_ARM_CC as in the
[previous guest run](../cm5-input/README.md#arm-guest-regression).
Use SPIRV-Tools on PATH and a private lab directory. Replace the CPU
lists to suit the host. The first command after the exports runs 14 VMs
in two groups. The second checks the preserved logs without booting VMs.

```sh
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 10 1200 taskset -c 0-15 make -j6 qualification-cm5-six-integrity
make qualification-cm5-six-integrity-replay GUEST_OS=none
```

Both builds include CM5_POOL_TEST. Only the first PID 1 selects the fault
in slot 2. Six independent emulated Arm machines each host one Ubuntu
guest behind agentOS. A seventh runs the coordinator directly on Linux.
Each connection has its own private link. Trust the host, test credentials,
clock and console capture. These are single-host software Vulkan tests.
They establish no physical VideoCore execution, hardware isolation,
speedup, or generic verification of arbitrary code.

## First run

The [worker](first/2.log.gz) reported the injected error and the
[coordinator](first/6.log.gz) rejected the matching first attempt.
A Make quoting error passed the wrong directory to the checker.
The [receipt](first/result.json) and [failure](first/check.log) remain
unchanged. The [direct check](first/manual.log.gz) passed using the
actual directory. The corrected recipe escapes the shell variable.
The [first clean control](first/control.txt) verified all 24 tiles but
logged path warnings from the same quoting error. Use the fresh pair
for reproduction.

## Readiness failure

The corrected recipe first ran on CPUs 16 through 31 with two adjacent
CPUs per worker and four for the coordinator. All six software Vulkan
probes expired. The supervisors reported 15,173 to 15,304 ms at reap.
The [coordinator](expired/6.log.gz) admitted zero workers. All seven
processes returned 2. The [reader](expired/check.log) still rejected
the run because no matching result verification occurred. Keep that
[failed receipt](expired/result.json) separate from the two cases on
CPUs 0 through 15. The host ran other workloads and the CPU groups
have different frequency limits. This comparison cannot isolate a cause.
Neither the probe deadline nor the admission deadline changed.

With two adjacent CPUs per worker on CPUs 0 through 15, slots 0 and 1
[joined](expired-pinned/6.log.gz) while four probes expired. The
[reader](expired-pinned/check.log) again refused the run. Slot 2
reached pipeline creation but missed fence completion before the
supervisor intervened. In the earlier successful injection that same
slot finished readiness in 8,726 ms. A successful dispatch on this host
does not establish a reliable readiness bound.

## Host regression

[Host checks](reg.log.gz) included make test-host and the earlier six-board
replays. The [Rust library suite](check.log.gz) passed 549 tests with
25 ignored. [Loopback network checks](network.log.gz) passed 32 scenario
records. These checks exercise software paths independently of the guest
runs. With the same setup, use a new lab for the network suite.

```sh
make test-host
cargo test --locked --offline -p xtask --lib
make GUEST_OS=none qualification-cm5-six-replay qualification-cm5-probe-replay
make GUEST_OS=none qualification-cm5-six-deny-replay CM5_SIX_PROOF=docs/qualification/dec26/cm5-input
CM5_LAB=$(mktemp -d) timeout -k 10 360 taskset -c 20-31 make GUEST_OS=none qualification-cm5-network
```

Sharing CPUs 0 through 15 without per-machine pinning admitted
[only slot 0](expired-shared/6.log.gz). An [experimental PID 1](expired-stagger/init.patch.gz)
built with CM5_STAGGER then delayed workers by twice the slot number
in seconds after the usual link wait. This pinned trial admitted
[slots 0, 2 and 3](expired-stagger/6.log.gz). The experiment did
not restore six-way admission and is excluded from the final sources.

## Independent replay of the first 14 boots

The [checked pair](recheck.log.gz) uses fresh directories with copies
of the original console captures. The [negative receipt](initial-replay/six-damage/result.json)
was generated offline by the corrected record-cm5-six-damage target.
The original failed Make result remains in first/. The control receipt
came from the original live run. The [program hashes](programs.sha256)
and live cmp checks establish byte-identical pool and shader inputs.
The archived replay cannot establish those executable identities from
the console text alone.

The [injection](initial-replay/six-damage/2.log.gz) matches the
[rejection](initial-replay/six-damage/6.log.gz) at slot 2, map 2, offset 16,384,
attempt 0. All seven guests returned 2. The
[control](initial-replay/six-control/6.log.gz) credited each worker with four
dispatches. All 196,608 pixels matched and no retry occurred.
[Archived replay](replay.log.gz) cross-checks the raw VMM console
responses, 14 boot IDs, admission, CPU credits, the damaged dispatch,
the complete clean dispatch set and the application outcome. Mutations
include a duplicate dispatch, changed slot, missing rejection, incorrect
CPU checksum and unexpected success rows.

## Live invocation with the corrected recipe

The [new fault case](six-damage/result.json) passed the automatic
checks. Slot 2 completed the [readiness probe](six-damage/2.log.gz)
in 7,516 ms. After all six workers earned four CPU credits each,
the [coordinator](six-damage/6.log.gz) rejected the complete damaged
Vulkan tile at offset 16,384. No compute map completed.

The paired command then [failed](control-denied/check.log) in its
clean case. [Only five slots joined](control-denied/6.log.gz).
Slot 1 was absent. The harness stopped early after the coordinator
exited, so only [slot 2](control-denied/2.log.gz) has a guest console
capture. There is insufficient evidence to attribute slot 1's absence
to a specific cause. This is a failure of the combined live invocation.
The [final host regression](last-host.log.gz) passed independently.

## Independent clean retry

Using a fresh CM5_LAB and the same CPUs, the following command passed.

```sh
timeout -k 10 630 taskset -c 0-15 make -j6 test-cm5-arm CM5_ARM_CASE=six-control
```

All six slots joined. The [coordinator](six-control/6.log.gz) verified
all pixels in both stages. All [24 dispatches](six-control/dispatch.txt)
matched the assigned credits without retries. All guests exited 0.
[Pair validation](individual.log.gz) passed on the final live injection
and separate clean retry, including all six program hashes against the
first run. The [default archived replay](final-replay.log.gz) uses those
two successful individual cases. To repeat the earlier independent replay
set CM5_SIX_PROOF=docs/qualification/dec26/cm5-integrity/initial-replay.
Do not infer reliable startup under load from the replay.

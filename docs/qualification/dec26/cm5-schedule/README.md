# Six-worker guest and monitor reservations

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Parent and inputs](versions.txt) ·
[Earlier admission failures](../cm5-integrity/README.md)

The earlier software Vulkan labs included six simultaneous readiness
timeouts and one admission failure with five accepted workers. Staggering
worker startup did not restore full admission. Test a different allocation
of the same nominal half core on each emulated board. Keep the 15 s probe
and tile limits, 30 s initial admission limit, TLS, worker count, application,
shader and independent coordinator verification unchanged.

## Scope

The [contract](../../../../kernel/agentos-root-task/include/contracts/guest_scheduling_caps.h)
assigns 35 ms per 100 ms to the primary guest. The
[root task](../../../../kernel/agentos-root-task/src/main.c) gives
15 ms per 100 ms to its VMM. Normally each receives 25 ms.
No change to the service reservations, secondary guest budget, priorities,
object sizes or extra refills. The build guard restricts this opt-in
to a single cm5-*.toml profile on QEMU Arm without the selected migration
probes. The filename is a lab convention. It cannot authenticate a build.
The trusted host controls compilation, scheduling, certificates, virtual
machines and capture. VMM service can be delayed under load. Budget sums
alone cannot prove admission safety or bound completion time.

The live cases boot directly. They check the root configuration via
two serial records on every worker. The [host tests](host35.log.gz)
exercise the manager's separate configure calls for both client slots,
including cleanup on syscall failure. This does not qualify guest
reconstruction, bare metal, VideoCore, DMA containment or kernel proofs.

## Reproduction

Follow the [Arm lab setup](../cm5-integrity/README.md#reproduce)
with a private checkout and a fresh CM5_LAB per run. Reserve enough
memory for seven VMs per run. Never publish the initramfs or keys.

```sh
make GUEST_OS=none test-guest-scheduling-host
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 10 1200 taskset -c 0-15 make -j6 qualification-cm5-six-schedule
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
timeout -k 10 1200 taskset -c 16-31 make -j6 qualification-cm5-six-schedule
```

## Earlier 40 ms guest and 10 ms monitor

For the [clean pilot](guest40/pilot/6.log.gz) use the first CPU set and
`make -j6 test-cm5-arm CM5_ARM_CASE=six-control CM5_WORKER_SPLIT=1`.
The largest probe time through reap was 6,004 ms. The application verified
196,608 pixels in both maps and each worker received four Vulkan credits.

The [trial patch](guest40/trial.patch.gz) applies to the parent in
[trial inputs](guest40/versions.txt). Use it in a separate checkout
and run the commands above to select that allocation. The [pair](guest40/live.txt)
on CPUs 0 through 15 passed both cases. The largest readiness measurements
were 6,244 ms in the [damaged run](guest40/six-damage/6.log.gz) and
5,954 ms in the [control](guest40/six-control/6.log.gz).

CPUs 16 through 31 [failed before admission](guest40/links/launch.txt).
The [coordinator](guest40/links/6.log.gz) reported all six local interfaces,
but never reported link readiness or port 5306. Only two worker VMM logs
showed incoming frames before the harness stopped. This was the existing
600-poll startup limit with a 100 ms sleep per poll. No guest console
snapshots were collected on this early exit. Monitor starvation is a
hypothesis. The final lab moves 5 ms back to the monitor to test it.
The CPU groups differ and other builds shared the host. Neither the
scheduling change nor the host load alone explains a timing difference.

## 35 ms guest, 15 ms monitor with concurrent startup

Before adding the guest-entry wait, the first
[live pair](parallel-start/live.txt) passed on CPUs 0 through 15.
The peak readiness times were 6,569 ms for the fault run and 7,117 ms
for the clean control. Both verified the CPU stage and the clean
[compute result](parallel-start/six-control/6.log.gz) credited all 24
tiles. [Replay](parallel-start/replay.log.gz) passed.

On CPUs 16 through 31 the [damaged run](parallel-start/second/six-damage/6.log.gz)
rejected the expected tile. Its largest readiness time was 12,776 ms.
The [control](parallel-start/second/six-control/6.log.gz) stopped before
the coordinator opened admission. All worker VMMs had logged network
activity but the coordinator never confirmed all six links. This
[failure](parallel-start/second/six-control/result.json) left only
VMM and coordinator logs.

## Build and capture controls

[Guard tests](guards.log) used make -n in kernel/agentos-root-task
with a private BUILD_DIR, CM5_WORKER_SPLIT=1, AGENTOS_BOARD=qemu_virt_aarch64
and GUEST_PRIMARY_PROFILE=cm5-worker.toml. Override the board with
rpi5b, select GUEST_IMPORT_TEST=1, add GUEST_SECONDARY_PROFILE=ubuntu.toml,
or replace the primary profile with ubuntu.toml in separate invocations.
All four must fail at profile selection. The initial command omitted
BUILD_DIR and stopped earlier. Its diagnostic appears last.

The reader rejected [split captures under the default](mismatch-new.log.gz)
and [40 ms captures under the 35 ms profile](mismatch-old.log.gz).
The guest configuration records are diagnostic claims from a trusted
root task. They cannot measure actual consumed CPU time.

## Separate guest entry from link startup

Only the scheduling experiment waits for all six root systems to
report guest entry before launching the Linux coordinator. One shared
counter permits fewer than 600 unsuccessful polls with 100 ms sleeps.
These are polls, not a precise wall-clock bound. Time spent checking
the files and scheduling the host is additional. Entry is a sequencing
point, never evidence that Ubuntu or TLS is ready. The coordinator
still needs six live links and authenticated workers. Its previous
startup check, the 30 s pool admission deadline and the 15 s probe and
tile deadlines are unchanged. The extra wait increases the possible
total time before admission. The outer timeout remains 1,200 s.

The earlier 35 ms concurrent-start experiment used the same worker
builds, omitting the pre-coordinator guest-entry loop. To reproduce the
40 ms variant, apply its patch to the listed parent instead of combining
it with this branch. The replay here requires the 35 ms profile.

## Results with guest entry before coordinator launch

Both invocations of qualification-cm5-six-schedule returned 0. The table
reports the number of 100 ms sleeps before launching the coordinator and
the largest guest probe time through reap, including the wrong-slot
attempt on worker 0. The two measures use different clocks.

| Host CPUs | Case | Entry polls | Peak probe ms | Coordinator |
|---|---|---:|---:|---|
| 0–15 | Damaged | 140 | 6,675 | [Rejected slot 2](six-damage/6.log.gz) |
| 0–15 | Clean | 147 | 6,735 | [24 credits](six-control/6.log.gz) |
| 16–31 | Damaged | 224 | 13,147 | [Rejected slot 2](second/six-damage/6.log.gz) |
| 16–31 | Clean | 290 | 12,550 | [24 credits](second/six-control/6.log.gz) |

[First pair](live.txt) · [First inputs](programs.sha256) ·
[First wait counts](polls.txt) · [Second pair](second/live.txt) ·
[Second inputs](second/programs.sha256) · [Second wait counts](second/polls.txt)

All four CPU maps verified 196,608 pixels. Both injected jobs stopped
on the first attempt at offset 16,384 without returning a compute field.
Both clean jobs matched all pixels and all 24 dispatches with no retries.
Each run used seven Arm QEMU guests, six behind independent agentOS VMMs.
The two groups ran concurrently with other work. Two pairs cannot
establish a readiness guarantee under arbitrary host pressure.

Run `make GUEST_OS=none qualification-cm5-six-schedule-replay` to check
both archives without live boots. This validates console evidence for
each guest, the selected configuration, job outcomes and dispatches. It
cannot confirm the launch order or program identity without the trusted
launcher. Earlier schedule variants have separate logs and do not count
toward these two pairs.

## Regression scope

[Both archived pairs](both.log.gz) passed the CI replay command locally.
Separate reader tests cover negative-control mutations and explicit rejection
of wrong schedules. The [host regression](completehost.log.gz) used
the final 35 ms configuration test and the live RemoteOS-SDL service.
See the [service setup](../cm5-join/README.md) and verify the
[binary digest](../cm5-join/remoteos-sdl.digest) before running
`make test-host REMOTEOS_SDL_BIN=/absolute/path/to/remoteos-sdl`.
The service was unavailable on the first host pass inside make gate.

The [default gate](gate.log.gz) ran with the four-board SDK using
`timeout -k 20 2400 taskset -c 16-31 make gate` and exited 0.
It recorded 47 board PASS lines including guest network, block,
console, negative image tests, child isolation and two-guest routing.
After NIC reattachment and peer destruction the first recreation
request returned not ready. The second succeeded with a fresh handle.
The gate began during the 40 ms trial and overlapped work on the
opt-in profile. Its OS builds did not enable the worker split. The
manager host test in that run used 40 ms. Rerunning make test-host
exercised the final 35 ms variant and the live display service.
No claim of a clean, single-revision full gate or physical boot follows.

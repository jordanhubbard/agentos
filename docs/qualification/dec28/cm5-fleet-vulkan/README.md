# Six mixed workers with Vulkan readiness and one-use admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Host and input versions](versions.txt) ·
[Scenario](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs) ·
[Dispatch checker](../../../../tools/cm5-pool/test_dispatch.c)

## Run

Follow the [mixed worker setup](../cm5-worker-fleet/#reproduce) through
the environment exports. Use the same private ARM sysroot and add the
[Mesa packages](../../dec26/cm5-arm-vulkan/#reproduction) to it before
running Make. The x86 host supplies Ubuntu 26.04 lavapipe with LLVM 22,
libz3 and the libraries in CM5_X86_MESA. The ARM guests use LLVM 21.
Use the tested library and kernel versions. Keep the credentials and
initramfs private. The host needs enough memory for six concurrent
1 GiB machines plus the coordinator, voters, staging and QEMU overhead.

```sh
set -eu
umask 077
for test in fleet-vulkan fleet-no-icd worker-fleet worker-race; do
  lab=$(mktemp -d)
  timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-$test" CM5_LAB="$lab"
done
make GUEST_OS=none qualification-cm5-fleet-replay CM5_LAB="$(mktemp -d)"
```

## What ran

One Linux host runs the TLS coordinator, three etcd voters and six
QEMU guests. Slots 0, 2 and 4 use AArch64 virt with four Cortex-A57
vCPUs under TCG. Slots 1, 3 and 5 use x86-64 q35 with four KVM vCPUs.
Each independent Linux boot restores signed policy 17 and consumes its
own certificate-bound start. The coordinator checks per-slot binary
pins. Each worker must pass its own full-length shader probe before
contacting the coordinator. All six workers must join before map one.
The pool uses a single application interface for CPU and compute stages.

The [positive run](notify-qualification-cm5-fleet-vulkan.gz) took
17.35 seconds in Cargo. The [coordinator](final-coordinator.log.gz)
compared all 196,608 pixels per stage against a scalar reference.
Both maps had zero errors and 44,979 pixels at the iteration limit.
All 12 policy acknowledgements matched. The CPU split was 3/5/3/5/3/5.
Vulkan completed 1/7/1/7/1/7 tiles with no retries. Credit can vary
with scheduling. The checker requires all six contributors and matches
24 distinct ranges of 8,192 pixels each with their slots and attempts.
See [0](final-arm0.log.gz), [1](final-x86-1.log.gz),
[2](final-arm2.log.gz), [3](final-x86-3.log.gz),
[4](final-arm4.log.gz) and [5](final-x86-5.log.gz).
[Replay](gib-qualification-cm5-fleet-replay.gz) rejected a duplicate,
a missing range, a missing probe step, false credit and a missing
completion record before checking the original again. CI runs this
replay separately from live guest qualification.

## Admission failure and teardown

With just the driver manifest omitted from [slot 2](denied-arm2.log.gz),
vkCreateInstance failed before that worker contacted the coordinator.
All six start records had version one. [Five workers joined](denied-coordinator.log.gz)
and the coordinator denied admission at map zero. No work was dispatched.
The original [timeout](timeout-qualification-cm5-fleet-no-icd.gz) showed
that process exit alone left an idle guest waiting beyond the 45 second
harness limit. The coordinator now attempts TLS close_notify once per
joined nonblocking socket on failed initial admission. It never waits for
a shutdown reply. A failed write or a partition can still leave a worker
waiting for its existing request timeout.

The [rerun](notify-qualification-cm5-fleet-no-icd.gz) passed in 40.53
seconds including provisioning. The five waiting workers reported loss
of the request stream at map zero and all six guests exited with status
2 from the worker. Compare the identical [positive](final.sha256) and
[negative](denied.sha256) executable and shader hashes. Grants remain
spent. Reconcile and fence the old instances before issuing new ones.

## Limits

The [CPU regression](final-qualification-cm5-worker-fleet.gz) exposed
an early [kernel memory panic](oom-x86-5.log.gz) at 512 MiB. The lab
now budgets 1 GiB for every guest, including the duplicate race. This
is a test configuration choice. It does not establish a minimum RAM
requirement or identify the kernel allocator's underlying failure.

All tests use cooperative Linux workers and trusted console traces.
Lavapipe runs on CPUs. Physical VideoCore, seL4 admission, DMA protection,
network partitions between physical machines and Gigabit performance
remain outside this evidence. Cargo durations include lab setup and
teardown. They do not measure rendering speed.

## Regression records

After standardizing guest memory, [run one](gib1-qualification-cm5-worker-fleet.gz),
[run two](gib2-qualification-cm5-worker-fleet.gz) and
[run three](gib3-qualification-cm5-worker-fleet.gz) passed in 14.45,
14.90 and 16.10 seconds. The [duplicate race](gib-qualification-cm5-worker-race.gz)
again admitted one of two contenders. [Host checks](host.gz) passed
with formatting, make GUEST_OS=none policy-check, make test-host with
a fresh BUILD_TMP_DIR and cargo test --locked --offline -p xtask
(686 passed and 80 ignored). Each live qualification target explicitly
selects its integration test. Run test-cm5-members, test-cm5-timeouts
and qualification-cm5-network with GUEST_OS=none and a fresh CM5_LAB
each. The recorded host runs used taskset -c 24-31 for these checks.
The live QEMU scenarios used 0-23 and sometimes ran concurrently.
The .rc files record Make exit status. The failed 512 MiB and original
timeout records are retained alongside the passes.

The last [Vulkan run](gib-qualification-cm5-fleet-vulkan.gz) and
[missing manifest run](gib-qualification-cm5-fleet-no-icd.gz) repeated
the passes in 17.64 and 41.65 seconds with the same worker, init,
shader and checker hashes. Logs with the gib-positive and gib-denied
prefixes capture these individual consoles. The replay uses the earlier
final-prefixed positive consoles with the identical 1 GiB Vulkan topology.

[Membership](notify-test-cm5-members.gz), [timeouts](notify-test-cm5-timeouts.gz)
and [network regression](notify-qualification-cm5-network.gz) passed,
including the missing-worker and stalled-join scenarios. The existing
[dispatch](final-qualification-cm5-dispatch-replay.gz) and
[probe](final-qualification-cm5-probe-replay.gz) replay suites passed.

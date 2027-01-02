# Arm progress at worker, service and manager boundaries

[Criteria](criteria.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Reader](../../../../xtask/tests/management/period/stores.rs) · [Probe](probe.c)

The [5 ms schedule](../arm-progress-half/) still missed admission.
Whole-submission vCPU measurements include SSH and waiting before the
first operation. This experiment measures inside the original stock Arm
image, between the manager's third and fourth progress loads. These
bracket the Linux manager's 500 ms wait plus parts of two serial
exchanges. They are not an exact 500 ms slice.

## Method

One private KVM Linux manager submits through agentos-place over SSH to
a single Arm virt TCG vCPU, direct loader, no PC or installed disk.
Stock Microkit debug, first worker 2000/10000 us. Unchanged admission
threshold of 4096 at reply four. Controls have no plugin. No probe or
new cap inside the guest. This host plugin has privileged access to the
emulator. Use only in this disposable lab with a trusted toolchain and
private files, never in a tenant environment.

[Disassembly](sites.txt) covers the same virtual addresses across all
seven user ELFs. The probe matches PC and opcode before registering a
memory callback. It checks access direction, address, width and vCPU.
W is the worker's 64-bit progress store after a refused IPC. D is the
private service's denial increment. The two initial unauthorized
commands and one malformed replacement also increment D. R is the
admission manager's load of worker progress. Both private services
use the same ELF. Only the first pair is admitted here. The reader
checks the store sequence and both counters against all six wire
replies, with the usual receipt and inspection or short refusal.
A second active worker is outside this probe's contract.

The plugin buffers at most 131072 events and writes only at R6.
The reader binds the header to the submitting QEMU PID and both TCG
thread samples. Between R3 and R4 it partitions every adjacent interval
into W→D, D→W or a boundary fragment, retaining even long gaps. The
window sums must recover the endpoint differences. Host monotonic,
thread CPU and idle-to-resume callback intervals are separate
measurements. Idle callback time can include host delays. Do not sum
CPU and idle as mutually exclusive processor states. Neither direction
is pure kernel time. The instrumentation itself adds work.

## First series on CPUs 16–23

[Results](live/observations.json). The separate pilot passed with
10661 events. The eight-job comparison passed placement in 2/4 controls
and 1/4 probes. All 24 instrumented manager reads agreed with wire
progress. All five failed jobs remained failed. Table units are ms
except the last two columns, median µs for intervals below 1 ms only.

| Trial | R3 → R4 | Wall | Thread CPU | Idle | Gaps ≥1 ms | W→D | D→W |
|---|---|---:|---:|---:|---:|---:|---:|
| 2 | 45 → 1325 | 561.21 | 172.60 | 375.07 | 52 | 26.86 | 28.66 |
| 3 | 157 → 4803 | 524.47 | 155.67 | 366.03 | 49 | 8.37 | 9.14 |
| 5 | 162 → 1607 | 523.34 | 167.71 | 342.46 | 49 | 16.60 | 18.27 |
| 8 | 164 → 3070 | 548.94 | 168.13 | 370.81 | 48 | 8.63 | 9.37 |

Trial 5 had the same number of long gaps as trial 3, less idle time and
more thread CPU time, yet made 1445 increments versus 4646. Both
directions were slower even among short intervals. In trial 8 their
medians were close to trial 3 but their means were 14.20 and 15.78 µs
versus 9.07 and 9.92 µs. A median alone misses that variation. This
evidence cannot identify a particular scheduler or CPU frequency as
the cause. Failed controls establish that the plugin is unnecessary
for a miss. They do not measure the effect of adding it.

## Reproduction

Use [the 5 ms build prerequisites](../arm-progress-half/), the
[QEMU header pin](../../dec24/trace-scheduler/header.sha256), GLib
development headers and the [recorded versions](versions). Use fresh
private directories. Example Bash for this [CPU layout](cpus.txt).

    set -eu
    umask 077
    ulimit -c 0
    export MGMT_DEPS ARM_INPUTS QEMU_PLUGIN_INCLUDE
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export ARM_PROBE_WORK=$(mktemp -d)
    export ARM_PERIOD_OUT="$ARM_PROBE_WORK/images"
    make GUEST_OS=none arm-progress-half-images
    make GUEST_OS=none arm-progress-store-probe
    MGMT_RESULT="$ARM_PROBE_WORK/pilot" taskset -c 16-23 make GUEST_OS=none test-arm-store-pilot
    MGMT_RESULT="$ARM_PROBE_WORK/live" taskset -c 16-23 make GUEST_OS=none collect-arm-progress-stores
    MGMT_RESULT="$ARM_PROBE_WORK/performance" taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none collect-arm-progress-stores
    cargo test --locked --offline -p xtask --test management

The pilot command propagates the placement outcome. Collection succeeds
when the diagnostic report can be computed, including verified failures.
Inspect each .rc and observations.json. A missing or malformed observation
must fail the reader. There is no aggregate placement pass field.
The first series used the existing rebuilt stock payload from the
5 ms experiment and ran collection before adding the report target.
The reader then ran separately on the saved files with the same
MGMT_RESULT and make GUEST_OS=none report-arm-progress-stores.
The first report preceded the short median fields. The archived
observations use the updated computation.

## Separate follow-up on CPUs 0,2,4,6,8,10,12,14

The second command repeated the full order with a different inherited
CPU set and the report target integrated. This was exploratory, after
seeing the first series. [All eight placements](performance/observations.json)
passed including the four controls. Minimum count was 4255, only 159
above the required 4096. The table uses the same units and filters.

| Trial | R3 → R4 | Wall | Thread CPU | Idle | Gaps ≥1 ms | W→D | D→W |
|---|---|---:|---:|---:|---:|---:|---:|
| 2 | 94 → 5422 | 569.17 | 175.92 | 387.51 | 52 | 4.20 | 4.50 |
| 3 | 366 → 9427 | 523.33 | 154.87 | 366.45 | 48 | 4.11 | 4.44 |
| 5 | 361 → 8875 | 520.33 | 150.85 | 364.44 | 48 | 4.22 | 4.56 |
| 8 | 423 → 7163 | 548.11 | 165.64 | 379.37 | 46 | 6.37 | 7.00 |

Both direction medians were lower on every observed follow-up. The
[host topology](cpus.txt) lists maximum frequencies, not observed rates.
The mask applies to the harness, manager and Arm emulator together.
The series were sequential on a shared machine. Do not interpret this
as isolating core type, frequency, host contention or manager latency.
A stronger comparison would interleave masks with fixed manager
placement and repeat without the probe. The standard launcher, guest
binaries, SSH policy and admission gates are unchanged. No physical
or installed-pair claim follows.

## Checks

The initial management test run failed the direct parser mutation
for a missing terminal newline. The file loader guarded that case,
but the direct analyzer did not. The analyzer now requires complete
framing. Both following management runs passed 73 tests, 94 ignored.
The last includes replay of the two series with 16 distinct managers
and the separate pilot. Mutations include altered direction, progress,
denial, PID, repaired wire checksums, substituted trace, missing
newline and truncated or concatenated gzip. The reader also exercises
the exact 1 ms boundary. The observation summary carries no overall
pass flag. Collection status does not supersede individual placement
failures.

    mkdir "$ARM_PROBE_WORK/scratch"
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$ARM_PROBE_WORK/scratch"

Both host checks passed, including 754 focused xtask tests with 214 ignored.

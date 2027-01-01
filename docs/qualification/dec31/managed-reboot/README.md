# Target restarts under an independent SSH manager · #468

[Criteria](criteria.md) · [Base](base) · [Runtime harness](../../../../xtask/tests/management/reboot.rs) · [Management trust boundary](../../../TCB.md#dedicated-management-guest)

## Procedure and interpretation

Keep installation and runtime credentials separate. Within the runtime
role, open a pinned SSH connection to the diskless KVM management VM
and retain the same shell. Save the previous boot's console and cursor.
Quiesce control commands. In this lab the Arm workers are both retired
and PC99 reports its survivor suspended before the cut. Kill and reap
only the disposable TCG target with SIGKILL. Check the same shell and
an empty console increment before starting a new target process with
the same disk and private serial paths. Check the same SSH process,
remote shell PID, UID 0, role and management boot ID again after the
new boot and after verification. Independent connections read the
console. Key revocation, denied new login and enrollment replay checks
still run at the end of each stage.

The management boot ID can stay constant while all target sequence
numbers reset. Record the process exit and new launch independently.
Never use serial output alone as authorization to restart. After an
unconfirmed shutdown, fence the target and resolve any outstanding
command before reuse. Do not resend old commands. For this private
Arm protocol, a read-only continuation at sequence 14 must return
WRONG_SEQUENCE without counters. The new STATUS at sequence 1 must
return epoch 1 with no active or retired workers and zero counters.
The harness then runs both workers and verifies progress, eviction,
cross-write fault and final retirement again. This cannot prevent
replay of a matching low sequence across boots. Trust the private
link and operator. The PC99 check requires a new root task, survivor
response, display marker and parking message.

The archive consists of four numbered frames. The first holds the
original boot. The next two contain zero bytes after completion and
during the outage respectively. The fourth must exactly match the
fresh suffix of the full snapshot. Each archive has a separate digest.
Keep a trusted copy of the pin outside mutable storage. No skipped
bytes means the retained cursor remained continuous. An undelivered
byte before the collector or a silent target would leave no such record.

## Reproduce

Follow the [same-disk prerequisites](../arm-installed/) including
MGMT_ARM, MGMT_DEPS, MGMT_WRITER and GNU_EFI_SOURCE. Use two new
absolute result directories. Preserve the entire test output and
require successful Make exits. The four-role run also checks management
reenrollment. The second target installs the Arm virt disk first.

    MGMT_PROFILE=compact MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-management
    MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-arm-installed
    make GUEST_OS=none qualification-management-reboot-replay
    cargo test --locked --offline -p xtask --test management --bin agentos-console
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

All physical operations remain deferred. PC99 uses the QEMU diagnostic
tap at 0x3f8. The HP USB serial path remains unknown. The Pi disk is
only read back by the four-role run. Both Arm runtime cases use virt
and external U-Boot. This does not exercise a Pi firmware boot,
physical link recovery, power-loss durability or automatic failover.

## Observations

[Versions and pins](versions). All times below are host monotonic
seconds from just before the kill request, including the deliberate
management checks and polling. Ready means the harness observed the
new diagnostic marker. These are single samples, not service downtime
bounds. The connection was challenged at four points. This does not
measure continuous SSH latency during reboot.

| Target | Reaped | Shell answered while absent | Relaunch began | Ready observed | Console bytes before + after |
|---|---:|---:|---:|---:|---:|
| [PC99](pc99/events.jsonl) | 0.003437 | 0.004060 | 0.650031 | 6.809693 | 10253 + 10253 |
| [Arm virt](arm/events.jsonl) | 0.002062 | 0.003358 | 0.574109 | 1.613364 | 3135 + 3135 |
| [Installed Arm virt](installed/events.jsonl) | 0.001448 | 0.001964 | 0.645258 | 1.458016 | 3135 + 3135 |

The [four-role run](final.log.gz) passed both integration tests in
151.75 s. The [same-disk run](installed.log.gz) passed in 66.11 s
with [disk identity and digest intact](installed.json). Both Arm
cases rejected [sequence 14](arm/stale.json) and required fresh
[worker control](installed/node.jsonl). Earlier successful pilots
([four roles](pilot.log.gz), [same disk](same.log.gz)) preceded
the four-frame audit. The [offline replay](replay.gz) checked all
three recorded histories and refused a changed byte and substitution
of the first frame for the fourth in each. Offline replay cannot
establish session liveness. [Components](components.gz) passed
six console and seven management tests, with three integration
tests run separately above. [Host](current-host.gz) passed with 667
focused tests and 153 ignored. The replay-only test was added after
starting the live runs. No target or seL4 image change or OS gate claim.

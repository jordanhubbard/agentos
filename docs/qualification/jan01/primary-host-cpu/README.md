# Keyboard-installed PC99 on Intel KVM paired with Arm virt TCG

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Versions](versions) · [Order](order) ·
[Replay](../../../../xtask/tests/management/primary/host.rs)

The [earlier pair](../installed-usb-pair/) missed an eight-second SSH
deadline and an independent Arm progress floor. Keep the installed
PC99 and Arm disk pins, q35, firmware, management roles and original
deadlines. Change only the PC accelerator and CPU model from TCG with
EPYC-Milan-v2 to KVM with host CPU. This tests a different CPU contract.
The PC99 diagnostic still needs the emulated COM1 path. The Arm target
still runs on TCG. The two separate KVM managers communicate over
private links. All drives are private files or temporary overlays.

**Keep the host profile opt-in.** The [control](control.gz) passed.
Only one of three host trials completed both placements. The Arm after
column gives the two progress counter samples at the ends of the manager
windows, one per boot. PC times are launch through reply in microseconds,
including read-only recovery on the second boot. The second submission
time alone ends at SSH return with discarded stdout.

| Run | Host CPUs | PC first | PC second | Second submission | Arm after | Result |
|---|---|---:|---:|---:|---|---|
| [pilot](pilot.gz) | 16,18,20,22 | 1592248 | — | — | 2154 | Arm refused |
| [control](control.gz) | 0,2,4,6 | 5428935 | 5721840 | 5367178 | 9212 / 14917 | passed |
| [fast](fast.gz) | 0,2,4,6 | 969893 | — | — | — | PC refused |
| [repeat](repeat.gz) | 16,18,20,22 | 1553857 | 2614877 | 2261279 | 4938 / 7253 | passed |

* The pilot [PC receipt](pilot/runtime/reconciled.json) retired all
  32 calls. Arm reached 2154 from 106 over 500,067,034 ns. The
  [submission](pilot/runtime/arm-submission.json.gz) and subsequent
  [inspection](pilot/runtime/arm-refusal.json) returned no success.
  No second placement followed. Null thread samples do not measure
  zero scheduler wait.
* The [fast capture](fast/runtime/pc.serial.gz) shows admission, denied
  memory access and a rejected survivor report. Its two pressure
  samples were 880 and 20 µs. Their sum fails the strict
  [budget check](../../../../kernel/agentos-root-task/src/pc99_survivor.h)
  against [1000 µs](../../../../kernel/agentos-root-task/include/contracts/pc99_ipc.h).
  The [workload](../../../../tests/platform/pc99_ipc.c) uses a fixed
  iteration count before the denied write. That count does not guarantee
  the required scheduling-context consumption. The observed samples
  suffice to explain the refusal, without identifying a hardware cause.
* The [repeat](repeat/result.json) exercised both fresh manager pairs,
  including [PC discard](repeat/second/targets.json.gz) and [Arm
  discard](repeat/second/arm-interval.json.gz). The host reader checks
  launch arguments against the prior TCG pair with exactly the two PC
  substitutions. It checks the owned PC process's KVM VM and single vCPU
  descriptors, affinity, and process IDs against the completed placements.
  PIDs and procfs snapshots are trusted local evidence, not attestation.

The original CPU selections and some run intervals overlap. Affinity
does not reserve cores. The timing observations are not a controlled
speedup comparison. No physical HP, AMD KVM, nested VMX, guest OS,
Pi board or physical device test follows from these runs.

## Repeat

Follow the [primary kit prerequisites](../primary-placement/#reproduce)
and set kit to the absolute directory holding the four pinned files.
Use a Linux x86 host with KVM and matching procfs descriptor names.
The saved trial used an Intel Core i9-14900KF. Select available CPUs.
Use fresh private outputs for each invocation. The control stays on TCG.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    out=$(mktemp -d)
    MGMT_RESULT="$out/control" taskset -c 0,2,4,6 make GUEST_OS=none test-primary-placement
    MGMT_RESULT="$out/host" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-host-pair

The local [replay](replay.gz) passes on the saved evidence. The
[screen](screen.gz) must return Make status 2 for this rejected series.
[Management](management.gz) passed 58 with 84 ignored and [host](host.gz)
passed 754 focused xtask tests with 214 ignored. The live targets above
are separate invocations.

    make GUEST_OS=none test-primary-host-replay
    make GUEST_OS=none test-primary-host-screen
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

# Cold restart of the installed QEMU pair
For separate installer and runtime processes, saved media, preflight and
bounded SSH access see [Persistent QEMU pair](../../jan01/usb-persist/).

[Criteria](criteria.txt) · [Versions and disk pins](versions) ·
[USB pair setup](../usb-pair/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The new test uses the **QEMU-only** admission installer. The x86-64
manager boots under KVM and writes two disposable USB disks. The targets
are PC99 under TCG with a snapshot overlay and Arm virt under TCG with
a read-only disk and a separate pinned boot binary. Neither machine
runs a resident cluster service. Each has a separate Linux management
VM. This setup exercises process loss and a fresh boot on one host.

## Protocol

1. Start from the same disk files the installer just wrote. Run the
   PC survivor and Arm progress jobs with journal publication and
   /dev/full as CLI output. Inspect both claims before revoking access.
   Leave two additional reservations unresolved. Exercise the guarded
   Arm STATUS timeout. Kill the managers, reap the targets, require
   both SIGKILL receipts and check the four records offline.
2. Generate fresh service credentials and firmware copies. Move the
   two disks and the Arm boot binary into new scratch space. Check
   device, inode, length and digest against the original open files
   across both runs. Use old private keys only for refusal tests.
3. Before placing fresh work, test the old boot IDs against the new
   services through their current pinned SSH connections. With current
   boots, resubmit both old completed IDs and both unresolved IDs through
   the same journal. Demand distinct stale-boot, already-completed and
   reservation failures with empty stdout.
4. Execute new requests using that journal and reconcile each live
   result. After teardown and removal of VM scratch, use journal-list
   offline and match both new receipts and the four original records.

The journal is trusted private operator storage. Its duplicate check
requires all submitters to use it. An unresolved request stays unresolved.
This is operator-driven cold restart of predefined jobs. It gives no
general failover, partition fencing, workload checkpoint, exactly-once
or physical recovery guarantee.

## Repeat

Use the [same inputs and environment](../usb-pair/#repeat) including
PC99_ADMIT_DISK, MGMT_ARM, USB_MODULE, MGMT_DEPS and MGMT_PROFILE.
Keep a private scratch filesystem supporting O_TMPFILE. Use new paths.

    umask 077
    work=$(mktemp -d)
    unset INSTALLER_PRIVATE_EXPORT AOS_PC99_DISPLAY AOS_LATE_TX AOS_LATE_UART
    MGMT_RESULT="$work/first" make GUEST_OS=none test-usb-placement-restart
    MGMT_RESULT="$work/legacy" make GUEST_OS=none test-usb-placement-journal
    MGMT_RESULT="$work/traced" AOS_LATE_TX=1 taskset -c 8,10,12,14 make GUEST_OS=none test-usb-placement-restart
    MGMT_RESULT="$work/plain" taskset -c 0,2,4,6 make GUEST_OS=none test-usb-placement-restart
    make GUEST_OS=none test-usb-placement-replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Runs overlap on a shared host. AOS_LATE_TX adds a QEMU chardev log
for the [late response test](../late-tx/). It may affect timing.

## Results

[First run](first/result.json) stopped before the second manager pair.
The original helper timed out (142), the retry was guarded (1), and
the independent reader exited 143 with 0 of 39 bytes. See
arm-runtime-restart/late-read.json in [records](first/logs.tar.gz).
Neither the cause nor reliable recovery from this case is established.
[Existing journal test](legacy/result.json) passed. The two separately
started restart trials below passed with unchanged deadlines.

| Trial | Test process seconds | PC calls before / after | Arm progress first | Arm progress second |
|---|---:|---:|---:|---:|
| [Transmit logging](cold/result.json) | 102.44 | 32 / 32 | 826 → 6427 | 654 → 7312 |
| [Plain](plain/result.json) | 101.85 | 32 / 32 | 114 → 8326 | 419 → 10038 |

Times include provisioning and fault injection. They do not measure
downtime. Each run recorded [six challenged requests](plain/challenges.jsonl)
and [eight disk observations](plain/disk-identity.jsonl). The
[initial inventory](plain/inventory.json) survives in the [final
inventory](plain/restart/inventory.json) including the two unconfirmed
requests. Four distinct manager boot IDs per run, eight across both.
Archived logs exclude build and admin transcripts. They may contain
terminal control characters. No operator keys or images are bundled.

The [replay](check.gz) reads both saved journals through agentos-place
in private scratch and checks identity rows, manager exits, challenges,
inventories and live witness records. It rejects a changed disk phase,
substituted boot, damaged completion and changed inventory. It cannot
prove liveness. [Management](finalunit.gz) passed 19 tests with 25
ignored by default. The runs above invoke ignored scenarios separately.
[Host](finalhost.gz) passed with 718 library tests and 195 ignored.
Two earlier replay development builds failed on a reference comparison
and missing Unix trait import. Both are retained. This change adds
integration and replay coverage only. No runtime code changed.

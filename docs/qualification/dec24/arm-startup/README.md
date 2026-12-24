# ARM EFI startup under management SSH

Historical polling experiment. The [current launcher](../arm-poll/README.md) uses passive sampling on the success path.

[Acceptance](../../acceptance.md#arm-management-installer-startup-496) ·
[Issue 496](https://github.com/jordanhubbard/agentos/issues/496) ·
[Harness](../../../../xtask/tests/management.rs)

The [earlier timeout](../remote-fence/mgmt495.json) left 150 serial bytes
before firmware attempted the boot device. That run had no CPU trace.
The following observations constrain the cause of similar delays. They
cannot establish what happened inside that original process.

## Short disposable probes

QEMU 10.2.1, AAVMF 2025.11-3ubuntu7.4, virt, Cortex-A57, one vCPU,
1 GiB RAM, no network. Both USB disks used the management suite's
writer and fresh enrolled sparse target. Four probes started at a
time on a shared Linux host. These probes stopped after checking startup.
No installation success is inferred from reaching the scan.

* In rounds 61–70 the monitor received its first request after 8 s.
  Seven of 40 timer traces had a jump larger than 62,500,000 counts
  between consecutive timer 1 compare writes. All 40 reached the scan.
* In rounds 71–80 the first two processes used default TCG and the
  other two used single-thread TCG. Two of 40 still lacked a boot
  selection at 8 s. For these two, four passive samples at two-second
  intervals ended at the same timer setting with IRQ deasserted. At
  16 s the host sent read-only monitor queries. Both guests were
  running with PC 0x7f621a04, the return after a wait-for-interrupt
  instruction in this firmware. Interrupt 27 was acknowledged and
  timer updates resumed. Both reached the scan. See the
  [single-thread case](77-4.txt), [default case](78-2.txt) and
  [timer jumps](gaps.txt). The last column is a counter difference.
  The first four timestamps precede the request, the fifth marks its
  dispatch, and the last timer sample followed it by two seconds.
* Single-thread TCG with instruction counting, shift 3 and sleep off,
  produced [no bootable option](icount.txt) on four of 40 starts.
  That configuration was discarded.

To repeat these observations outside the four-role suite, use its
ARM installation command in fresh private scratch with the same
pinned files and blank enrollment. Replace the serial socket with
`-serial file:serial`, use `-monitor stdio` in place of QMP and
`-trace events=trace-events,file=irq` with the following file.

```text
arm_gt_*
gic_acknowledge_irq
usb_xhci_slot_address
```

Compare the last three trace lines at 8, 10, 12 and 14 seconds before
sending `info registers`, `info usb`, `info status`, `info irq` and
`info clocks` at 16 seconds. Inspect the timer again after two seconds
and check the serial file after eight. Quit the emulator and discard
the private target. Use a 30-second outer timeout. The experiment
is timing-sensitive. Avoid publishing raw register or RAM contents.

## Bounded workaround

The management harness now observes the timer trace size before each
QMP sample, starting after two seconds. It requests status, the CPU
program counter and processor state, and the number of USB disks.
While waiting for the writer it samples again after four seconds plus
SSH polling time. After the scan starts it samples at 30-second
intervals. The monitor socket is confined to private test scratch.
The SSH guest has no monitor access. Queries can disturb scheduling
and wake an idle event loop. No reset, resume or new attempt is sent.
The original 430-second marker and 465-second shutdown limits apply.

An [injected prelaunch pause](pause.jsonl) recorded zero timer bytes,
two devices, PC zero and no firmware output. The [run failed](pause.json)
as required. The residual issue is identifying why timer delivery can
stop absent external monitor activity. Neither TCG threading mode
eliminated the symptom. No physical Pi or production firmware claim
follows from this workaround.

## Full suite

Follow the [management setup](../../dec21/management/README.md).
Use fresh, nonexistent results directories under the private work area.

```sh
unset AOS_TEST_MGMT_PAUSE
if AOS_TEST_MGMT_PAUSE=1 MGMT_RESULT="$work/paused" make qualification-management; then
    exit 1
fi
jq -e '.passed == false and .error == "injected ARM prelaunch pause"' "$work/paused/result.json"
for n in A B C; do
    MGMT_RESULT="$work/run-$n" make qualification-management || exit 1
done
```

Three fresh runs returned success. Each retained both image digests,
all four SSH access and rejection checks, post-stop counter stability
and cleanup. None hit the original timeout, so these runs cannot
establish its absence under other loads.

|Trial|Elapsed|Selected evidence|
|---|---:|---|
|[A](A.json)|136.18 s|[Startup](A.jsonl), [roles](A-roles.json), [worker](A-node.jsonl)|
|[B](B.json)|130.11 s|[Startup](B.jsonl), [roles](B-roles.json), [worker](B-node.jsonl)|
|[C](C.json)|134.80 s|[Startup](C.jsonl), [roles](C-roles.json), [worker](C-node.jsonl)|

The same test source passed `cargo test --locked --offline -p xtask`
(394 passed and one ignored in the main binary) and
`make test-host policy-check` over af21ef7616.

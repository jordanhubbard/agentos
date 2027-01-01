# Check the Arm control transmit log under a guarded timeout

[Criteria](criteria.txt) · [#468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Earlier PL011 trials](../late-uart/) · [Reader](../../../../xtask/tests/management/reboot/tx.rs)

This optional test selects a socket chardev logfile only for the private
Arm control transport. QEMU truncates the first boot's file at restart.
The initial [trial diff](trial.patch.gz) copied the snapshot through the
owned QEMU process after the abandoned read. The final harness takes a
bounded snapshot from its working directory at that point, even when
the independent read failed. It keeps one byte beyond the expected
length to detect excess output. PL011 tracing stays off.

Reconstruct the first 585 bytes using the stale STATUS and 14 SSH
receipts, including the duplicate sequence 6. Reconstruct the final 39
from the last STATUS 13 counters. The live comparison requires all 624
bytes and the original guarded timeout, refusal and independent SSH
capture. The tests check every proper prefix of the final frame and
reject modified bytes and extra frames. QEMU's [write logging](https://github.com/qemu/qemu/blob/v10.2.1/chardev/char.c)
can also record failed writes. Treat this as evidence of attempted
transmission only. Only the separate reader proves observed reception.
These records contain worker state. Keep management outputs private.

## Reproduction

Use the [pinned installed pair inputs](../usb-pair/) with QEMU 10.2.1,
no UART tracing, KVM and fresh private paths. The Make test and its
result.json must both pass. Inspect the retained control.tx on failure.
No target changes or new access from an agent are involved.

    umask 077
    unset AOS_LATE_TX AOS_LATE_UART
    work=$(mktemp -d)
    MGMT_RESULT="$work/opt" make GUEST_OS=none test-usb-placement-tx
    MGMT_RESULT="$work/plain" make GUEST_OS=none test-usb-placement
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none test-host

## Results

[tx1](tx1/) passed. [tx2](tx2/result.json) stopped before restart,
with 3,459 progress events over 500,069,915 ns against a minimum of
4,096. Both subsequent concurrent runs passed on CPU sets
[8,10,12,14](fast/) and [16-19](efficient/). All three successful logs
matched in replay. The [final opt-in test](opt.gz) matched 624 bytes
and the independent delayed response. The [normal run](plain/result.json)
failed earlier with 2,111 events over 500,214,555 ns. No request
was retried. The two admission failures cannot diagnose the earlier
zero-byte late reads. Per-run archives include logs and receipts.

A fresh [plain 8,10,12,14 run](plainfast/result.json) reached the
guarded retry but the remote reader exited 143 with 0/39 bytes.
No chardev log exists for this run. Instrumentation can change timing.
No reliability fix, failure attribution or physical result follows.
[Host](host2.gz) passed including 717 xtask tests with 195 ignored.
[Management](unit2.gz) passed 18 active with 21 ignored. Formatting
passed. No target OS code changed.

# Arm serial input and scheduling experiments

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Acceptance criteria](../../acceptance.md) ·
[Paired protocol](../trace-paired/README.md)

## UART regression

Run `make test-serial-rx QEMU_TEST_TIMEOUT=300` with the normal Arm
SDK and QEMU dependencies. This is a separate pressure image on virt,
Cortex-A57, one vCPU, TCG. The host connects a private Unix socket to
the emulated PL011 and logs its output. After batches 10 and 50 it sends
abcdefgh and ijklmnop. At generations 40 and 90 the client requires
8 and 16 cumulative bytes with clean flags **before** the read operation
can poll the hardware. It checks the read result and all eight bytes in
its shared slot each time. The run must also finish the 100-generation
paired workload. Diagnostic clients still share input on port zero.

The [old driver](before.log) reported zero at generation 40. With only
the driver changed among [before](before.inputs) and [after](after.inputs)
inputs, [both bursts passed](after.log). The [final repetition](final.log)
uses bounded host socket setup and writes. The live receiver uses the
single reserved badge 1 for IRQ 33. The [board](../../../../kernel/agentos-root-task/src/system_desc_aarch64.c)
assigns the notification and [root](../../../../kernel/agentos-root-task/src/main.c)
mints serial endpoint badges with low 32 bits clear. No endpoint frame
size or cap checks changed. Additional signal sources would require a
new badge contract.

The pinned seL4 [signal completion path](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/notification.c#L325-L341)
sets the badge without clearing the IPC message length. In a diagnostic
boot [both signals had nonzero lengths](rx.log). Treating these as
endpoint requests left the FIFO undrained. [Device events](uart.log)
show two CPU acknowledgements of IRQ 33, two FIFO drains and two
re-enables after correcting dispatch. These are filtered QEMU device
events from that diagnostic boot. The permanent test uses guest
observations alone. No physical UART or USB adapter was tested.

## Scheduling experiment

On 2ee5d3bd39, [bind the original serial context](notification.patch)
to the IRQ notification as well as the driver TCB. On blocking receive
the driver [returns that context](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/endpoint.c#L146-L159).
The caller pays for service execution during the call. A
[notification can donate](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/notification.c#L32-L46)
the driver's context for asynchronous work. All three reservations
remained 2 ms per 50 ms. This changes budget attribution and requires
separate exhaustion and fault analysis. The shipping service retains
active scheduling and full frames.

Each listed boot passed protocol checks. Medians use the guest's
62.5 MHz counter. Negative deltas mean the traced side was faster.
Both batch and combined limits held in all six boots.

|Direct request|Plain ticks|Traced ticks|Rate loss|p99 increase|
|---|---:|---:|---:|---:|
|[Full 1](full/1.log)|3687.5|4307.5|14.39%|12648.90%|
|[Full 2](full/2.log)|3771.5|4228.5|10.81%|−99.34%|
|[Full 3](full/3.log)|3860.5|4241|8.97%|−0.01%|
|[Compact 1](compact/1.log)|2642|2710.5|2.53%|−96.74%|
|[Compact 2](compact/2.log)|2613.5|2747|4.86%|0.74%|
|[Compact 3](compact/3.log)|2500.5|2654|5.78%|149.67%|

The [compact observer](compact.csv) recorded 200 fast calls and 200
fast replies. Six windows included another call. The [full observer](full.csv)
recorded zero fast returns. Restricting attribution to one call and one
reply leaves 194 compact and 190 full windows. The [replay test](../../../../xtask/src/qualification/trace_register.rs)
checks these paths and the six cost decisions. Neither lab profile
qualified for a 30-boot claim.

## Reproduction

Start each variant in a clean disposable 2ee5d3bd39 checkout with the
[register study](../trace-register/README.md) dependencies. Apply
notification.patch with git apply. For compact also apply
../trace-register/status.patch. Run the following three times per image
with separate log files. The full trial used CPUs 16–23 and compact
24–27 on the same host. The host-only series reader in the full tree
predates the register trial. Each directory records source and image
hashes. Logs start at QEMU launch.

```
timeout -k 20 500 taskset -c 24-27 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
```

For observer runs also apply the matching full.patch or compact.patch
from [probe](../trace-register/probe/), build its plugin as documented
in the register study, set AOS_SCHED_PROBE to its absolute path and
AOS_SCHED_OUT to a new CSV path, and repeat once. Keep observer timings
out of cost comparisons.

For historical input diagnostics use compact without the plugin.
Apply exactly one of first-rx.patch, second-rx.patch, third-rx.patch
or rx.patch. The first three failed the status check. The active
control repeats third-rx.patch without notification.patch. For third
and active set UART_EVENTS to the absolute third.events path, for rx
use events. Set UART_LOG to a fresh absolute output path. The saved
device excerpts select IRQ 33 and PL011 receive, push and read events.
Use the permanent target on current source instead of stacking these
historical patches onto the corrected driver.

## Regression record

QEMU 10.2.1, SDK v0.8.0 release. The final input image digest is
[recorded here](final.image). The [source manifest](final.inputs)
covers the test target, flags, client, launcher, driver and reader.
Run from the repo root with the [lab setup](../../runbook.md).

```
make test-host
cargo test --locked --offline -p xtask
make test-serial-rx QEMU_TEST_TIMEOUT=300
make gate QEMU_TEST_SSH_PORT=12941 QEMU_TEST_TIMEOUT=300
```

Host checks passed, including 421 Rust library tests with two ignored.
Two gate starts in a secondary build copy stopped on missing replay
inputs, first trace_register.rs and then trace-adjacent captures.
Restoring both from the repository let the same host checks pass.
The broad gate and ordinary cost campaign have separate verdicts.

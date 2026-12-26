# Direct clock migration and evidence integrity, 21 December

[Commands and profiles](../../receiver.md#direct-clock-replay-with-and-without-shell-sampling)
and [acceptance](../../acceptance.md#direct-clock-migration-without-shell-counter-collection).
The first two lines in versions.txt identify the parent checkout and
the base of the private local build trees. All tests used Linux x86-64
with TMPDIR=/var/tmp. The base trial used the previous
[overlay](../arm-turnover/writer.sha256). The plain and traced directories
used inputs.sha256. The final checker overlays checker.sha256 and log.sha256
on those files. The extra final trial used the latter set, including the
single-append event writer. The original paired comparisons kept their
event writer identical. Check the latest hashes from the repository root.

Each trial runs separate AArch64 virt-10.2 QEMU processes on one host,
a 512 MiB Buildroot guest, seL4 v7 export and independent restore, three
local voters and transferred disk state. The sampled and unsampled
series ran concurrently in separate trees. A separate soak was active.
Host contention and different retry counts confound timing. The traces
measure the original application deadline, which includes rejected
suspensions. Do not infer a CPU scheduling guarantee.

The reduced receipts preserve relevant transfer events and transaction
times. Omitted fields include local command lines and raw packet traces.
Keep the receiver_image record for ownership verification. The commitment
binds component digests. Raw component bytes cannot be reconstructed
from these summaries. Historical clock-job receipts without the image
retain their original deadline failures and report incomplete ownership
evidence.

For the [negative checks](rejections.jsonl), use disposable copies of
the first plain trial. Change only the receiver CPU digest, both device
digests, the timer offset, declared nice or a denial PID in separate runs.
Also remove the receiver image, remove or repeat dispatch intent, move it
after dispatch, change its PID, inject guest counters or remove the
arming label. Replay each as the first trial. Mixing both job modes at
nice +10 must fail. A paced retry profile must be refused before launch.
Before the ownership change the altered CPU receipt reached a subsequent
duplicate workload check. The new checker rejects it on the first trial.

[Host checks](host.txt) include the original parse failure and five
runs of the three event tests after the fix. The eight producers each
write eight escaped messages. A two-byte sink models a short write.
Linux /dev/full supplies an actual storage error. No power interruption
or cross-machine log append is exercised.

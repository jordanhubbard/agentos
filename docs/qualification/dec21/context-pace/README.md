# FP-context waiting experiment

Run the [two policies](../../receiver.md#paced-fp-context-export-retries)
with the [acceptance rules](../../acceptance.md#bounded-middle-fp-context-waits).
Use a Linux host and the existing private scratch setup with TMPDIR=/var/tmp
and a 530 second timeout with 15 seconds to terminate. Each transfer
has a fresh source and paused destination, separate QEMU virt-10.2
AArch64 seL4 instances, 512 MiB Buildroot guest state, direct pre-copy,
disk transfer and local quorum. The clock workload continues across
the cut. This setup trusts the shared host and its relay.

The first two [version entries](versions.txt) identify the repository
parent and local cache base. The [overlay](inputs.sha256) records
the code used for three concurrent trials per policy. Extra
trials used the same transfer code with the [initial checker](initial-checker.sha256)
also updated. The first two extra paced runs were started before observing any
cut to increase the chance of a fourth refusal. Two further batches paired
one original run with two paced runs after a cancellation and
insufficient retry coverage. Use the [final checker](checker.sha256)
for both cohorts. Host loads varied and the separate soak continued
during these trials. This is a coverage experiment with no controlled
CPU allocation or guarantee of comparable cuts.

Receipt directories retain the ordered policy, refusal, resume,
fencing and dispatch events and guest digests. Console output and
raw relay samples stay on the lab host. The checker replays trusted
local records and does not authenticate them. A missed deadline is
a timing failure even if the guest integrity checks pass.

The two replay commands cover completed moves. Count all attempted
moves using runs.tsv, which also lists cancellations. The checker
refused the cancelled trace for lacking an exported RAM digest. It
rejected mixed retries with mixed workload series and the first five
paced receipts with no paced context wait exercised. The first five
receipts are identified by trial name. Recheck the complete manifest
of the execution overlay before reproducing with a cached build tree.

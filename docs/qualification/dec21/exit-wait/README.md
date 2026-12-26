# Quorum transaction exit collection

Use the [clock and replay commands](../../receiver.md#quorum-transaction-exit-waits)
and [acceptance criteria](../../acceptance.md#quorum-transaction-exit-waits).
Private Linux host, two independent QEMU virt-10.2 AArch64 seL4 boots
per move, one 512 MiB Buildroot guest, local three-member etcd cluster,
separate disk replicas, original context waits and seven-service
receiver with native IPC pressure. Use TMPDIR=/var/tmp and wrap each
move with timeout -k 15 530. Four launches per group overlapped each
other and the soak. CPU allocation and cut attempts varied.

[Versions](versions.txt) starts with the repository parent and the
local build cache base. The [polling overlay](poll.sha256) uses the
parent with transaction timing only. To reconstruct it from the new
controller, remove the txn_wait module declaration and replace the
call to txn_wait::finish with child.finish(9)? and a fixed wait label
of poll. The [pidfd overlay](pidfd.sha256) adds the exit wait. Both
used the parent replay code during execution. The [final checker](checker.sha256)
was applied for replays, host tests, the cluster scenario and the
storage mismatch. Checksums cover the overlay on the cache base.

Polling used 331–339 ms and pidfd used 319–392 ms for the sum of
12 transactions per completed move. Both replay groups failed the
callback deadline. Mixed groups failed the wait-method check.
The legacy context cohort remained readable. The cancelled polling
move exhausted its attempts. Its trace belongs outside the completed
series. All evidence here consists of reduced controller receipts
and events. Raw logs and packet samples remain on the test host.

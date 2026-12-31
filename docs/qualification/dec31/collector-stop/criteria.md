# Paused management collector · #468

In a disposable Linux manager under KVM, stop only the child holding
/run/target. Verify the stopped state from procfs. With pinned SSH still
available, inject known console bytes. Require both snapshot and resume
to fail with an explicit collector error and zero stdout within the SSH
timeout. Resume and recover the exact bytes. Keep offset publication
failure, reenrollment, revocation, four-role QEMU management, boot restart
and host regressions. No physical operations or continuous uptime claim.

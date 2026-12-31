# Concurrent installed targets · #468

Write fresh private PC99 and Arm virt disks through the respective EFI
writers. Hold each original file open and check identity and full digest
after install and runtime. Remove both writers before runtime. Use separate
root SSH managers. Verify both targets started, distinct management boots,
mutual wrong-key and wrong-host denial. Stop only PC99 QEMU after Arm
admission. Require the PC manager to remain responsive while Arm completes
worker admission, eviction, fault and restart. Confirm stopped state and
unchanged PC console before continuing PC99. Require both runtime restart
audits, revocation, replay refusal and scratch cleanup. Replay the independent
management scenarios. This does not test Pi firmware or distributed placement.

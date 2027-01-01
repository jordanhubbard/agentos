# First placed Arm progress job · #468

Select the compatible runtime through a host CLI against both installed
targets. Authenticate pinned SSH, check expected management boot and
runtime role, reject PC-only and stale membership without consuming a sequence on
the target. One admission per manager boot. Hold the helper lock until
STOP and final status. Require increasing first worker progress, at
least 4096 events, retirement and stable counters. Refuse a duplicate
without consuming sequence 7. Preserve second worker isolation checks,
reboot and independent raw protocol scenarios. No changes to media
hashes or target seL4 code. Physical acceptance stays deferred.

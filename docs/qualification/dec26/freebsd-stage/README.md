# FreeBSD acquisition and block isolation

[Job 160709903623](https://github.com/jordanhubbard/agentos/actions/runs/51978342679/job/160709903623)
reported 99.4% transfer of the 15.0 Arm DVD at its 30-minute isolation
timeout. No FreeBSD result can be inferred from that attempt.

The guest block job now stages the same pinned ISO with a 60-minute
acquisition limit. A staging failure stops the job. The isolation step
retains 30 minutes, all eight faults and a 120-second QEMU timeout per
probe. Staged images still undergo the guest recipe's SHA-256 check.

Local checks on 096360c2 with the workflow change, in a disposable
checkout with no previously staged FreeBSD media, used a private scratch
directory W and the verified ISO in the ordinary user cache.

    printf 'invalid DVD\n' >"$W/bad.iso"
    AGENTOS_FREEBSD_IMAGE="$W/bad.iso" make fetch-guest GUEST_OS=freebsd
    make fetch-guest GUEST_OS=freebsd
    taskset -c 0-7 make test-block-isolation QEMU_TEST_TIMEOUT=120

The [first command with the invalid override](bad.log.gz) returned Make
status 2 on SHA-256 mismatch. [Staging](good.log.gz) succeeded with the
cached DVD. [All eight QEMU probes](blk.log.gz) observed the expected
VMM data fault. These local results do not measure a fresh hosted transfer.
The separate [host suite](host.log.gz) passed with `make test-host`.

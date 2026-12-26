# Restoring a job without restoring revoked authority

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Operator procedure](../../../../tools/cm5-pool/README.md#keeping-revocation-history-across-snapshot-restores) ·
[Tests](../../../../tools/cm5-pool/test_revocation.h)

A coordinator, six local TLS workers and a temporary test CA ran on
Linux x86-64 with Mesa software Vulkan. All jobs used private scratch
directories and fresh keys. The previous coordinator at 1021f893 stored
the highest authenticated CRL revision beside the tiles. After copying a
complete job, advancing policy and revoking the coordinator on the
original directory, the copy [opened a listener](before-listener.log)
under an older valid list. The [negative test failed](before.log.gz).
No workers were sent to that listener. This establishes a startup
failure, without demonstrating work after revocation.

## External state

With CM5_CRL_STATE the coordinator locks a second directory and keeps
the job-bound revision there. It writes and syncs that revision before
publishing an external-mode roster. A distinct roster checksum domain
and filename prevent implicit fallback to the local mode. The state
directory must remain trusted, independent of the snapshot and available
for every restart. A failed policy write stops the job. A failed
startup does not guarantee the denial was persisted.

The [final suite](strict.log.gz) passed 65 job and revocation cases,
including the following sequence.

1. [Enroll](crl-state-seed-root.log) at CRL 0x11. Copy all 163 files
   including the roster, 18 short tiles and 144 long tiles into new
   inodes. Leave the trusted revision outside the copy.
2. Reject [missing configuration](crl-state-omitted-root.log),
   [same-number conflict](crl-state-conflict-root.log), [foreign job
   record](crl-state-foreign-root.log), [busy lock](crl-state-busy-root.log)
   and [interrupted update](crl-state-interrupted-root.log) before listen.
3. [Restore the copy](crl-state-resume-root.log) with list 0x12 and
   verify all nine maps with no pending tiles. The original directory
   then [rejects 0x11](crl-state-pre-withdrawal-root.log).
4. Offer a signed coordinator [withdrawal](crl-state-deny-root.log)
   at 0x16 on the original. The copy now [rejects 0x12](crl-state-rollback-root.log)
   specifically on the revision comparison, before opening a listener.

No claim covers simultaneous rollback of both directories, hostile
local writers, physical GPUs, cross-host fencing or arbitrary side effects.

## Reproduce

Use Linux, OpenSSL, OpenMP, SPIR-V Tools and Mesa lavapipe. Set the ICD
path to the installed software driver. The two-core [CI rehearsal](ci.log.gz)
also passed all 65 cases. The workflow retains coordinator and worker logs.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 8-15 make test-cm5-jobs test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 8-15 make test-cm5-members test-cm5-buffers qualification-cm5-network GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 0-7 make test-host

[Host tests](host-final.log.gz) and [mixed Arm/x86 QEMU normal and
worker-loss runs](mixed-final.log.gz) passed. The latter use the
[mixed CPU setup](../cm5-mixed/#reproduction) and check compatibility.
Only the TLS tests above exercise external policy state.
All [48 network, membership and buffer regressions](net-final.log.gz) passed.

The [initial hosted trial](https://github.com/jordanhubbard/agentos/actions/runs/51980169350/job/160714565700)
failed waiting for the first shift24 worker. Only the coordinator's port
was captured. Subsequent runs include the software driver inventory and
worker logs for diagnosis.

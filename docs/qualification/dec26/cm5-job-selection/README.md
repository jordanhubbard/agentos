# Selecting one CM5 job on restart

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)

Two independent six-worker TLS jobs used the same credentials and
application. The test passed the first ID with the second directory.
The v0.9.0 coordinator ignored the new selector and [opened a port](before.log).
The negative test expected rejection before listen and the outer
22-second test deadline [terminated the run](original.log.gz). This
establishes premature admission, not execution of the second job.

The [updated coordinator](../../../../tools/cm5-pool/checkpoint.c)
[refused that directory](roster-other-job-root.log) before listening.
It also rejected a [startup withdrawal](crl-local-wrong-job-root.log)
for a directory requested as new. A subsequent restart under the original
list tests that the denied attempt did not advance the saved revision.
The [seed](job-seed-root.log) and [pinned restart](job-resume-root.log)
have the same job ID. All six tiles were restored without dispatch.
The [47 scenarios](pinned.log.gz) include a missing path, empty directory,
empty selector, truncated selector, trailing data, reuse and revocations.

Reproduce on Linux with OpenSSL, OpenMP, SPIR-V Tools and software Vulkan.
Use separate temporary workspaces for the following commands.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 8-15 make test-cm5-jobs test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 8-15 make test-cm5-members test-cm5-buffers qualification-cm5-network GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 0-7 make test-host
    CM5_CHECKPOINT_JOB=new taskset -c 16-29 make qualification-cm5-native-auth GUEST_OS=none CM5_LAB="$(mktemp -d)"

The trusted submission record must supply the selector. Unset retains
directory-only behavior. Copies of the same job have identical IDs.
This check gives no exclusive ownership across machines, protection
against a malicious local writer, or physical device isolation.

[Host tests](host.log.gz) and [48 network, membership and buffer cases](net.log.gz)
passed. The [authenticated gateway regression](native.log.gz) passed
normal, loss, unacknowledged result, request and padding scenarios on
six QEMU Arm boards each, including capture verification. The harness
clears the inherited selector before running these non-checkpoint jobs.
The unacknowledged case took 145 native executions for 144 tiles. Only
the local TLS trials above exercise pinned recovery.

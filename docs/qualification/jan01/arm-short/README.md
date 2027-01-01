# Recovering the reason for a refused Arm job

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Runtime helper](../../../../tools/management/node.c) · [TCB](../../../TCB.md)

A short job still fails. If the initial message is lost, use
`make GUEST_OS=none management-reconcile-arm` with the original
MGMT_POOL, MGMT_MANAGER boot ID and MGMT_REQUEST. Use the same
MGMT_JOURNAL if one was enabled. With a matching diagnostic expect
a **nonzero exit**, no receipt on stdout and a fencing warning on
stderr with the two counts and measured interval. For example, the
[discarded-output test](drop/recovery) recovered 71 and 753 in
500192295 ns. The [journal](drop/inventory.json) remains unconfirmed.

Keep the target fenced. Preserve the journal and independent records,
then terminate the disposable VMs. Use fresh enrollment and a new boot
for further jobs. Do not clear or reuse guard or claim files. A
diagnostic does not authorize retry. Changing the Linux manager image
requires rebuilding it. The seL4 payload and success format are unchanged.

## Storage and trust

Under the existing exclusive lock a short job may create one private
274-byte /run/progress.short with O_EXCL and mode 0600. It holds the
32-byte request ID, six 39-byte replies and eight native-endian bytes
of Linux monotonic wait duration. The manager emits this only after
checking the STOP and final STATUS responses. No record is needed
for rejection. A storage error leaves the refusal in force. The claim
slot stays empty. No new control message, port opening or target
access is required to inspect it.

Only an inspection under the shared lock and one-byte armed guard
checks the file. It validates file shape, request ID, six frames,
progress classification and interval bounds before reporting a reason.
Absence or validation failure yields the generic fencing warning.
All data is local to the trusted manager boot. Root can forge it.
XOR checks detect some framing errors and provide no authentication.

## Live tests

The new harness boots a Linux manager and a pinned seL4 Arm virt
payload. It observes the third complete reply, pauses only the target
via private QMP and resumes it while the manager runs. The test
requires a genuine increase below the 4096-event minimum. It checks
all six wire replies, stable retirement, the guard and empty claim
before and after inspections, refusal of a second job and no extra TX.
No general-purpose management service was added.

|Run|Observation|
|---|---|
|[Original](before/result.json)|119 → 1648. Inspection lost the detailed reason. Expected regression failure.|
|[Initial fix](live/result.json)|37 → 292. Repeated inspection recovered the reason.|
|[Early discard](discard/result.json)|188 → 2219. The operator discarded stdout and stderr.|
|[Injection miss](normal/result.json)|The 440 ms pause allowed 4317 events. The job correctly succeeded and the refusal test failed.|
|[Final normal](final/result.json)|411 → 1343. The pause was 480205 µs.|
|[Final discard](drop/result.json)|71 → 753. The pause was 481133 µs.|

The last two use a requested pause of 480 ms. This is test injection
only. The worker can still do too much or too little on other hosts.
The fixed minimum, 500 ms manager wait, six exchanges and job alarm
stay unchanged. A failed attempt to produce the requested short case
is a test failure. The archived test independently decodes both final
wire logs, checks negative and repeated responses and rejects modified
sequences even with repaired checksums.

[First installed pair](paired/result.json) missed the minimum without
the short injection. It measured 423 → 3644 in 500337710 ns. Preserve
this failure. The test harness now saves the full submission bracket
and on a short error attempts one read-only inspection. The
[fresh pair](repeat/result.json) passed in 58.66 s, with
[2222 → 11550](repeat/placement.json), so only the success path of
that extra harness logging ran on the repeat. The [vCPU observations](repeat/arm-submission.json)
include SSH and setup work. They cannot establish the cause of the miss.
The paired test demonstrated coordinated suspension separately. This
change preserves evidence. It does not guarantee placement throughput.

## Reproduce

Use the [pinned Arm lab](../arm-uart-flags/) with a private writable
scratch directory, KVM and QEMU. Export the compact manager inputs
MGMT_DEPS and MGMT_ARM. Leave AOS_DROP_SHORT unset except where set
by the Make target. Use a lab with the CPUs shown or adjust affinity.

    umask 077
    export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    make GUEST_OS=none test-management-node
    make GUEST_OS=none 'CC=clang -fsanitize=address,undefined -fno-omit-frame-pointer' test-management-node
    MGMT_RESULT="$work/full" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-short
    MGMT_RESULT="$work/drop" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-short-discard
    make GUEST_OS=none test-management-place test-usb-placement-replay
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For the installed pair use the [coordinated setup](../arm-clock/)
on CPUs 0,2,4,6. C tests including ASan/UBSan passed. They exercised
wrong IDs, every altered sequence, duration bounds, no overwrite, a
successful record in the wrong slot, truncation, excess length, FIFO
and symlink rejection. The first archive test build failed to compile
due to a borrowed ID (management.gz). After retaining an owned ID the
[management run](checks.gz) passed 25 with 29 ignored. Test-host
passed with 718 xtask library tests and 195 ignored. Command logs have
separate exit codes. No physical hardware or seL4 changes were tested.

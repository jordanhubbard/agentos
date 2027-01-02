# Open a shell only on the reviewed runtime boot

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Criteria](criteria.txt) · [Base](base)

Use the [source kit](../source-keyboard/) and [saved pair environment](../pair-runtime/).
In one terminal, start the pair after a successful preflight. Leave
setup images offline. To reproduce this run on the same host use

    taskset -c 0-15 make GUEST_OS=none serve-qemu-pair PAIR_SECONDS=90

In a second terminal using the same private PAIR_STATE, choose
pc-runtime or arm-runtime and inspect the returned role and boot ID.

    export PAIR_ROLE=pc-runtime
    make -s GUEST_OS=none pair-status
    export PAIR_BOOT='paste-the-reviewed-boot-id'
    make -s GUEST_OS=none pair-shell-reviewed

Exit the shell before stopping the pair. Run the live tests during
a quiet console interval. The first test opens a root PTY on each
manager and checks UID, stage, both terminal descriptors and boot ID.

    make GUEST_OS=none test-pair-reviewed-shell test-pair-console-resume
    make -s GUEST_OS=none pair-stop

Wait for the supervisor to exit successfully, then run
make GUEST_OS=none check-qemu-pair. Check the next generation and
both revocation and teardown receipts. Do not resume an incomplete run.

## Observed

The existing pair-shell always selects the current session, ignoring
PAIR_BOOT. On [boot 2](boot-2/operator.json) we supplied the previous
[Arm](boot-2/previous-arm-runtime) and [PC](boot-2/previous-pc-runtime)
IDs. The results of id -u and reading /etc/stage and
/proc/sys/kernel/random/boot_id showed [Arm](arm-runtime.out) and
[PC](pc-runtime.out) root shells on the new session. This remains
supported for operators who explicitly want the current boot.

On [boot 3](boot-3/operator.json) the reviewed command refused the
boot 2 IDs for [Arm](arm-runtime.stale) and [PC](pc-runtime.stale)
with no stdout, before opening SSH. The current reviewed IDs returned
[Arm](arm-runtime.review) and [PC](pc-runtime.review) identity checks.
The [live tests](live.gz) also refused absent, cross-role and zero IDs,
and verified exact console suffixes and loss counts. The client matches
the supplied ID to the private manifest, then checks role, UID and
boot on the SSH connection that starts the shell. Trust the host
account, manifest publisher and enrollment paths. A boot ID is a
freshness check. Access still requires the manager's SSH credential.

The [first window](boot-2/runtime.json) included a periodic check.
The [second](boot-3/runtime.json) ended on request before that check.
Both supervisors [finished](before.gz) [successfully](after.gz) and
verified denial of fresh logins. Existing shells can remain open
until teardown. Both roles refused entry after session removal.
[Final preflight](final.gz) admitted boot 4. [Host tests](host.gz)
passed 773 focused tests with 222 ignored. The [ordinary binary run](compile.gz)
passed five tests and skipped the two separately executed live tests.

These are ephemeral Linux management VMs for installed PC99 and Arm virt
QEMU workloads on one host. The manager credentials rotate. This is
neither a resident SSH service on the physical targets nor evidence of
DMA containment, Pi execution or cross-host recovery.

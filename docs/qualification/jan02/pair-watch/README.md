# Archive and resume a reviewed runtime console

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Base](base) · [Criteria](criteria.txt) · [Operator instructions](../../../../tools/management/OPERATOR.md#retain-console-output-across-disconnects)

The [previous client](before.gz) could resume escaped output with
a manually supplied byte offset. The generic management watcher needed
separate endpoint and credential arguments. The pair watcher now
collects private, numbered frames through the current session manifest
and the sibling agentos-ssh. Each sample checks role, root UID and
reviewed boot over pinned SSH. The initial request uses schema 1.
Later requests use the prior frame's boot and end for schema 2.
The operator must pin a predecessor from a previous watch. Validation,
loss accounting, publication, digest and offline audit reuse the
existing management archive format. No guest or manager image changed.

## Installed pair

On one Linux host we ran the [saved pair](../pair-runtime/) with
separate KVM management VMs and PC99 and Arm virt QEMU targets.
Preflight advanced from [5](pre.gz) to [6](post.gz). During [boot 5](serve.gz)
the [packaged watcher](watch.gz) ran with a cleared environment and a
minimal PATH. Its first capture returned 3,077 bytes on Arm and
10,973 on PC. The test killed the watcher during its 60 second pause
after frame 000. It audited that completed prefix and started a fresh
two-sample archive from the verified prior frame. Both consoles stayed
quiet during those samples. Both continued at the same byte position
with no reported loss. No claim of new payload during that gap follows.

For each role the test rejected a different prior boot, missing or
wrong predecessor digest, explicit byte offset, other manager's boot,
reuse of a destination and wrong audit digest. The [escaped reader](resume.gz)
also checked nonempty suffixes. Both [reviewed root PTYs](reviewed.gz)
passed. The tests use full administrative credentials.

Separately we started pair-console-watch for pc-runtime with two
samples ten seconds apart. After the first receipt we requested stop
through the packaged SSH client using the reviewed PC boot. The
[second request failed](close.gz) after the session was withdrawn.
Make returned 2. Only frame 000 and one receipt remained. The
[offline audit](closed.json) matched its saved digest. This exercises
loss of the managed session between samples. It does not demonstrate
survival of an in-flight transport failure, power loss or a manager
reboot. The [supervisor](runtime.json) ended on operator request and
[revocation checks](operator.json) denied fresh logins. Key removal
does not terminate existing shells.

These results cover the isolated lab. The physical console, identity
of the connected board and DMA protection remain unqualified. Keep raw
archives, credentials, manifests and complete operator receipts private.
The operator summary omits individual endpoint details.

## Repeat

Use a fresh output path and the same private PAIR_STATE environment as
the saved pair procedure. Before serving, extract the authenticated
[operator kit](kit.sha256) under a private parent, check SHA256SUMS
against the [recorded files](client-pins) for this build, and export
PAIR_CLIENTS as the absolute extracted directory in the test terminal.
The test uses the repository client for status and the extracted console
and SSH binaries for watching. Without PAIR_CLIENTS it uses Cargo outputs.

    make GUEST_OS=none test-management-ssh management-client
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none PRIVATE_OUT="$(mktemp -d)/kit" export-management-operator
    make GUEST_OS=none check-qemu-pair
    taskset -c 0-15 make GUEST_OS=none serve-qemu-pair PAIR_SECONDS=240

While session.json is published run the following in the second terminal.

    make GUEST_OS=none test-pair-console-watch test-pair-console-resume test-pair-reviewed-shell

Use the operator instructions for the stop case. Wait for the supervisor
to exit successfully and verify the session file is absent before rerunning
check-qemu-pair. The private saved disks and build inputs are required.

    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The [focused suite](test-management-ssh.gz) includes the console and
SSH unit tests plus pre-connection refusals. The [management suite](management.gz)
passed 98 and ignored 132 opt-in tests.
The [host run](host.gz) passed with 774 passed and 223 ignored in the focused Rust suite.

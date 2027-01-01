# Detect a paused console collector over SSH

[Physical acceptance #468](https://github.com/jordanhubbard/agentos/issues/468)
remains deferred. [Criteria](criteria.md) · [Base](base) ·
[Manager](../../../../tools/management/init.c) ·
[Snapshot helper](../../../../tools/management/capture.c) ·
[Fault test](../../../../xtask/tests/management.rs) ·
[Recovery](../../runbook.md#ssh-during-installation-and-after-boot)

The Linux management VM powers down when its diagnostic collector exits.
A stopped collector can leave a valid offset file while SSH still works.
The test identifies the child holding the console segment, verifies
SIGSTOP via procfs, injects 18 bytes including NUL and 0xff through the
private channel and issues two pinned SSH commands. On the original
image both returned success. The new image rejects both requests before
writing a header. The test verifies the child remains stopped, resumes
it and reads back the exact payload on the same management boot.

| Command | [Before](before.gz) exit / stdout bytes / ms | [After](management.gz) exit / stdout bytes / ms |
|---|---|---|
| Full snapshot | 0 / 136 / 141 | 1 / 0 / 1647 |
| Resume at offset 0 | 0 / 159 / 148 | 1 / 0 / 1644 |

These are single host elapsed observations including SSH. The prior test
exits 101 because neither request refused. Both updated refusals require
the collector-specific error. The separate forced offset publication
failure still powers down the manager after key revocation.

## Scope

After validating the segment snapshot, aos-capture opens a fresh local
Unix sequenced-packet socket and waits up to 1500 ms in poll for the
collector itself to send a single byte. A backlog connection cannot
satisfy this check by itself. The collector services at most one peer
per poll turn before handling ready input. It never waits on a reader
to consume the reply. Neither the snapshot format nor the private UART
protocol changes. The fence lab has no snapshot reader and retains its
previous collector loop.

A successful probe witnesses the collector running during that request.
Queued bytes may still be unread. The collector could stop immediately
after responding. A silent or disconnected target can still yield a
valid empty increment. CPU pressure or a full listener queue may cause
a conservative refusal. Root controls this local endpoint and the data.
There is no guarantee of lossless serial capture or an end-to-end time
bound. The test uses disposable VMs and opaque injected bytes.

## Reproduce

Use the [compact media setup](../compact-media/), [Arm EFI inputs](../arm-installed/)
and [management dependencies](../../dec21/management/). The isolated
reenrollment test needs only the management inputs, KVM and loopback SSH.
For the original failure use the base tree with only the new management
test file copied in. Use fresh private output paths.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
out=$(mktemp -d)
timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact management_reenrollment --nocapture
MGMT_RESULT="$out/management" make GUEST_OS=none qualification-management
MGMT_RESULT="$out/installed" make GUEST_OS=none qualification-arm-installed
make GUEST_OS=none qualification-management-reboot-replay
cargo test --locked --offline -p xtask --test management --bin agentos-console
cc -static -Os -Wall -Wextra -Werror -DAOS_FENCE_LAB tools/management/init.c -o "$out/fence-init"
taskset -c 16-19 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Regression evidence

[Host](host.gz) passed, including 682 focused tests with 171 ignored.
[Checks](checks.gz) include the reboot replay, six console tests and
eight non-ignored management tests. The fence build was compiled only.
The [Arm same-disk test](installed.gz) passed in 71.97 seconds, including
an unchanged foreign disk, verified install and a runtime restart with
3,135 bytes on each side of the restart. [Result](installed.json)
records the same file identity, digest and scratch cleanup. This is Arm
virt with external U-Boot. The Pi 5 firmware and HP console remain untested.
See [versions](versions) for compiler, emulator and source identities.

The [compact run](management.json) passed both tests in 156.56 seconds.
[Four roles](roles.json) confirmed administrative SSH, denied wrong keys,
wrong host, reverse forwarding and enrollment replay, and tested revocation.
The summaries omit local ports and reduce shell identity to a root check.
Both Arm virt and PC99 retained SSH across target restart and delivered
the second console prefix. The installer role checked Pi image readback.
All disk and writer hashes match the compact preflight. No physical write,
new seL4 gate, release or physical console claim follows.

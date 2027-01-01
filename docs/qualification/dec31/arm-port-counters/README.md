# Where the late Arm reply disappears

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Earlier restart failure](../usb-restart/first/) ·
[Reader](../../../../xtask/tests/management/reboot/counters.rs)

The new [post2 failure](post2/result.json) shows an eight-byte increase
in the Linux manager's sent counter and **no increase in received or
discarded bytes** by the final observation. The remote reader timed out
with [zero bytes](post2/late-read.json). The [retry](post2/control-loss.json)
was refused. The same guard inode changed size from zero to one byte and
remained armed. There was no second eight-byte increment. This narrows
that failure to a missing receive observation at the manager. It cannot
identify whether the target read, processed or answered the request.
There was no target transmit log on that run.

| Snapshot | Sent | Received | Discarded | Guard bytes |
|---|---:|---:|---:|---:|
| [Target stopped](post2/port-before.stats) | 232 | 1131 | 0 | 0 |
| [Helper alarm](post2/port-alarm.stats) | 240 | 1131 | 0 | 1 |
| [After failed read](post2/port-after.stats) | 240 | 1131 | 0 | 1 |
| [Separate successful read](post1/port-after.stats) | 240 | 1170 | 0 | 1 |

These are cumulative virtio console driver statistics on a private
KVM manager. The [upstream Linux 7.0 implementation](https://github.com/torvalds/linux/blob/v7.0/drivers/char/virtio_console.c#L434-L486)
counts received buffer lengths and discarded remainders. Its
[send accounting](https://github.com/torvalds/linux/blob/v7.0/drivers/char/virtio_console.c#L579-L609)
does not acknowledge remote execution. The lab uses the pinned Ubuntu
build. The samples are separate observations, with neither a continuous
capture nor an atomic snapshot. They do not authenticate payloads.
The first launch accounts for 14 exchanges. Restart adds a stale probe
and 14 more exchanges through STATUS 13. The final STATUS 14 adds one
8-byte request and, on success, one 39-byte reply. The existing protocol
and byte-exact late-reply checks remain required.

## Live and replay evidence

The pilot and pre1 through pre4 sampled only after the read. All five
passed. The three-snapshot pilot (bracket) passed. Of four concurrent
standalone runs post1 through post4, three passed and post2 failed.
Four further runs tx1 through tx4 passed with [transmit logging](../late-tx/)
and 624 matching logged bytes per run. Under [USB cold restart](../usb-restart/)
both the [first manager](usb/) and [replacement](usb-restart/) passed
in one 107.93 s integration test. A [final standalone](final/) run also passed. Additional SSH commands and logging
can change scheduling. No timing threshold was changed. This is a
diagnostic and does not establish a reliability fix.

Replay checks eleven manager identities, including the precise nonpassing
outcome in post2. It challenges the port name, an early receive increment,
an extra send and discarded bytes. The archive includes binary replies
and control records. The first replay build failed on missing error
propagation for a file check. [Corrected replay](replay2.gz) passed
four tests. [Management](unit.gz) passed 20 with 26 ignored by default
and [host](host.gz) passed 718 library tests with 195 ignored.

## Reproduce

Use the [USB pair prerequisites](../usb-pair/#repeat) and [versions](versions).
The standalone test needs MGMT_ARM and MGMT_DEPS. The USB run also
needs PC99_ADMIT_DISK and USB_MODULE. AOS_PORT_AUDIT enables three
additional pinned SSH sessions. Each checks the named control device,
reads guard metadata and temporarily mounts debugfs read-only inside
the disposable Linux manager, with noexec,nodev,nosuid. No host debugfs
mount or physical operation is involved. This requires a trusted root
manager and this driver format. Keep output private.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset AOS_LATE_UART AOS_LATE_TX AOS_PORT_AUDIT INSTALLER_PRIVATE_EXPORT
    work=$(mktemp -d)
    MGMT_RESULT="$work/check" make GUEST_OS=none test-arm-port-audit
    AOS_LATE_TX=1 MGMT_RESULT="$work/tx" make GUEST_OS=none test-arm-port-audit
    AOS_PORT_AUDIT=1 MGMT_RESULT="$work/usb" taskset -c 8,10,12,14 make GUEST_OS=none test-usb-placement-restart
    make GUEST_OS=none test-management-reboot
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

For a concurrent group launch four standalone commands with different
fresh MGMT_RESULT directories. Check each Make exit and result.json
individually. A passing replay preserves known failures.

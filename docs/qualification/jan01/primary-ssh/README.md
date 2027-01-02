# SSH management over the primary Arm UART

[Criteria](criteria.txt) · [Bridge](../../../../xtask/src/bin/agentos-primary.rs) · [Exercise](../../../../xtask/tests/management/primary.rs) · [TCB](../../../TCB.md) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

A dedicated arm-runtime management VM holds the SSH keys. Its root
shell uses aos-node over virtio serial. The host bridge verifies both
local socket peers and translates between those two ports and one raw
Linux tty. It sends boot bytes to the diagnostic collector, then carries
requests and replies only on the control port. The Arm guest is a
Microkit release image with no SSH daemon and no debug log after handoff.

    pinned SSH -> KVM Linux manager -> control -> agentos-primary
                                                   | 8 / 39 bytes
    SSH boot log <- /run/target <- channel <-------+ single PTY
                                                   | QEMU Arm virt
                                             PL011 -> sDDF -> controller -> manager PPC

## Reproduce

Use the [primary images](../primary-uart/#reproduce) and keep PRIMARY_OUT.
Use the [manager environment](../arm-control-rebuild/#reproduce) with
MGMT_DEPS, KVM, ephemeral loopback SSH, pidfds and the original MGMT_ARM
files for the two-port regression. Leave optional AOS overrides unset.
The recorded affinity can be changed to match available CPUs.

    umask 077
    export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp MGMT_PROFILE=compact
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/primary" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-primary-ssh
    MGMT_RESULT="$logs/prior" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-suspend
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Only the primary test needs the three [pinned inputs](primary.sha256)
qemu_virt_aarch64.raw, bad.raw and virtboot/u-boot.bin from PRIMARY_OUT.
The harness checks private staged copies, starts one paused target per
trial and configures only its new PTY slave. The test launches the
bridge executable directly. The optional management-primary Make entry
expects a supervisor to supply an inherited nonblocking read/write
terminal on fd 0, raw 115200 8N1 with no flow control, the absolute
private MGMT_OUT directory and MGMT_PID of that manager QEMU. It never
selects hardware. Do not substitute this for read-only management-uart.

## Results

The [final run](final.gz) passed. The [SSH log](final/good/node.jsonl.gz)
and [target TX](final/good/wire.tx.gz) agreed on all 14 replies including
every counter. The checker also rejected a changed counter with repaired
XOR. Four invalid spellings were refused locally. First-worker progress
rose from 4,584 to 21,196, then remained fixed at 26,723 after stop.
The duplicate sequence disclosed no counters. The successor retired
and the next status confirmed both retirement bits. Its precise fault
cause is unobserved in this nonprinting build. The [console](final/good/console.gz)
stayed at 426 boot bytes. Removing the key denied a new login. The
bridge stayed up until QMP shutdown and detected the PTY hangup.

The [wrong PID](final/damaged/wrong.log.gz) and [corrupt FAT image](final/damaged/bridge.log.gz)
failed before control handoff. The separate framing test uses disposable
PTYs and Unix sockets to inject early and repeated markers, unsolicited
text, a reserved field, a partial request and a mismatched reply sequence.
Those component tests alone establish no guest behavior.

[First attempt](first/result.json) retained an expired monitor session
through the SSH exercise. Opening a new two-second session for quit
fixed this [on rerun](second.gz). [Third run](third.gz) added wire
comparison and specific hangup detection. Initial [compile](compile.gz)
and [format check](policy.gz) failures were corrected using AsFd and
rustfmt. [Host](formatted.gz) passed including 744 focused tests with 211
ignored. [Management](tests.gz) passed 40 with 65 ignored. The ignored
[original two-port regression](prior.gz) also ran separately and passed.

## Limits

Boot framing requires the hash-match line before AOS-PORT-1 within
16 KiB and 30 seconds. A partial frame has a three-second budget after
its first request byte. Idle waiting is indefinite. Writes to the manager
have separate timeouts. Loss, hangup or malformed traffic terminates the
bridge without retry. A reset racing transmission can still deliver bytes
to firmware. There is no authenticated device identity, persistent replay
protection or safe automatic reconnect. Trust the operator, endpoints,
fresh boot, private host and exclusive link. Preserve logs, stop the
session and reconcile target state independently on error. Never replay
an uncertain command. Key removal does not terminate established shells.

No physical UART, Pi firmware, real clocks, host power loss, HP console,
deployment, production gate or post-install isolation was tested here.

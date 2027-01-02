# Run one Arm job from the SSH setup manager

[Criteria](criteria.txt) · [Manager](../../../../tools/management/node.c) · [Live test](../../../../xtask/tests/management/usb_progress.rs) · [Scope](https://github.com/jordanhubbard/agentos/issues/468)

The option 5 SSH installer can now use the manager's own Linux FTDI
driver for an Arm progress job. The earlier [primary lab](../primary-ssh/)
used a host bridge to connect a two-port manager. Here the pinned SSH
client starts a process inside the setup VM. That process holds ttyUSB0
while the Arm virt release image boots on its single PL011. QEMU joins
the emulated adapter and UART through a private Unix socket. No host
program translates commands. No target SSH daemon or extra seL4 device
grant is involved. The existing read-only collector keeps its own binary.

## Boundaries

Use only a fresh isolated QEMU session. Never point these tests at a host
device. The external USB peer can forge markers and replies. A real
bidirectional cable may also grant bootloader control or generate traffic
at reset. A serial string and 0403:6001 are inventory checks. The setup
operator has full root. Protect all credentials and avoid raw terminal
display of untrusted serial data. Hardware wiring and power operations
require separate review. Nothing here qualifies physical Pi execution.

The tests load usbserial and ftdi_sio on the dedicated Linux manager.
The job command is deliberately separate from agentos-debug and the
installer menu. Its invocation in the test is
`aos-usb-progress --start REQUEST SERIAL`. REQUEST is 32 lowercase hex
characters. After checking the adapter twice and setting raw 115200 8N1,
it prints WAITING FOR PRIMARY on stderr. Only then does the test start
the virtual target. The helper waits up to 30 seconds and 16384 bytes
for a single payload-match marker followed by the primary handoff.
The guarded six-request job has its own ten-second alarm. A successful
receipt must agree with `aos-usb-progress --inspect REQUEST` from the
same management boot. Inspection never opens the serial port.

Treat a missing receipt as uncertain. Preserve evidence and independently
fence the target. Do not retry, clear locks, or reboot the manager as a
substitute for fencing. The one-job claim and lock live in /run. They
are lost on reboot. A verified inspection establishes a recorded outcome,
not current board identity or durable distributed ownership.

## Repeat

Use the [control build](../control-menu/) and [private rehearsal](../ssh-cold/)
through the pin exports, retaining USB_MODULE, MGMT_ARM, MGMT_DEPS and
the compact profile. Set PRIMARY_OUT to the directory containing the
[pinned Arm virt image and virtboot reader](../primary-uart/). Use
available CPUs on Linux KVM. Each run boots a fresh setup VM.

    set -eu
    umask 077
    export PRIMARY_OUT SETUP_BYTES=201327104
    work=$(mktemp -d)
    MGMT_RESULT="$work/arm" taskset -c 8,10,12,14 make GUEST_OS=none test-control-usb-progress
    MGMT_RESULT="$work/fault" taskset -c 16,18,20,22 make GUEST_OS=none test-control-usb-uncertain
    make GUEST_OS=none test-control-usb-readback
    make GUEST_OS=none test-management-node
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observations

Both initial boots failed to find the USB device ([job](live.gz),
[injection](uncertain.gz)). The test had omitted module loading. The
shared debug setup now loads both modules and checks the device node.

The [live run](live2.gz) rejected a malformed ID, wrong adapter, missing,
refused and repeated boot markers, collector contention, concurrent job,
wrong inspection ID and repeat launch. The [SSH receipt](live/placement.json)
and [six replies](live/wire.tx) agreed. The worker counter rose from 597
to 15083 and stopped at 16032. The [separate injection](uncertain2.gz)
supplied boot markers and a malformed reply to the first STATUS.
[Inspection and retry](uncertain/result.json) both failed without further
commands. Only the positive run used Arm execution. The replay checks
archive consistency and rejects truncated and modified wire data.

The [option 5 build](build.gz) and [option 4 regression](ordinary.gz)
passed including monitored writes and SSH debug. The ordinary menu test
also required the helper to be absent. The [control](control.json) and
[ordinary](ordinary.json) summaries omit local paths. The [cold write,
readback and SSH check](cold.gz) passed on the new fitted control disk.
The private test disks and credentials are disposable. Do not use their
hashes as pins for a different enrollment.

The first [host suite](host.gz) failed module ordering. After rustfmt,
[host](host2.gz) passed including 753 xtask tests with 213 ignored.
[Management](management2.gz) passed 52 with 79 ignored. The [unchanged
management node tests](node.gz), [final USB test](final.gz) and
[repeated fault](injected.gz) passed. The final [job](final/placement.json)
advanced from 420 to 7392 and stopped at 8037. It used a new manager
boot with the same fitted digest. Counts are observations, not performance
guarantees. No kernel, seL4 payload, or physical acceptance change.

# Receive-only diagnostic input · #468

[Acceptance](criteria.txt) · [Base revision](base) · [Relay](../../../../xtask/src/bin/agentos-uart.rs) · [Tests](../../../../xtask/tests/management/uart.rs)

A Linux management host can forward a preconfigured terminal into the
existing service processor. The relay uses only the diagnostic channel.
It never opens a target device by name or forwards commands to it.
The operator still gets an administrative shell on a dedicated management
VM. There is no shell on the monitored target.

    read-only terminal stdin → agentos-uart → private channel socket
      → QEMU virtio serial port 1 → Linux collector → SSH archive reader

## Operator contract

Follow the [management setup](../../dec21/management/) with separate
installer and runtime credentials. Reserve one management instance for
one source. Do not attach both a QEMU target and a relay to that channel.
Use a trusted supervisor that holds the live QEMU process and a previously
authorized receive-only terminal descriptor. Keep stdout and stderr on
separate management logs. The following example assumes the supervisor
already opened descriptor 3. It performs no device discovery or setup.

    MGMT_OUT="$private_image" MGMT_PID="$qemu_pid" make -s GUEST_OS=none management-uart <&3

* Supply an absolute private image directory owned by the current account
  and the live management QEMU PID, excluding any cargo or Make parent.
  The relay checks Linux peer credentials before reading input. A PID is
  reusable. This assumes a trusted local account and lifetime tracking.
* Configure raw 8N1 input with echo, canonical mode, translations,
  signal handling and flow control disabled, VMIN 1 and VTIME 0.
  Baud rate and electrical compatibility are external. The relay only
  inspects settings. A read-only descriptor cannot prevent adapter
  control-line changes during open or close. Use a physically receive-only
  connection for a future approved trial.
* The ready line confirms socket connection and peer checks. Verify
  capture independently over pinned SSH before relying on it. Treat
  console data as sensitive and untrusted. Store it in the protected
  [archive](../../dec27/management-watch/), never as shell input.
* Channel loss, reverse traffic or terminal loss ends forwarding.
  There is no retry, duplicate suppression, acknowledgement or replay.
  A write timeout of five seconds applies to individual socket writes.
  Stalls and overruns can lose data before collector accounting. Mark a
  gap on any failure. Verify the manager, source and last retained
  frame before restarting. Rotate manager credentials on stage change.

## Reproduce without hardware

Use the [compact management dependencies](../compact-media/), isolated
loopback and KVM. The tests allocate PTYs and release them on exit.
They do not require USB devices. Use a fresh MGMT_RESULT for the full run.

    make GUEST_OS=none test-management-uart
    /usr/bin/timeout -k 10 650 cargo test --offline -p xtask --test management -- --ignored --exact management_reenrollment --nocapture
    MGMT_PROFILE=compact MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-management
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [initial guard run](guards.gz) failed because a local timeout
wrapper replaced terminal stdin with a pipe. The relay refused it.
The [Make check](makeguards.gz) uses the system timeout and exercises
non-raw and writable input, incorrect peer PID, reverse traffic and
socket closure. The PTY master saw no reverse bytes.

The [isolated run](first.log.gz) passed after rotation and reconnect.
The supervisor wrote 12 repetitions of all 256 byte values into the
PTY. The SSH reader resumed the same boot at offset 3,145,901 and
compared all 3,072 new bytes with zero skipped. Closing the master
terminated the relay. This tests a PTY and the actual Linux management
path. It leaves HP firmware output, adapter behavior, Pi debug wiring,
physical power cycles and gaps before port open unqualified.

[Full management regression](full.log.gz) repeated the serial transfer
and passed reenrollment plus all four [SSH roles](roles.json) with
[compact media](result.json). The role summary retains the root check
and omits the raw identity and port. [Host tests](host.gz) passed with
666 focused tests and 152 ignored. These are management-host changes
only. No new OS gate or physical qualification is claimed.

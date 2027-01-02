# Place and reconcile one USB Arm job

[Criteria](criteria.txt) · [Placement client](../../../../xtask/src/bin/agentos-place.rs) · [Journal](../../../../xtask/src/bin/place/journal.rs) · [Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

An operator can now use the existing placement CLI with the private
[option 5 SSH installer](../usb-progress/). This is a single explicitly
selected manager running a fixed Arm diagnostic through ttyUSB0. A
separate PC or Arm runtime job retains its original role restrictions.
The manager still grants root SSH. The USB serial and boot markers
cannot authenticate a target. Use only the isolated emulator setup.

## Operator contract

Use the private IPv4 inventory in MGMT_POOL. Each member requires boot
(the Linux management boot UUID), port, identity and known_hosts. The
last two are absolute paths to the operator key and its pinned SSH
host file. Address defaults to 127.0.0.1. Use a dedicated private local
MGMT_JOURNAL supporting Linux O_TMPFILE and directory locking. All
clients must trust the same directory and its ancestors. Set the
following inputs from trusted inventory before submitting a fresh job.

* MGMT_MANAGER selects the exact current boot. Other entries are never
  attempted, even on failure. The client checks the SSH host key,
  management boot, usb-menu role and control executable. The helper
  rechecks USB identity and requires the exclusive console lock.
* MGMT_USB_SERIAL is 1–64 ASCII letters, digits, hyphens or underscores.
  Use AOS-LAB in the emulator. Load the two USB modules as in the
  [manager exercise](../usb-progress/). Stop other collectors first.
* MGMT_REQUEST is a fresh 32-character lowercase hexadecimal operator
  ID. Never recycle a job ID. Store the original tuple outside the VM.

Run `make GUEST_OS=none management-place-usb` for one submission.
The helper waits for a fresh boot after WAITING FOR PRIMARY. Only the
test harness starts the emulated target. The 50-second SSH limit covers
a 30-second boot wait and the ten-second job. Ordinary management jobs
retain their 16-second limit. An intent reserves the request before
dispatch. A failed command never authorizes another launch.

For a missing result, preserve the original manager and journal. Use
`make GUEST_OS=none management-reconcile-usb` with the same inputs.
This checks the durable intent, retrieves the saved claim without
opening the serial port and records a matching completion. If this
fails, keep the request unconfirmed and independently fence the target
before reuse. The manager's claim disappears on reboot. Never redirect
inspection to a replacement boot. For a completed request, unset
MGMT_POOL and run `make GUEST_OS=none management-history-usb` offline.
Historical evidence cannot establish that the target is currently idle.

## Identity and compatibility

USB journal intents have version 2. The operator request names the
journal files. The manager's 32-digit request is the first 32 lowercase
hex characters of SHA-256 over UTF-8 lines containing usb-progress-v2,
manager boot UUID, adapter serial and operator request, each terminated
by LF. The raw receipt uses that derived ID. This binds lookups to the
selected tuple. It provides no protection against a malicious root,
fabricated journal or cloned endpoint. The wire protocol is unchanged.

The client still reads and writes version 1 PC and Arm runtime entries.
Older readers reject a directory containing USB intents. Upgrade readers
before enabling USB placement or keep a separate USB journal. Preserve
that journal on rollback. Serial, request and boot identity must agree
even for read-only recovery. The same tuple denotes the same observation
across workstations. This is not cluster-wide duplicate suppression.

## Reproduce

Use [the prior control procedure](../usb-progress/#repeat) through
the profile and pin exports. Keep the emulated Arm disk and virtboot
reader under PRIMARY_OUT. Use disposable private results. No physical
disk or network change is involved.

    set -eu
    umask 077
    work=$(mktemp -d)
    MGMT_RESULT="$work/normal" taskset -c 0,2,4,6 make GUEST_OS=none test-control-usb-submit
    MGMT_RESULT="$work/loss" taskset -c 8,10,12,14 make GUEST_OS=none test-control-usb-interrupted
    make GUEST_OS=none test-management-place
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observations

The initial [compile](before/compile.gz) rejected a capturing closure.
The shared test reporter now accepts a one-shot closure. The first
[second-journal experiment](before/cross.gz) exposed a false completion.
Two separate workstations were represented by independent directories
on one host. Both used the same operator ID and SSH boot. A refused
job for serial other [reconciled](before/second/) using the AOS-LAB
[receipt](before/journal/). That development format never shipped.
Replay now rejects those unbound intents and crossed completions.

The [normal run](normal.gz) verified [submission](normal/submitted.json),
[read-only reconciliation](normal/reconciled.json) and [offline history](normal/history.json).
The [fault run](loss.gz) took the journal writer lock after readiness
and before starting Arm. The remote operation completed but the
[local completion failed](loss/interruption.txt). No success was printed.
The original [reservation](loss/reserved.json) remained unconfirmed,
duplicate dispatch failed and [inspection](loss/reconciled.json)
recovered the result. The [normal](normal/wire.tx) and [interrupted](loss/wire.tx)
captures each had exactly six replies through retirement. Both runs
denied a second workstation using a different adapter. The first
inventory member was a deliberately unusable loopback peer. Both runs
used the explicitly selected second member.

The initial [replay](before/replay.gz) expected a completion mismatch.
Crossing serials invalidates the receipt ID earlier. The corrected test
requires that specific refusal and no stdout. The [placement suite](unit.gz)
passed 15, [management](management2.gz) passed 53 with 81 ignored and
[host](host.gz) passed including 753 xtask tests with 213 ignored.
The [control image build](build.gz), [direct USB job](direct.gz),
[malformed reply](uncertain.gz) and [ordinary two-boot PC and Arm
placement](pair.gz) passed separately. The [pair receipt](pair.json)
covers four management boots and withheld response recovery on the
same installed disks. Repeat it using the [primary kit](../primary-placement/).
These are local QEMU exercises. No physical installation or external
device was involved.

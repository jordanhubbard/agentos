# Pending Arm UART after a missing STATUS

[Criteria](criteria.txt) · [Pinned image layout](layout) · [Earlier placement failure](../../dec31/usb-direct/) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

In [one failed reboot](check/result.json) the second emulated PL011
reported a nonempty receive FIFO on **all 12 samples**. This is new
evidence beyond the Unix socket. The manager sent STATUS 14 to a
deliberately stopped Arm virt process. The [socket sample](check/queue-alarm.json)
contained its eight bytes. After resume the [socket](check/queue-after.json)
was empty. The retry was denied, the independent [late read](check/late-read.json)
received zero bytes, and the target transmit log ended after 15 complete
replies. Only then did the test query the emulated UART.

|Arm virt audit|Reply bytes of 39|Flag word on all 12 reads|PC in WFI loop|
|---|---:|---|---:|
|[check](check/flags.json)|0|0x80|11|
|[set1](set1/flags.json)|39|0x90|12|
|[set2](set2/flags.json)|39|0x90|11|
|[set3](set3/flags.json)|39|0x90|11|
|[set4](set4/flags.json)|39|0x90|10|
|[Installed pair](pair/flags.json)|39|0x90|10|

The [driver](../../../../boards/rpi5/port.c) polls bit 4 for RX empty.
The [mapping](../../../../boards/rpi5/port.xml) places the register at
0x09040000 + 0x18. The failure is consistent with pending input at
the UART after resume. Flags do not identify bytes, prove continuous
occupancy or explain why polling did not empty the FIFO. A common
idle PC occurs on both outcomes. It cannot diagnose a scheduler defect.
The one other failed-run PC, 0x200038, cannot identify a PD because
the PDs share virtual address ranges.

## Scope and trust

Only a private, disposable target with the pinned [admission payload](../../../../boards/qemu-aarch64/admission.sha256)
is eligible. The optional QMP endpoint is powerful. It is a Unix socket
in the test's private scratch directory. The scanner skips the unconnected
late.qmp listener only in this mode and still requires a unique connected
control peer. No monitor is provided to either guest. The trusted test
process sees registers and persists only PC and PSTATE, PL011 flags and
host time brackets. No data register is queried. Keep scratch private.
The endpoint and probes may perturb scheduling. Observations do not
extend the late read, clear the guard, retry a request or change a
failure to a pass. Each pair of QMP reads is non-atomic. The diagnostic
runs after the normal verdict and uses its own bounded QMP reader.

The [pilot](pilot/result.json) stopped on the new listener before a
STATUS timeout. A [separate experiment](probe/result.json) after a
complete reply tested fixed physical queue indices from the build
report. The first index check failed. That experiment was removed
before the comparison. There is no claim about sDDF queue contents.
The four controls ran concurrently and the failed check ran alone.
These samples do not give a failure rate or demonstrate a fix.

## Inspect the pinned instruction

The physical disk here is a regular file. The read-only extraction
matched the lab's port.img byte for byte. The [loader log](layout)
gives the kernel entry 0x8060000000 and first region offset 0.
The last region ends at 0x2a5fbc + 0x1f8. Subtracting that extent
from 2831076 bytes gives the concatenated data start 0xd130 for this
image. The PC offset 0x11410 therefore lands at file offset 0x1e540.
It branches to the preceding WFI. No symbol information is required.

    work=$(mktemp -d)
    mcopy -i "$MGMT_ARM/port.raw@@1048576" ::agentos.img "$work/agentos.img"
    sha256sum "$work/agentos.img"
    llvm-objcopy -I binary -O elf64-littleaarch64 -B aarch64 "$work/agentos.img" "$work/kernel.o"
    llvm-objdump -D --section=.data --start-address=0x1e53c --stop-address=0x1e544 "$work/kernel.o"

## Reproduction

Use the [counter setup](../../dec31/arm-port-counters/) and Linux
[queue prerequisites](../../dec31/arm-control-queue/). Use only private
disposable guests. Leave all optional AOS flags unset initially.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    work=$(mktemp -d)
    MGMT_RESULT="$work/check" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-uart-flags
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

To repeat the four controls, launch the first Make command concurrently
with distinct MGMT_RESULT paths and retain each exit code separately.
For the USB test use the [private address lab](../../dec31/placement-address/).
Insert AOS_QUEUE_AUDIT=1 AOS_PORT_AUDIT=1 AOS_LATE_TX=1 AOS_LATE_FLAGS=1
immediately before taskset **inside** the clean environment in the
test-usb-placement-ip command. The [pair](pair/result.json) passed
in 57.73 seconds. Both manager consoles were read over SSH. The late
reply is on the separate private control channel.

The replay checks all six distinct boots, the queue and port records,
transmit log, late read, twelve ordered samples per run, and mutated
flags and missing rows. It requires the observed failure to stay a
failure. Host checks here concern the test harness only. No kernel,
target code, payload, production credential or physical device changed.

[Tool versions](versions). Management passed 23 tests with 28 ignored.
The test-host xtask library suite passed 718 with 195 ignored. The
explicit QEMU runs above are recorded separately with logs and Make
exit codes. The opt-in register check has no physical-board coverage.

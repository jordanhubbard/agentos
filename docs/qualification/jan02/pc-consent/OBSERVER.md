# SSH observation before local input

[Criteria](observer-criteria.txt) · [Display relay](../../../../xtask/tests/management/display.rs) · [Live record](observer/result.json) · [Earlier run](observer-first.json)

A separate x86 KVM manager booted the fitted [option 5 disk](../usb-enrollment/media.json)
read-only. Both manager and target used -serial none. The manager
reported [32 unknown UART slots](observer/ports). After a fresh EFI
installation, the target booted the same held file read-only in a
[second QEMU](observer/consent.launch) with i8042 disabled and a USB
keyboard. The manager never received the installed disk or QMP socket.

The host took a QMP screenshot, packed it with agentos-console and
sent it over a virtual FTDI adapter. The Linux manager collected the
bytes from ttyUSB0. The host retrieved the packet over pinned SSH,
checked its digest, rejected wrong session and packet pins, decoded
the frame and compared every byte with the source PPM. Only then
could the test harness inject F10 and F6 via QMP. The second display
capture verified the seL4 diagnostic marker on the same collector.
The host controls both QEMU instances and can fabricate this evidence.

The first [run](observer.log.gz) took 575 ms from the armed sample to
completion of the first relay. The [repeat](observer2.log.gz) took
588 ms and tightened the post-revocation check from exit 255 to require
Permission denied as well. The harness requires at least a nominal
two-second allowance in the 12-second window, measured from first
observation. Neither measurement includes a human operator or bounds
the time already spent waiting for the first sample.

The two packet lengths were 30371 and 40027 bytes. The second started
at offset 30371 with zero skipped bytes. The [replay](replay.log.gz)
decodes both archived packets with the CLI, rejects truncation and a
changed last byte, and cross-checks the collector, packet pins and
full-screen hashes. Replay depends on trusted archives and cannot
establish timing or current device state.

## Reproduce on the lab host

Use the private option 5 setup exports from the [enrollment test](../usb-enrollment/)
through SSH_SETUP_SHA256, the [base disk prerequisites](README.md)
and an existing CONSENT_OUT from pc-consent-image. Use a new MGMT_RESULT.

    MGMT_RESULT="$work/observer" taskset -c 8,10,12,14 make GUEST_OS=none test-pc-consent-display
    cargo test --locked --offline -p xtask --test management display::

For the [existing menu regression](normal2.json), use PC99_BYTES=136315392,
PI5B_BYTES=251659776, the two corresponding PC99_SHA256 and PI5B_SHA256
pins from the trusted enrollment, PI_READER pointing to virtboot/u-boot.bin,
and BOOT_RECEIPT pointing to current/provision.json. Export those values
and run make GUEST_OS=none test-pi-control-menu-targets with a fresh
MGMT_RESULT. The [first launch](normal.log.gz) omitted the two hash
variables and failed before boot. The [corrected run](normal2.log.gz)
passed, including the existing two identical screen samples. It uses
the original menu disk. No new consent-enabled pair is implied.

A simulated display bridge cannot validate physical video capture,
USB throughput or HP firmware behavior. The SSH client has no target
keyboard path. An independent console operator is required on hardware.

The [final live run](observer-final.json) took 577 ms to verify the first
frame. [Management](check-management.gz) passed 88 with 114 ignored.
[Host](check-host.gz) passed with 767 xtask tests and 219 ignored.
Both include the final source. Archived observer-host and
observer-management results precede the new packet replay.

# Single UART handoff for the Arm admission lab

[Criteria](criteria.txt) · [TCB](../../../../docs/TCB.md) · [Pinned media](../../../../boards/rpi5/primary.sha256) · [Driver](../../../../boards/rpi5/primary.c) · [Exercise](../../../../xtask/src/qualification/arm/primary.rs)

The existing virt management test uses separate debug and binary ports.
This experiment uses just the primary PL011. It requires a trusted, silent
peer until CR LF AOS-PORT-1 CR LF, followed by fixed 8-byte requests and
39-byte replies. Reboot on framing loss. No login, SSH, terminal service,
or authenticated channel is supplied by this image. The marker and XOR
provide no sender authentication. A serial peer can start and stop agents
and may have bootloader access even on failure. Keep this off shared links.
The marker signals readiness only. A reset cannot exclude all early input.

## Reproduce in a trusted checkout

Follow [Arm kit build](../arm-control-rebuild/#reproduce) through the
offline control.mk step. Keep its compiler and host tools on PATH, add
fdtget, QEMU AArch64 and jq, and return to the repository root.

    export ARM_LINK_BUILD="$work/fresh/build" PRIMARY_OUT="$work/primary"
    make GUEST_OS=none arm-primary-images
    make GUEST_OS=none test-arm-primary
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Use short absolute private paths without spaces or commas. Use new output
directories on every build and test. Trust the host, repository and scratch
storage throughout. File pins detect drift under this assumption. They
cannot authenticate the boot chain. The test uses TCG, one Cortex-A57,
2 GiB, QMP shutdown and no NIC. The virt disk needs its separate virtboot
firmware. Only rpi5b_2gb.raw has the matching Pi U-Boot on FAT. Neither
file is a general installer. Do not write physical media from this test.

## Boundaries and observations

The [first build](media.gz) and [fresh SDK build](final.gz) match for both
disks, both U-Boot 2024.07 binaries, both payloads and the damaged control.
The latter build used a freshly hash-checked Microkit 2.3.1 archive.
The final Make build checksum step was run separately on those outputs.
Both sets use the release MCS kernel with printing disabled. Both CNode
reports match port.caps. Only serial_pd gets the uncached device page,
with no IRQ or DMA grant. The polling loop can stall on a stuck device.
The Pi firmware DTB describes serial10, address 0x107d001000 and a
9.216 MHz clock. The driver selects 115200 8N1 with divisors 5+0/64
there and 13+1/64 at 24 MHz on virt. See [Pi serial interfaces](https://www.raspberrypi.com/documentation/computers/configuration.html)
and [Microkit platforms](https://docs.sel4.systems/projects/microkit/platforms.html).
Actual clocks, cable, firmware handoff, physical baud rate, board revision,
memory layout and exclusive physical access remain untested.

The startup-only smoke probe expired intentionally after four seconds.
[Direct protocol](first.gz) then passed. [First FAT suite](fat.gz) and
[repeat](confirm.gz) each passed 260 exchanges per successful boot.
Read direct/ and fat/ for wire output and request, state, counter and
timing events. The exercise includes malformed and duplicate requests,
start, progress, stop, stale epoch, successor and sequence exhaustion.
A seven-byte prefix produced no reply during the 100 ms observation.
Without debug output this does not prove absence of transient execution.
The damaged disk produced hash refusal without a handoff in the observed
window (500 ms following refusal, then QMP quit). No later behavior is
inferred. No physical or production OS gate was run.

[Debug header](debug.gz) failed compilation by design. The first negative
fixture also omitted fat.bin. Isolated [changed DTB](dtb.gz), [invalid SDK](archive.gz)
and [modified disk with regenerated local checksums](tamper.gz) all
failed their respective pins. [Host tests](host.gz) passed including
744 focused tests with 211 ignored. [Original management regression](prior.gz)
uses the separate two-port image and its own SSH environment. It does
not demonstrate SSH control of this primary UART.

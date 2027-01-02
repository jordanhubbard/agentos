# Local keyboard installation for a PC without COM1 and a Pi 5B

[Criteria](criteria.txt) · [Installer menu](../../../../xtask/src/qualification/install_menu.rs) · [Physical acceptance](https://github.com/jordanhubbard/agentos/issues/468)

Use option **6** to build an x86-64 USB setup image with two diagnostic
payloads. The HP image asks for **F10 then F6 within 12 seconds** on
every boot. The Pi uses the ordinary diagnostic firmware. The setup disk
has no SSH keys. Use [option 4](../../jan01/ssh-menu/) for separate
SSH management with automatic PC startup. Option 6 cannot authorize a
cluster join or a physical write. Anyone controlling UEFI input can
start the PC. Trust the firmware, display, keyboard and private builder.

## Reproduce in private scratch

On Linux x86-64 with KVM, follow the [rebuild instructions](../../jan01/rebuilt-menu/)
for MGMT_DEPS, USB_MODULE and the ordinary PI_REBUILT with its matching
virtboot/u-boot.bin. First build [consent.raw](../pc-consent/) with
the original compact PC_REBUILT and pinned GNU EFI source. Then switch
the PC input to the wrapper. Use a trusted local filesystem with room
for multiple copies. Supply regular files only.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export PC_REBUILT="$CONSENT_OUT/consent.raw"
    export PI_REBUILT MGMT_DEPS USB_MODULE
    unset PAIR_INPUT MEDIA_INVENTORY MGMT_PUB INSTALLER_PRIVATE_EXPORT
    /usr/bin/timeout -k 10 1200 make GUEST_OS=none install-media <docs/qualification/jan02/keyboard-consent/answers

The [answers](answers) use synthetic capacities. The deadline is for
these small test cases. For a reviewed [inventory](../usb-plan/OPERATOR.md),
set MEDIA_INVENTORY, run the command without redirection and choose
**i6**. Confirm the three roles and exact sizes before entering
`BUILD LOCAL KEYS`. Require a successful menu exit and a new result.json
with passed and pc_local_keys true. Stop on any error. The initial setup
and its fitted replacement can have different hashes. Use only the
selected transfer from that result.

    export MENU_DIR=/absolute/path/from/the/build/log
    export MENU_SHA256=$(sha256sum <"$MENU_DIR/result.json" | cut -d' ' -f1)
    private=$(mktemp -d)
    PRIVATE_OUT="$private/media" make GUEST_OS=none export-keyboard-preparation

Authenticate the outer archive digest separately. Follow the
[receiver procedure](../preparation-kit/) in a fresh private directory.
KEYBOARD.md includes startup instructions and exact verification and
extraction commands. Keep the archive private. Development signing,
redistribution clearance, HP firmware compatibility, actual Pi execution,
power-loss recovery and physical USB writes remain outside this proof.

## Checks

The [original menu](before.log.gz) rejected choice 6. Two initial
attempts ([first](first.log.gz), [repeat](repeat.log.gz)) failed before
selection. The host's timeout wrapper passed zero bytes of the 49-byte
input through to cat. GNU /usr/bin/timeout preserved all 49. The
[pilot](pilot/menu.json) ran directly and exercised the received
[targets](pilot/written.json). The final code shares WrittenProfile for
input selection and receipt validation, checks the source and partition
together and includes the key directions in the exported guide.

[Plain BUILD](cancel.log.gz) canceled. Both [automatic input with option 6](wrong-key.log.gz)
and [keyed input with option 3](wrong-stock.log.gz) failed before
provisioning with Make exit 2. The imported inventory tests check every
confirmation against i3 through i6. The pilot receipts exercise rejection
of missing, reversed and automatic boot records and substituted PC pins.

## Final run

[Inputs](inputs) · [Versions](versions) · [Menu](final/menu.json) · [Build](final.log.gz) · [Early statuses](early-exits) · [Final statuses](exits)

The repeat used taskset -c 8,10,12,14 inside GNU timeout. It passed
[provisioning](final/provision.jsonl.gz), [resizing](final/fit.json),
[keyboard writes](final/keyboard.json) and [received disk verification](final/written.json).
Cancellation wrote zero bytes for each board. The [events](final/events.jsonl.gz)
show independent x86 QEMU USB launches with serial and i8042 disabled.
The wrong key produced the pinned refusal screen and firmware shutdown
in 3467 ms from launch. F10 then F6 produced the full-HD survivor marker
and QMP shutdown in 8795 ms from launch. These include VM startup and
measurement overhead. They are not HP timings. The [Pi reader](final/pi-reader.log.gz)
checked payload bytes under Arm virt. It did not run Pi firmware on Pi hardware.

The [private export](export.log.gz) has this [digest](kit.sha256).
The [generated guide](KEYBOARD.md), [archive contents](SHA256SUMS) and
[receiver log](receive.log.gz) bind the three decoded [disk hashes](disks.sha256).
Use fresh results on rebuild since GPT identifiers vary.

For the earlier [preparation kit](../preparation-kit/) I repeated export
and [extraction](stock-check.log.gz). Comparing [manifests](stock.SHA256SUMS)
shows the two Rust host binaries changed, so the [archive hash](stock.sha256)
differs. The guide, payloads and setup program archive matched.
Running make GUEST_OS=none test-installer-menu-targets with the original
transfer, receipt, sizes and reader passed [both automatic PC boots](stock-written.json)
and returned an identical written receipt. AOS_MENU_KEYS was unset.

The [host rerun](host2.log.gz) used make GUEST_OS=none -j4 test-host
with private BUILD_TMP_DIR. [Focused tests](suite.gz) ran cargo test
--locked --offline -p xtask --lib --bin agentos-menu-kit --test management.
The suite passed 768 library, 2 export and 88 management tests with 219
library and 114 management ignored. A replay test was added after launching
the repeat. No target firmware, kernel or writer code changed. These are
host preparation and QEMU checks. The preceding full OS gate belongs to
the [PC firmware branch](../pc-consent/) and was not rerun for this change.

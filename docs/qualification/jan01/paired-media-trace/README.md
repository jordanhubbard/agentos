# PC and Pi diagnostic setup with the serial trace readers

[Acceptance](criteria.txt) · [Merge and parents](parents) · [Receipt fix](verified) · [Final code](final) · [Hardware boundary](https://github.com/jordanhubbard/agentos/issues/468)

The integration joins the keyboard and SSH setup branch with the Arm
trace experiments. Both had added targets at the end of
mk/qualification.mk. Preserve both sections. An independent comparison
applied the earlier trace hunks to the setup version, appended the trace
tail and compared the complete Makefile. The files in tools/cm5-pool
also match 43887a036, the source used for the six-board partial-start
test. This is file equality only.

## Reproduce the archive failure and fix

At the merge commit the [replay](traces.gz) passed group37 and failed
frame-group with a missing file. The original lab had [20 text files](receipts)
matching the ignored *.elf pattern. Each contains three SHA-256 entries
for the requester, collector and serial binaries. Restoring the original
receipts allowed [all six readers](traces2.gz) to pass. No digest or
acceptance change. The strict [fold screen](screen.gz) still fails 0/3.

Test a source archive in Bash with the [four-board toolchain](../trace-fold/).
The full checkout and a fresh Git export each replayed all six suites.
Use the receipt fix revision for the [fresh export](fresh.gz). The
[combined display/UART check](combined.gz) replayed existing SSH receipts.
The [PC boot](rebuilt.gz) used the [independent build](../usb-pcbuild/)
over QEMU USB with no COM port and matched the [complete frame](display.json).

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    here=docs/qualification/jan01/paired-media-trace
    work=$(mktemp -d)
    mkdir "$work/fresh"
    git archive -o "$work/check.tar" "$(cat "$here/verified")"
    tar xf "$work/check.tar" -C "$work/fresh"
    cp boards/installer/pc-rebuild.lock "$work/fresh/Cargo.lock"
    (cd "$work/fresh"
     make GUEST_OS=none qualification-trace-{group37,frame-group,frame-phases,frame-period,frame-flip,fold}-replay
     MGMT_RESULT="$PWD/docs/qualification/jan01/usb-combined/live" make GUEST_OS=none check-installer-combined
     MGMT_RESULT="$work/pc" make GUEST_OS=none test-rebuilt-pc-usb)

## Installer changes

The [first keyboard test](before.json) passed both disk checks. The
[screen](before.png) nevertheless advised removal after cancelling.
PID 1 now reports only session end. Blank disk selection input reports
cancellation. Only the selected writer reports the path and USB serial
after final whole-disk verification, disk sequence recheck and close.
The [first edit](early-return) accidentally returned on a nonempty path.
The [capture](early-return.png) shows a return to the menu without
confirmation. The operator stopped that test VM with SIGTERM. The
[broken pipe](early-return.json) reflects that stop. The corrected
test used a new setup image and fresh virtual drives.

The [corrected keyboard test](result.json) booted the UEFI image
under Q35 KVM without a NIC. QMP injected key events. I checked the
[PC](verified-pc99.png) and [Pi](verified-pi5b.png) completion screens.
Both show the earlier cancellation, removal instructions only after
verification and the expected virtual USB identifiers. The host
checked zero bytes written on each cancellation and both final disk
hashes after shutdown. The [eight writer scenarios](writer.jsonl)
used different [small raw inputs](writer-inputs) and disposable drives.
The [writer log](writer.gz) includes the separate archive test.

Follow [setup prerequisites](../usb-inventory/) using [these disk
inputs](provision.json). Set BOOT_RECEIPT and BOOT_DISKS to the
matching test pair. Use absolute paths. From the final checkout run

    export PC99_BYTES=136315392 PI5B_BYTES=251659776
    export PC99_SHA256=$(jq -r .evidence.pc99.sha256 "$BOOT_RECEIPT")
    export PI5B_SHA256=$(jq -r .evidence.pi5b.sha256 "$BOOT_RECEIPT")
    unset MGMT_PUB INSTALLER_PRIVATE_EXPORT
    export INSTALLER_OUT="$work/fixed" MGMT_RESULT="$work/passed"
    make GUEST_OS=none installer-usb-local
    export INSTALLER_SHA256=$(cut -d' ' -f1 "$INSTALLER_OUT/SHA256SUMS")
    make GUEST_OS=none test-installer-local
    make GUEST_OS=none installer-transfer
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

The [transfer](kit.json) was copied to private storage and
[verified](verify.gz) using make GUEST_OS=none verify-installer-transfer
with TRANSFER_DIR set to the copy and TRANSFER_SHA256 from the receipt.
The [manifest](media.json) covers the setup disk and both diagnostics.
Keep these sizes for QEMU only. The setup image contains no SSH enrollment.
No persistent cluster, Pi boot, physical write, release or new OS gate
is established. No live SSH retest on this edit. The [final host suite](hostfinal.gz)
passed 726 library tests with 201 ignored. [Management](mgmtfinal.gz)
passed 35 with 54 ignored. [All six replays](tracesfinal.gz) passed on
the final source. The [timing gap](../trace-fold/) remains open.

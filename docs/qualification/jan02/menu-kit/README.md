# Take the keyboard build to the preparation host

Use a successful [keyboard menu](../menu-inventory/) build on a trusted
Linux builder. Keep the original evidence tree and its absolute paths.
Review result.json, the selected transfer, all capacities and the sibling
written/result.json from that run. Save the menu result digest at review
time. If the menu was fitted, its base transfer is **not** the selected kit.

```sh
export MENU_DIR=/absolute/path/to/keyboard-run
export MENU_SHA256=$(sha256sum <"$MENU_DIR/result.json" | cut -d' ' -f1)
export PRIVATE_OUT="$(mktemp -d)/handoff"
make GUEST_OS=none export-menu-transfer
```

Retain the printed private.tar SHA-256 independently. The destination must
be absent. A failed attempt can leave an empty directory. Use a new path
after diagnosis. Transport private.tar privately. Authenticate the expected
digest separately, compare it before extracting or running anything, and
use a fresh private directory on compatible Linux with the same CPU ABI.

```sh
sha256sum private.tar
# After independently confirming that digest
mkdir -m700 received && tar -C received -xf private.tar
cd received && cat START.md
```

Follow the generated verification and optional regular-file extraction
commands. Allow additional temporary space for compressed frames. The
included receiver cannot provision a device. Keep the keyboard setup,
HP target and Pi target roles separate. The kit contains no SSH enrollment,
device inventory, full evidence tree or remote management installation.

The menu hash binds the selected directory, manifest pin, setup hash and
sizes. The exporter checks the sibling rehearsal success, cleanup and three
image hashes, then packages the decoder's checked snapshot. It relies on
the original menu's checks of boot evidence. It cannot authenticate a
dishonest builder or detect forged local receipts. Digest checks alone
do not establish the identity or current state of a physical disk.

## Exercised on the build host

[Round trip](round.gz) used the exact saved [base](../menu-transfer-boot/base-run/result.json)
and [fitted](../menu-inventory/menu.json) receipts. Both exports rebuilt
and checked the setup programs. Each archive was copied into separate
scratch, compared, extracted and verified using the enclosed executable.
The fitted commands produced three new files matching the written hashes.
Reusing the destination left the original intact. Wrong pin, absent written
receipt and substituting [another rehearsal](../usb-plan/menu.json) all
failed without an archive. These are same-host transfer checks with
synthetic capacities. No new QEMU boot, physical write, Pi execution,
public redistribution or release qualification is claimed.

[Focused tests](final.gz) cover failed menu, incomplete cleanup, SSH
profile, damaged streams and receiver behavior. [Host suite](host.gz)
passed including the new test and 766 xtask library passes with 219 ignored.
Existing unused-function warnings remain.

```sh
make GUEST_OS=none test-menu-transfer test-media-unpack
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)/host"
```

# Import the preparation host's USB inventory

Use the [read-only planner](../usb-plan/OPERATOR.md) on the trusted
preparation host. Keep its JSON private. It contains device serials.
Transfer the original output over a trusted channel if building elsewhere.
Check its source and freshness independently. The build host treats this
as a sizing proposal. It never opens the device paths in the inventory.

With the same [build inputs](../../jan01/keyboard-menu/) as manual entry,
use the absolute path to a regular file up to 4096 bytes. For example,
in the planner's original shell run

    make GUEST_OS=none install-media MEDIA_INVENTORY="$work/inventory.json"

Choose **i3** for a keyboard setup disk, **i4** for the
[private SSH installer](../../jan01/ssh-menu/) or **i5** for
[SSH plus unauthenticated Pi UART control](../../jan01/control-menu/).
The last two require the corresponding private build inputs and output
directory. Keep the debug cable isolated. With MEDIA_INVENTORY set, only
the import choices and cancellation are accepted. Unset it for manual entry.

Review HP, Pi and setup separately against your original device records.
Check every path, serial, sequence and byte count. A plausible inventory
can still be stale, altered or misassigned. On uncertainty, cancel and
remeasure. The normal mode-specific confirmation is still required.
No device names or serials enter the provisioning command. The menu
creates files only. Physical writes require separate authorization.

## Rehearsal

[Criteria](criteria.txt) · [Versions](versions) · [USB cases](usb.jsonl)
· [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

Use the [USB test prerequisites](../usb-plan/) and compact keyboard
inputs. These commands use disposable QEMU data only. The answers file
contains an explicit keyboard build confirmation for the test fixture.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
f=docs/qualification/jan02/menu-inventory
work=$(mktemp -d)
make GUEST_OS=none test-media-plan-usb >"$work/usb.log" 2>&1
lab=$(awk '/^Evidence: / {print $2}' "$work/usb.log")
grep '^{' "$lab/distinct.log" | jq . >"$work/inventory.json"
cmp "$f/inventory.json" "$work/inventory.json"
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$work/host"
MEDIA_INVENTORY="$work/inventory.json" /usr/bin/timeout -k 15 800 taskset -c 0-7 make GUEST_OS=none install-media <"$f/answers"
```

The [six boots](usb.gz) passed after moving disk validation to the
[shared module](../../../../xtask/src/media_inventory.rs). The distinct
capture matched [the earlier inventory](../usb-plan/plan.json) exactly
after jq formatting. Enumeration may vary on another machine.
The [first host run](initial-host.gz) passed 763 focused tests.
An unknown JSON key containing an escaped terminal command reached the
[error text](before.txt) in a negative test (shown with cat -v). The
menu parser now reports only line and column. The [repeat](bad.json.gz)
and [FIFO](pipe.gz) failed before confirmation with Make exit 2.
The [final host suite](host.gz) passed 764 focused tests with 218 ignored
and three planner tests. The final parser error change affects import only.

The first three launches ([one](first.gz), [two](second.gz),
[three](third.gz)) exited 2 at the choice prompt. The local timeout
wrapper supplies its own program on stdin. Switching to /usr/bin/timeout
preserved the answers. Wrong confirmations cancelled [i3](i3.gz),
[i4](i4.gz) and [i5](i5.gz) before provisioning. Host tests compare
all three imported plans and confirmations to manual input. Only i3
was built end to end in this rehearsal.

## Comparison with manual entry

**The predeclared cross-build disk hash criterion failed.** Keep this
result separate from the end-to-end checks within each build.
The [manual](manual-provision.json) and [imported](imported-provision.json)
provision receipts agree on both source images, capacities, partition
hashes and Pi disk digest. The PC disk and consequently the setup digest
differ. [Provisioning](../../../../xtask/src/qualification/provision.rs#L462)
specifies fixed GPT IDs only for an enrolled replica. These independent
keyboard builds each received new identifiers. Keeping that behavior
avoids cloning identifiers across separate builds.

[Every changed PC byte](differences) from GNU cmp -l falls into these
one-based ranges, with values shown in octal in the file.

| Field | Primary | Backup |
|---|---|---|
| Header CRC | 529–532 | 201326609–201326612 |
| Disk GUID | 569–584 | 201326649–201326664 |
| Partition table CRC | 601–604 | 201326681–201326684 |
| ESP unique GUID | 1041–1056 | 201310225–201310240 |

Comparing [manual](manual-files.sha256) and [imported](imported-files.sha256)
setup root trees, 21 of 23 regular files matched. Only etc/pc99.info
and etc/pc99.zst changed. Each setup initrd contained its own PC disk,
verified by decompression and cmp. This does not assert byte identity of
the remaining setup container metadata. All six streams in the
[manual](manual-transfer.json) and [imported](imported-transfer.json)
transfers decompressed byte-for-byte to their respective source images.
Recheck on the build host with K pointing at each keyboard evidence
directory and P at the corresponding provision directory.

```sh
set -eo pipefail
cpio --quiet -i --to-stdout etc/pc99.zst <"$K/setup/initrd" |
  zstd -dc | cmp - "$P/boot-disks/agentos-pc99.raw"
for role in pc99 pi5b; do
  zstd -dc "$K/fitted-transfer/agentos-$role.raw.zst" |
    cmp - "$P/boot-disks/agentos-$role.raw"
done
zstd -dc "$K/fitted-transfer/agentos-setup-x86_64.raw.zst" |
  cmp - "$K/installer-fitted.raw"
```

The [imported build](menu.json) and [recipient rehearsal](written.json)
passed. The [base](keyboard.json) and [fitted](fit.json) sessions each
reported zero cancellation writes on both targets. QEMU booted the PC
through desktop-port and desktop-usb. Arm U-Boot read the Pi payload
without executing it. No physical installation or hardware compatibility
claim follows. The transfer remains private.

For a completed keyboard run, [export a private handoff](../menu-kit/)
with its selected images, receiver and capacity-specific instructions.

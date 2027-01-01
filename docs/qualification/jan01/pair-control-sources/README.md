# Build and install the QEMU pair from offline sources

[Operator steps](OPERATOR.md) · [Acceptance](criteria.txt) · [Source base](base) · [Tools](versions) · [Hardware gate](https://github.com/jordanhubbard/agentos/issues/468)

One [private source archive](kit.sha256) builds the two QEMU admission
targets used for the installed-pair qualification. No retained target
disks, installer image or enrollment files are required. The [PC
kit](../usb-pcbuild/) includes a pinned Git snapshot, vendored crates
and SDK. The [Arm control kit](../arm-control-rebuild/) includes
prebuilt SDK and firmware inputs. This is an offline target build,
not an independent rebuild of the kernel or the entire toolchain.
The current checkout and Linux manager dependencies remain necessary
for the keyboard installer, SSH and workload tests.

## Export and checks

On the trusted Linux export host use the PC export prerequisites,
including its pinned Git object, SEL4_SDK and Cargo cache, together with
the verified ARM_INPUTS tree. Use private local scratch. The exporter
rejects either nested archive unless its previous digest matches.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    export PAIR_SOURCE_OUT="$(mktemp -d)/kit"
    make GUEST_OS=none export-qemu-pair-sources
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    cargo test --locked --offline -p xtask --test management

[First export](export.gz) and [repeat](repeat.gz) matched byte for
byte. The [manifest](inputs.sha256) binds both archives, the top-level
[recipe](../../../../boards/installer/pair-control.mk) and [PC output
hashes](../../../../boards/installer/pc-admission.sha256). Appending
one byte to either [PC](pc-sources.tar.zst.gz) or [Arm](control-sources.tar.gz)
archive stopped the parallel build before either extracted. An
[existing build](reuse.gz) also failed closed. Only accept a fresh
result together with exit zero. A previous result can survive a
refused second invocation.

The [clean extraction](build.gz) ran both builds with make -j2.
The PC recipe selects PC99_ADMIT=1, retains the complete module
including debug metadata and uses the original GRUB display settings.
It preserves the published survivor recipe and verifies all six new
outputs. The PC disk matches the existing installed_pc DISK pin. The
Arm outputs match the [existing disk and firmware hashes](../../../../boards/qemu-aarch64/admission.sha256).
Compiler warnings remain in the build log. [Host](host.gz) passed
744 xtask tests with 210 ignored and [management](management.gz)
passed 39 with 64 ignored. Live scenarios are recorded separately.

## Live installation and restart

The [keyboard menu](keyboard/menu.png) ran inside x86-64 KVM on
temporary admission setup media built with both new targets.
[Inventory](keyboard/inventory.png) distinguished the setup drive
and destinations. [PC](keyboard/confirm-pc99.png) and
[Arm](keyboard/confirm-arm-virt.png) selections were each cancelled
before confirming a fresh selection. Both [cancel counters](keyboard/result.json)
were zero. The installer retained the FAT [block-count warning](installer-warnings.txt).
The temporary setup digest identifies this invocation only. The two
target digests have independent fixed pins.

The [installation](install.gz) and [placement](result.json) completed
in 118.346 s including deliberate failures and reconciliation. Each
[installed disk](disk-identity.jsonl) retained its device and inode.
After unsetting PC99_ADMIT_DISK, MGMT_ARM and USB_MODULE, we ran
[preflight](preflight.gz), [another boot](reboot.gz) in 47.97 s and
[final preflight](post.gz). The [six journal records](entries.json)
survived, including four historical results and two deliberately
unconfirmed intents. Both manager boot IDs and request IDs changed. After shutdown
all three [saved files](saved.sha256) compared byte for byte with the
original build products.

| Placement | PC99 completed calls | Arm virt progress counter |
|---|---:|---:|
| Install | [32](reconciled.json) | [429 to 8491](arm-reconciled.json) |
| [Reboot](boot-1/result.json) | [32](boot-1/reconciled.json) | [200 to 6263](boot-1/arm-reconciled.json) |

These are bounded QEMU qualification jobs with separate Linux managers,
SSH and a host journal. Both workers retired each time. The new kit
does not deliver persistent guest RAM, physical isolation, a resident
cluster daemon, general migration or a Pi management UART. Use only in
the private lab. No source kit was attached to a public release.

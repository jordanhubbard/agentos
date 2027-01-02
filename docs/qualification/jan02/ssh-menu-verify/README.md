# Verify the disks written in the monitored SSH menu session

[Criteria](criteria.txt) · [Base](base) · [Deferred hardware work](https://github.com/jordanhubbard/agentos/issues/468)

Previously the menu's monitored session [finished](before.json) without
the held-file postflight. The [option 4](../../jan01/ssh-target-readback/)
and [option 5](../../jan01/ssh-control-readback/) checks required a separate
installation. Both menu choices now use the original SSH writes for the
monitoring and disk tests. The separate replayable checks remain available.

The Linux manager opens two disposable USB disks. After writing, it gives
up the PC disk and monitors a PC99 VM over a USB display channel. The
operator checks a separate Arm virt UART session and SSH revocation.
After manager shutdown the harness keeps the write descriptors open
and exposes only links to the two disks in a private directory. It
checks descriptor identity, size and complete disk hashes before and
after the existing PC port and USB boots and Arm U-Boot readback.
The independent Arm console does not boot the Pi payload.

The host checks the installed disk IDs, FAT hashes, reader digest,
payload digest and execution flags against its original provisioning
receipt. Both keyboard and SSH paths use the same comparison. The
selected pair supplies the reader, including for temporary rebuilt inputs.
The ordinary diagnostic path refuses the Pi control profile. The control
path requires that exact profile. The standalone archived profiles retain
their fixed bindings. The menu's published JSON format is unchanged.
Find the extra receipts under write/targets.json and write/result.json.

## Reproduce locally

Follow the [compact SSH prerequisites](../../jan01/ssh-menu/) with
Linux, KVM, OVMF, QEMU, a private filesystem supporting hard links and
the absolute MGMT_DEPS, MGMT_ARM and USB_MODULE inputs. Use a validated
compact PC and admission Pi pair as PAIR_INPUT. For control also set
PI_REBUILT to the [control disk](../../jan01/primary-uart/) with its own
sibling virtboot/u-boot.bin. Keep the setup, key material and logs private.
These plans create fresh files at virtual disk capacities. Do not supply
device paths.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
unset MGMT_PUB INSTALLER_PRIVATE_EXPORT PC_REBUILT
lab=$(mktemp -d)
env -u PI_REBUILT SSH_MENU_OUT="$lab/diag" make GUEST_OS=none install-media \
    <docs/qualification/jan01/ssh-menu/answers
env -u PAIR_INPUT PC_REBUILT="$PAIR_INPUT/diagnostics/agentos-pc99.raw" \
    SSH_MENU_OUT="$lab/control" make GUEST_OS=none install-media \
    <docs/qualification/jan01/control-menu/plan
unset PI_REBUILT SSH_MENU_OUT
make GUEST_OS=none test-ssh-menu
make GUEST_OS=none test-keyboard-menu
cargo test --locked --offline -p xtask --test management
cargo test --locked --offline -p xtask --lib install_menu::
make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

Root access on the dedicated manager can bypass the writer's checks.
Only the dedicated manager offers SSH. Neither disk installs a resident
SSH service. **Option 5 grants unauthenticated control on the Pi UART.**
Keep that connector physically isolated. No physical operations, Pi
execution, DMA containment or cluster installation are qualified here.

## Results on madmax

The original control session in before.json recorded same_inodes_checked
as false. Fresh option 4 and 5 sessions passed with it true. The monitored
write stage took 42.930 s and 43.767 s respectively. Both completed
rotation and separate debug checks. A repeat from the [private option 4
copy](OPERATOR.md) took 42.688 s for that stage. Its targets.json matched
diag/targets.json byte for byte. These durations exclude the full build.

For each crossed profile, use the opposite provision.json as BOOT_RECEIPT
with the target in OPERATOR.md or test-pi-control-menu-targets. Both
refused the profile before VM launch (cross-control and cross-diag, Make
exit 2). For bad, copy PAIR_INPUT into a disposable directory and run
option 4 there. After previous-check starts, replace only the copy's
arm/virtboot.bin with the control reader. The reader-swap record shows
both digests and the untouched source. The write failed with “unqualified
Pi FAT and reader combination” (Make exit 2). Neither final nor pending
menu success appeared. See bad-publication and bad/write.json.

The SSH integration passed (1 selected), including stale inherited paths.
Keyboard integration passed (3 passed, 1 ignored) on repeat. The first
keyboard command selected unavailable CPUs 32–39 and exited before launch.
Management had 79 passes and 102 ignored. All 10 focused menu tests passed.
test-host passed with 760 focused xtask passes and 217 ignored. The
compressed logs and exit codes include the failed attempts. Receipts
describe these runs. Fresh enrollment produces new keys and digests.

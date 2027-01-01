# SSH admission on two EFI-installed QEMU targets

[Issue #468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.md) · [Toolchain](versions) ·
[Trust boundary](../../../TCB.md#pc99-opt-in-boot-admission) ·
[Live scenario and replay](../../../../xtask/tests/management/installed_pc.rs)

## Reproduction

Use Linux x86-64 with KVM for the separate management VMs, loopback
SSH, private /var/tmp and the pinned SDK in [the kit build](../../dec29/paired-software/).
Use the [installed pair prerequisites](../installed-pair/) for MGMT_DEPS,
MGMT_ARM and GNU_EFI_SOURCE. MGMT_WRITER is needed only for the prior
compact regressions. The new pair creates both ephemeral writers privately.
Use matching GNU EFI, GRUB, OVMF, AAVMF, mtools, clang/lld, SDK and
QEMU. Leave AOS_PC99_DISPLAY unset. Use a populated offline Cargo cache.

Run `make GUEST_OS=none qualification-pc-arm` to build the PC disk,
exercise grants, refusals and the setup fault, rerun stock, then install
and launch both targets. It prints a fresh private output directory.
Check pair/result.json and retain the referenced build evidence.
The individual steps and additional regressions follow.

```sh
set -eu
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
make GUEST_OS=none qualification-pc99-survive
make GUEST_OS=none qualification-pc99-admit >"$out/admit.log" 2>&1
path=$(awk '/^Qualification evidence:/{print $3}' "$out/admit.log")
test -n "$path"
export PC99_ADMIT_DISK="$path/agentos-pc99.raw"
make GUEST_OS=none qualification-pc99-admit-skip
make GUEST_OS=none qualification-pc99-survive
MGMT_RESULT="$out/paired" make GUEST_OS=none qualification-management-pc
make GUEST_OS=none qualification-management-pc-replay
MGMT_RESULT="$out/legacy" make GUEST_OS=none qualification-installed-pair
MGMT_RESULT="$out/management" make GUEST_OS=none qualification-management
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make gate QEMU_TEST_TIMEOUT=300
```

For a negative run, create an empty sparse regular file of 69206016
bytes in that new output directory. Use it as PC99_ADMIT_DISK with
a fresh MGMT_RESULT. Require [hash mismatch](wrong.json), Make exit 2
and no VM launch. Never change a pin to bypass a rejection. Use a new
scratch directory for each run. The automated writer is for disposable
QEMU files only. It takes no physical disk argument. The 66 MiB disk
has fixed GPT identifiers. Do not clone it onto real devices.

## Contract and coverage

The [root path](../../../../kernel/agentos-root-task/src/pc99_admit.h)
uses the existing COM1 capability. Only the opt-in signed PC99 survivor
composition accepts [the frame](../../../../kernel/agentos-root-task/include/contracts/pc99_admit.h).
After five PD starts, root issues a 64-bit TSC challenge. It polls for
AOS1 followed by the eight little-endian bytes before 2^33 elapsed
ticks. This is a correlation value, predictable and potentially repeated.
An authorized manager can permit this fixed pair once per boot. It
cannot select code, mint arbitrary capabilities or cancel the running
pair through that command. Access to the serial channel itself suffices
to authorize a launch. The dedicated management shell has full root
access and must be trusted. SSH authentication and key removal concern
that VM. Revoking login does not end existing sessions or stop workers.

The [dispatcher](../../../../xtask/src/bin/agentos-place.rs) checks all
members and rechecks the selected role and manager boot over pinned SSH.
See [inventory syntax](../arm-placement/). The PC request goes through
a single-use claim, FIFO and capture process. Terminal evidence requires
the same prompt, ordered grant, two additional starts, service and fault
checks, suspension and teardown. A failed or uncertain reply must be
reconciled by the operator. No automatic retry or failover. The Arm job
uses its separate counter and retirement protocol.

## Evidence chronology

* [Baseline](baseline/result.json) exercised the stock survivor.
  [Pilot](pilot/result.json) timed out after mismatch. The early reader
  waited for normal parking on refusal and the root return did not
  establish a safe stop. The corrected refusal path suspends root.
  [Retry](retry/result.json), [repeat](repeat/result.json) and
  [stock](stock/result.json) passed. Those early checks missed a possible
  setup failure bypass. [ssh1.gz](ssh1.gz) records a missing Rust trait
  import. [ssh2](ssh2/result.json) used the earlier direct disk.
* Root now checks the prefix before preparing either client. In the
  [setup failure](skip/) build, a forced error after creating the first
  client VSpace takes the normal continue path. The next prefix check
  stops with five starts before survivor VSpace setup. This specifically
  exercises a setup error, without exhausting real memory.
* [Fixed](fixed/), [repeat](verify/) and [fresh clone](clean/) produced
  identical PC disks. Each ran five q35 EPYC-Milan-v2 TCG boots with
  1 GiB, OVMF and no NIC. Each grant accepted exactly once despite a
  duplicate, with 32 survivor calls and the existing denial checks.
  Mismatch, wrong opcode, truncation and silence each refused. The lab
  sent a valid late frame and observed no worker progress for at least
  500 ms after each refusal. QMP quit ended each test. The separate
  [stock run](stockfinal/) passed including a corrupted manifest member.
  Its disk bytes differ from baseline. Debug line tables are included
  and no binary identity claim is made for stock.
* [Direct SSH](sshfinal/) used the corrected disk without PC installation.
  The subsequent paired tests used the actual EFI provisioner from
  boards/installer/install.c for both targets. They enrolled fresh files,
  checked full hashes and device/inode identity, removed each writer,
  booted the installed disks and rechecked them after use. These are
  QEMU readback observations. Power loss and physical persistence remain
  untested.

## Installed measurements

| Trial | PC launch to CLI reply | Arm progress | Arm restart observed | Paired test |
|---|---:|---:|---:|---:|
| [First](efi/) | 5,009,531 µs | 417 to 8351 | 1,667,623 µs | 103.04 s |
| [Repeat](installed/) | 4,704,758 µs | 279 to 8616 | 1,525,116 µs | 102.78 s |
| [Single command](combined/) | 4,700,316 µs | 641 to 11289 | 1,473,883 µs | 102.31 s |

The PC interval starts after target process creation and includes
firmware, boot, SSH inventory and processing. It measures neither
migration nor a service deadline. Restart time is a host observation
while the Arm management session stayed up. All three runs denied peer
credentials and host substitutions, stale membership, wrong role and
repeat submission. PC login was denied after removing the key.
Each pc.json, placement.json and node.jsonl records the live responses.
The first run predated the extra early PC hash check and standalone
inode replacement test. Both writers already verified staged input.
The repeat uses [the EFI harness](efi-source).

[Replay](all-three.gz) checks all three installations, the pins, PC prompt,
grant and retirement, Arm status counters and four-frame restart audit.
It challenges a swapped manager, refused grant, stale counter, altered
frame and reused frame. This depends on trustworthy archives. It cannot
detect wholesale replacement of all receipts by their author. It cannot
independently establish live process state, disk contents or SSH denial.
The [component suite](component.gz) passed 12 tests with 5 ignored.
See [prior placement](prior.gz), [stock installed pair](paired.json)
and [compact management](management.json) for separate regressions.

## Hardware entry

This pair uses Arm virt with a Cortex-A57 model and a virtual PC UART.
The HP has no established preboot COM1 path and the Pi 5 needs its own
firmware, console and device tests. Neither target has been qualified.
The [compact kit](../compact-media/) uses other bytes. Do not substitute
these files or run this writer on physical disks. Keep the physical
gate closed until software completion and a reviewed, approved device
operation with impact and recovery. Hardware evidence must include
independent management through boot and outages, device reset, DMA and
post-install isolation. Same-ISA migration needs another compatible host.
The two fixed jobs confer no arbitrary placement, cross-ISA migration,
consensus, GPU or cluster ownership guarantee. The separate tracing
cost and CM5 issues remain open.

## Single command and baseline checks

[Combined log](single.gz) exercised the Make entry point with
PC99_ADMIT_DISK, MGMT_RESULT and MGMT_WRITER unset. The reported
102.31 seconds covers the paired test only. The full command additionally
built and booted the diagnostic and setup failure images and exercised
the stock survivor. The initial two-run [replay](replay.gz) was extended
to the third installation. [Compact media](compact.gz) passed three
independent checks on the older PC99 and Pi kit. The compact preflight
explicitly reports cluster_installer false.

## Regression gate

Both clean clones passed `make gate QEMU_TEST_TIMEOUT=300` with
a 3600-second outer timeout. [Initial source](gate-source) ran on
logical CPUs 24–31 ([log](gate.gz), [network](gate-vnet/receipt.json)).
[Corrected source](final-source) ran on 16–23 ([log](final.gz),
[network](final-vnet/receipt.json)). These runs overlapped on a
shared machine. Each recorded 47 board PASS lines. The second clone
matches the submitted kernel, platform, services, management tools
and xtask/src. Subsequent changes cover management tests, Make
orchestration and documentation. The stock gate exercises neither
opt-in admission nor the new paired EFI install. Use the live tests
above for those claims. The [final host run](checkhost.gz) passed
including 682 focused tests, 171 ignored, after extending replay to
three installations. No hardware or performance qualification follows.

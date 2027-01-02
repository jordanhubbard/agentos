# Qualification runbook

For Arm receiver loss between intent and first resume, use [the cancellation drill](dec24/intent-cancel/README.md). Keep storage fenced if control of the paused receiver was interrupted.
See the [combined live migration and resource lab](dec24/live-fence/README.md) for the isolated QEMU topology, commands, interruption points and evidence restrictions.
For the default Arm reservations with a short first busy wait and subsequent storage polling, see the [deferred drain measurements and interruption tests](dec29/live-deferred-drain/README.md).
Use [paired resource and guest replay](dec24/live-sockets/README.md) to verify the two ownership barriers and enforce the live-series limits.
See the [source block scheduling experiments](dec24/source-period/README.md) for the 100 ms and 250 ms profiles and their retry coverage limits.
See [pending journal writes](dec24/held-write/README.md) to exercise busy export, verify the durable retry and replay deadline failures.
See [retained publication connections](dec24/stream/README.md) to challenge both workers on existing TLS streams and compare sector and grouped writes.
Use [the primary guest period experiment](dec24/guest-period/README.md) to compare 10 ms and 100 ms replenishment under the grouped workload.
Run `make qualification-check-live-net36` on the unpatched tree to test the archived QEMU fixtures and replay the three selected transfers offline.
See [sequential ARM process failures](volume.md#sequential-arm-process-failures) for custody transfer and interrupted spare recovery.
See [unannounced ARM controller failure](volume.md#unannounced-controller-failure) for randomized kills and missing quorum acknowledgments.
See [fenced ARM controller recovery](volume.md#fenced-arm-controller-recovery) for loss before or after a storage grant and refusal after dispatch intent.
See [active ARM writer revocation](volume.md#revoke-an-active-guest-storage-grant) for the quorum, NBD and guest failure matrix.
See [storage-side revocation](volume.md#exercise-storage-side-revocation) for the ARM guest and stale NBD writer gate.
See [the single-command guardian recovery series](volume.md#run-the-guardian-recovery-series) for a disposable end-to-end ARM recovery test.
See [witnessed controller loss](volume.md#recover-a-witnessed-controller-loss) for the single-use restart after the controller stops before dispatch.
See [stopped voter recovery](volume.md#reopen-a-stopped-voter-set) for the ARM volume park, restart and release audit.
See [revocable notifications](notifications.md) for the broker, direct role regression and QEMU collector failure matrix.
See [workload authority and watch revocation](roles.md) for scoped recovery and store restart.
See [custodian replacement](custody.md) for the Linux process-loss and damaged-media trials.
See [cold restart after supervisor loss](supervisor.md#cold-restart-after-supervisor-loss) for the two recovery commands and lost-reply case.
See [supervisor crash and capacity reconciliation](supervisor.md) for the Linux fault matrix.
See the [PC99 display trial](results.md#pc99-display-trial) and its
[implementation hashes](dec20/hp-source.sha256). Earlier receipts identify their own source variants.
Run `make test-trace-cpu-pair QEMU_TEST_TIMEOUT=300` for [the Arm virt CPU comparison](dec25/trace-core/README.md). Use `TRACE_CPU_ORDER=a76-first` to reverse the order. Exit status covers functional checks. Read `costs_pass` separately in report.json.
See [collector fault and trace costs](trace-batch.md#collector-fault-and-console-contention) for the fault test and 30-boot series.
See [serial stall reproduction](dec24/trace-uart/README.md#checks) for the bounded PL011 test and partial write receipt.
Run `cargo test --locked --offline -p xtask trace_series` for [paired timing and duplicate boot checks](dec24/trace-burst/README.md#verifier-changes).
See [release wait capture and replay](dec24/trace-wait/README.md#reproduce-the-queue-observations) for the private QEMU plugin, pinned inputs and three-boot replay command.
See [warm handoff with a running disk writer](writer.md) for additional storage and failure scenarios.
See [replacement capacity and application timing](standby.md#a-third-slot-for-staged-receiver-loss) for the two- and three-slot comparisons.
See [receiver scheduling](standby.md#receiver-scheduling-and-native-ipc) for the CPU profiles, native IPC load and `make qualification-receiver-series`.
See [controller replacement](controller.md) for the competing-claim and lost-permit trials.
See the [standby trials](standby.md) for quorum handoff timing and failure injection.
For ARM media, large initrd and per-guest diagnostic export, see [the lab procedure](arm-checkpoint.md).
For stopped per-guest import, private bundle handling and recovery, see [the v5 procedure](receiver.md).
For same-host execution without a board stream see [the isolated execution lab](execution.md).

For the seven-domain image start with [the portable kit](#pc99-survivor-and-portable-kit).
For the archived [revocation pair](#pc99-revocation-diagnostic) use the
[December 21 checksums](dec21/pair-WY3OjN.sha256). The earlier
[foundation checksums](dec20/pair-109xgP.sha256) apply only to the
[original pair](results.md#receiver-period-media). For Pi boot instructions
see [the physical gate](arm-checkpoint.md#physical-gate-still-blocked).

See [offline boot installation](#install-the-two-boot-environments-offline) for exact-capacity disk files.

For the proposed HP desktop and Raspberry Pi 5B, prepare both sets of build
dependencies, then run `make qualification-pair`. In the printed evidence
directory run `(cd diagnostics && sha256sum -c SHA256SUMS)`. Only this
subdirectory holds the three positive media together. Keep the separate
`pc99/` and `arm/` receipts, configuration and serial logs. Never deploy
the negative ISO. Both sets are boot diagnostics. Neither installs cluster
services. The [HP inventory](followup.md) identifies a Ryzen 3 5425U and
UEFI 2.70. No attached USB serial device was found. Generic PC99 uses no
VMX. The separate Intel VMX guest tests cannot qualify Ryzen virtualization.
GRUB keeps firmware text output enabled and adds COM1 when available.
The last firmware message precedes kernel entry. It cannot confirm root
startup. The root task writes port 0x3f8 and has no USB host or USB serial
driver. A USB adapter plugged into the HP is not a substitute for COM1.

### PC99 survivor and portable kit

Use the [December 21 board-checked kit](#full-hd-desktop-rehearsal) for
the current HP and Pi diagnostics. Older Pi partitions are refused
because they could jump on an incompatible board. Older PC99 and
ARM virt companions remain usable for their named host-only tests.
Rebuild both disks together if replacing an archived Pi image.

Use a Linux build host with the generic x86 seL4 SDK, the PC99 UEFI
tools below, the [ARM inputs](arm-checkpoint.md) and zstd. For a local
cross-toolchain extraction include its host directory containing arm64
libbfd and libopcodes in LD_LIBRARY_PATH. Run from a separate checkout.
The capacities below are decimal test file sizes. Both must be multiples
of 512. Confirm the actual geometry before making any physical write.

```sh
TMPDIR=/var/tmp PC99_BYTES=8000000000 PI5B_BYTES=16000000000 make qualification-boot-kit
```

Use the printed evidence directory. Require a successful result.json
and a completed boot-kit directory. Keep the top-level manifest digest
separately from any copy. The kit contains two .raw.zst files, provision.json,
virtboot.bin and SHA256SUMS. Copy only this directory for local rehearsal.
Do not distribute the kit as a release. U-Boot, the Raspberry Pi firmware
and the system images retain their respective licensing obligations.

```sh
export BOOT_KIT="$PWD/_build/evidence/boot-kit-RUN_ID/boot-kit"
sha256sum "$BOOT_KIT/SHA256SUMS"
TMPDIR=/var/tmp AOS_PC99_IPC=survive make qualification-rehearse
unset BOOT_KIT
```

Compare the first result with the retained manifest digest. BOOT_KIT
takes precedence over the three older paths. Rehearsal snapshots only
fixed regular files and checks both archive and disk digests, partition
layout, known FAT pins, the firmware pin and the QEMU observations.
The hashes detect corruption. Anyone able to rewrite both metadata and
files could replace them together. Use trusted sources. No command here
opens a block device for writing. Do not use incomplete, scratch, or
negative test files as boot media.

Use `make qualification-pc99-survive` for just the ISO and raw PC trial.
The USB boot signal is **64 alternating green and white bars**, eight
pixels each, across the first 512 pixels of the top 16 rows. On the
serial and port runs check survive-optical.serial and survive-port.serial.
Require a nonzero first and remaining CPU sample, total over 1000 µs,
and a final elapsed count below 2^32 ticks. No TSC frequency or physical
upper bound is assumed. An unresponsive client may leave root waiting.
The 60 s serial watchdog terminates that QEMU case. See the
[authority model](../TCB.md#pc99-survivor-and-cpu-pressure).

The full build also retains a pair directory for supervised QEMU use.
Set PAIR_INPUT to that directory, export AOS_PC99_IPC=survive and run
the [cluster trials](#two-supervised-emulator-nodes). Those trials
need the original pair with ARM virt files. The portable rehearsal
requires only the five files in the kit and the host tools.

### PC99 revocation diagnostic

Run `make qualification-pc99-revoke` for PC99 alone. To prepare both
diagnostics, start in a separate Linux checkout with the PC99, ARM and
quorum tools below. Use the paths printed by each command for a new run.
The capacities shown here describe test files. Measure physical media
before selecting capacities for any future write.

```sh
export TMPDIR=/var/tmp AOS_PC99_IPC=revoke
make qualification-pair
export PAIR_INPUT="$PWD/_build/evidence/pair-WY3OjN"
(cd "$PAIR_INPUT/diagnostics" && sha256sum -c SHA256SUMS)
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 make qualification-provision
out="$PWD/_build/evidence/provision-ipF8pF"
export BOOT_RECEIPT="$out/result.json" BOOT_DISKS="$out/boot-disks"
make qualification-rehearse
make qualification-cluster-nodes
make qualification-cluster-gateways
make qualification-cluster-guest
make qualification-cluster-guest-io
make qualification-cluster-guest-recover
```

For the transferred archives in this workspace set
`BOOT_DISKS="$out/compressed"` before rehearsal. The
[recorded receipt](dec21/provision-ipF8pF.json) binds the whole disks
including the generated GPT identifiers. A fresh provision needs its
own receipt. The cluster tests use the PC disk and ARM virt inputs or a
separately built managed ARM guest. They do not execute the Pi image.
Unset AOS_PC99_IPC when returning to the archived cluster pair.

Look for **32 alternating green and white bars** across the first 512
pixels of the top 16 rows. The narrower bars distinguish a successful
retry denial and unmapped write fault from the 16-bar service diagnostic.
Revoke-port uses a virtual IDE disk with debugcon. Revoke-usb uses
read-only USB storage without a UART or debugcon. Both use QEMU TCG
EPYC-Rome-v2. Only the former records a root trace. Revoke-optical uses
the max CPU and a UART. A missing pattern is inconclusive on hardware.

For each negative trial start with a disposable checkout. Apply one of
[retained slot](dec21/retain-slot.patch) or
[wrong address](dec21/wrong-address.patch) using `git apply`, then run
`make qualification-pc99-revoke`. Require a nonzero exit, a rejection
ending in retry or fault respectively in revoke-optical.serial, no boot
completion and a false marker in events.jsonl. Never deploy these images.

### PC99 service diagnostic

Use `make qualification-pc99-ipc` for the service ISO and raw disk.
For both boards use the following with the [ARM dependencies](arm-checkpoint.md)
and offline installer dependencies. Each successful run prints a private
evidence directory. Use that exact directory for the next step. Keep the
provision receipt independently of transported archives.

```sh
AOS_PC99_IPC=1 make qualification-pair
# Replace PAIR_ID with the printed suffix
export PAIR_INPUT="$PWD/_build/evidence/pair-PAIR_ID"
AOS_PC99_IPC=1 PC99_BYTES=8000000000 PI5B_BYTES=16000000000 make qualification-provision
# Replace PROVISION_ID with the printed suffix
out="$PWD/_build/evidence/provision-PROVISION_ID"
AOS_PC99_IPC=1 BOOT_RECEIPT="$out/result.json" BOOT_DISKS="$out/boot-disks" make qualification-rehearse
```

The December 20 service transport remains a historical test. Current
Pi deployment checks reject that partition. For a current local pair
use the [full HD kit](#full-hd-desktop-rehearsal) and its survivor profile.

The PC99 service pattern has **sixteen** alternating green and white
bars, each 32 pixels wide and 16 high. Eight bars indicate the older
five-domain test. Only the sixteen-bar pattern counts for service IPC.
Verify the trusted image digest before interpreting either display.
The physical precautions and recovery procedure below apply to both.
Use AOS_PC99_IPC=1 with qualification-hardware only if an independent
serial capture exists. A missing UART makes that check unavailable.

In QEMU inspect ipc-optical.serial for UART evidence, ipc-port.serial
for the debug port witness and ipc-usb.ppm for the display-only trial.
The client sends 32 groups of four requests. Valid lengths 1 through
32 must return unavailable. A zero version must return version error.
A zero length or nonzero reserved field must return range error.
Every response must have the expected message length, status and
zero returned byte count. Successful IPC does not supply random bytes.

To exercise a bad report in a disposable checkout, change
`seL4_SetMR(0, n)` to `seL4_SetMR(0, n + 1)` in
[the client](../../tests/platform/pc99_ipc.c) and rerun
`make qualification-pc99-ipc`. Require failure, a rejected report,
no boot completion and no display signal. Keep that run segregated.
For a separate trial, leave the client unchanged and replace the
absent-device status with AOS_ENTROPY_ERR_RANGE inside entropy_h_get
in services/entropy-service/entropy_svc.c. Require the same refusal.
Restore the original source before rebuilding the positive image.
The ordinary service suite also checks refusal of a damaged signed
bundle. Never use a negative image as installation media.

To test the difference between GrantReply and Grant on this endpoint,
apply one of the following patches with `git apply` in each of three
separate disposable checkouts. Run `make qualification-pc99-ipc` once
in each. These are instrumented tests. Do not install the outputs.

|Patch|Required observation|
|---|---|
|[narrow](dec20/pc99-narrow.txt)|The client attaches its entropy endpoint. The server sees its normal nonzero caller badge and an empty extra badge word. All 128 requests pass.|
|[broad](dec20/pc99-broad.txt)|Adding Grant triggers the extra badge check. The service rejects the request and the suite must fail with a rejected report and absent marker.|
|[unwrap](dec20/pc99-unwrap.txt)|With Grant enabled, require equality of the extra and caller badges on every request. Expect a pass.|

For the same endpoint, seL4 can unwrap the badge without inserting a
capability in a destination slot. See `doNormalTransfer` and
`transferCaps` in vendor/sel4/src/kernel/thread.c. The test reads and
clears the server IPC buffer's first extra badge word on each call.
It establishes this specific behavior only. It does not test arbitrary
capability transfer or prove confinement of every PD.

### PC99 display check

Use `make qualification-media` for x86 alone. The diagnostic menu loads
video support and requests 1024×768×32 with automatic fallback **after**
loading the Multiboot2 modules. The seL4 kernel copies a packed 22-byte
descriptor into extra BootInfo (see vendor/sel4/src/arch/x86/kernel/boot.c
and boot_sys.c). The media build opts in through AGENTOS_PC99_MARKER.
Only root writes the pattern. It requires one aligned 32-bit direct color
aperture backed by device untyped memory. See
[parser limits](../../kernel/agentos-root-task/src/pc99_marker.h).
Only the green and white pattern in the top left counts. Expect eight
alternating bars starting with green, each 64 pixels wide by 16 high.

For a future authorized HP trial, verify the raw image digest, use a
dedicated removable device and one-time UEFI boot, disconnect networking
and record continuous video from a cold start. Retain the image digest
and the time from firmware handoff to the full pattern. On a blank or
partial display record an inconclusive result. Leave internal storage
and firmware settings alone. Power off, remove the diagnostic medium
and boot the original OS to recover. The pattern only signals root reaching
the fault wait path. It cannot attest the boot chain, prove continuing
service health or replace serial fault capture. Firmware and the development
signing key remain trusted. No physical write or reboot is part of the suite.

One QEMU path uses EPYC-Rome-v2 TCG with no UART and a
one-port debug sink at 0x3f8. Require root entry, signed bundle, all five
domains and fault wait. TCG reports unsupported CPU features in
`pc99/amd-port.log`. This exercises the generic image on an emulated AMD
CPU and does not detect a physical console. A separate AMD USB trial
removes the debug sink too. The harness polls the QMP display and checks
the full pattern again after two seconds. The no-VGA trial checks serial
fallback. The negative ISO requires both digest refusal and no pattern.
No physical disk writes, firmware changes or network attachment are authorized by this test.

Use an unprivileged account on an isolated Linux builder, a fresh short
checkout path, a private local temp directory and a free loopback port
range. Use independent checkouts for concurrent suites. Board artifacts
and generated files are shared within one checkout. Serialize guest login
tests that use TCP 12223 on loopback. The vnet-dual-buildroot test uses
CC only and disables host forwarding. Check for an existing listener before
running SSH suites and let its owner finish. A
Make-level SSH port override does not change every profile. Do not point this at
an existing cluster, real disk, corporate network or production images.
The default CC credential and signing key are for development.

## Inputs and suites

Start with the [build prerequisites](../../README.md). The media test
also needs x86 GRUB EFI modules, grub-mkstandalone, mtools,
sgdisk, xorriso, Ubuntu's OVMF 4M split images and QEMU x86. Handoff uses
Linux, QEMU 10.2 AArch64 and x86 (with slirp), virt-10.2 and Unix sockets.
Cluster additionally needs openssl, etcd and etcdctl v3.5 in PATH. No
system daemon or elevated privilege is required. The lab used locally
extracted Ubuntu packages for mtools and etcd. In a fresh scratch directory
with apt indexes this can be prepared without installing services.

```sh
mkdir -p "$HOME/.cache/agentos/lab-bin"
(
  cd "$HOME/.cache/agentos/lab-bin" || exit 1
  apt-get download etcd-server etcd-client mtools
  for deb in ./*.deb; do dpkg-deb -x "$deb" . || exit 1; done
)
export PATH="$HOME/.cache/agentos/lab-bin/usr/bin:$PATH"
```

In a clean checkout use the following commands. The release archive supplies
all four boards. Do not reuse an existing SDK directory for a different pin.

```sh
git submodule update --init
unset SEL4_SDK SEL4_SDK_VERSION
make sdk
make sdk-check sdk-vendor-check
make gate-aarch64 GUEST_OS=none QEMU_TEST_TIMEOUT=300
sha256sum _build/qemu_virt_aarch64/agentos.img
make qualification-fast
make qualification-media
make qualification-handoff
make qualification-cluster
make qualification-failures
```

For a byte-for-byte comparison run the following in **each of two fresh
checkouts** at the same revision with the same toolchain and SDK contents.
Compare the digests and the serial acceptance results. The path option only
affects the root and PD C compilation. Do not change it in an incremental
tree. This comparison is for the default no-guest AArch64 image only.

```sh
make gate-aarch64 BOARD=qemu_virt_aarch64 GUEST_OS=none AGENTOS_REMAP_PATHS=1 QEMU_TEST_TIMEOUT=300
sha256sum _build/qemu_virt_aarch64/agentos.img
```

Each `cargo xtask qualify` run prints a private directory under
`_build/evidence`. Inspect `result.json`, `events.jsonl`, command logs and
serial or console files. A nonzero exit, missing final JSON, skipped
requirement, known fault outside the expected probe or incompatible
composition bars a claim. Do not use only the last console line. Legacy
xtask scenarios also leave evidence under `_build/tmp`. Keep raw files
private. They contain guest output, host paths, command lines, memory
addresses and identifiers. Review before sharing, hash on export and keep
in immutable storage under the site's retention policy. There is no automatic
retention or encryption. Copy evidence out before cleaning build products.

|Entry|Execution and scope|
|---|---|
|`make qualification-fast`|Host suite, 30 paired producer timings and Rust qualification tests.|
|`make qualification-integration`|Sequential gate, log tests, ten native isolation probes, guest logins, media, handoff, quorum and failure scenarios. Check the nested logs for optional skips.|
|`make qualification-media`|Build, package and boot three firmware paths, require controlled QMP exit and verify a refused tampered ISO.|
|`make qualification-failures`|Interrupt a transfer after bytes move, sever the gateway, kill the promoted board and cold boot, then force ENOSPC on the fence receipt. Each case has its own result.|
|`make qualification-cluster`|Three local mTLS etcd members, automatic ports, leader death, loss of majority, CAS denials, placement by reserved RAM and handoff with TCP verification.|
|`make qualification-hardware`|Offline operator capture review. Missing inputs fail. No provisioning, reset or automatic hardware attestation.|
|`make qualification-soak`|24 h of repeated native/Linux and transfer cycles. Provision space and run on dedicated equipment. A pass alone would still lack upgrade, leakage and physical stress evidence.|
|`make qualification-check-soak`|[Replay](dec21/soak-reader/README.md) the retained mixed and handoff evidence against an independently specified clean revision. Include [the matching private SSH sessions](dec24/soak/README.md#replay). Incomplete runs exit nonzero.|

Use `make test-child-spawn test-native-rust test-native-network-isolation`,
`make test-log-rings test-log-isolation test-operator-isolation` and
`make test-block-isolation test-serial-isolation` to localize regressions.
All suites require a single Make job. A skipped RISC-V proof needs an
explicit rerun with the four-board SDK. Individual raw tests use
`QEMU_TEST_TIMEOUT=300`. Acquisition and compilation take additional time.

The mixed native/Casper probe is slow under TCG. Use an unused loopback
port and allow for provisioning and SSH probes after boot.

```sh
make test-native-with-guest QEMU_TEST_TIMEOUT=1200 QEMU_TEST_SSH_PORT=12744
```

It requires real SSH operations and three interleaved network responses.
The Ubuntu Live profile supplies a Casper overlay and requests
`systemd.unit=emergency.target`. This is a traffic fixture. Do not use
it to attest an ordinary unmodified multi-user Ubuntu boot.

## Firmware and guest probes

The two useful media outputs are `agentos-pc99.iso` and
`agentos-pc99.raw`. Run `sha256sum -c SHA256SUMS` in their output directory.
They are development diagnostics. Never deploy the negative fixture.
The ISO exposes a 16 MiB EFI image through GPT and El Torito. Both
the optical and raw disk paths use standalone GRUB. These diagnostic
images have fixed GPT identifiers and FAT serials. Never attach two
clones to a machine as distinct data volumes. Provision unique storage
identities separately before any production deployment. The removable
media are for boot testing only. Offline installation creates a new
66 MiB regular file with GPT, a 64 MiB FAT ESP and standalone
`EFI/BOOT/BOOTX64.EFI` embedding GRUB configuration, seL4 and the root
module. No device argument, NVRAM change, mount or system disk is needed.
The GPT image boots independently of the ISO. This is the five-domain
PC99 composition. It provides no persistent user filesystem, network setup,
guest hosting or in-place disk installer. Do not use the old
`boards/intel-nuc/flash-usb.sh` single-image flow.

To inspect an already created image on a new emulator without a host disk,
from the run directory use the command below. The automatic harness also
runs with QMP and verifies termination. The manual command ends at its
host timeout, which is not a qualification result.

```sh
timeout -k 5s 120s qemu-system-x86_64 -machine q35,accel=tcg -cpu max -m 2G \
  -display none -monitor none -serial stdio -no-reboot -nic none \
  -drive if=pflash,format=raw,readonly=on,file=/usr/share/OVMF/OVMF_CODE_4M.fd \
  -drive if=pflash,format=raw,snapshot=on,file=/usr/share/OVMF/OVMF_VARS_4M.fd \
  -drive if=ide,format=raw,snapshot=on,file=agentos-pc99.raw
```

The VMX path requires Linux Intel nested KVM with EPT and access to
`/dev/kvm`. It uses different guest firmware. Reproduce the tested OVMF
pin from the Ubuntu snapshot in an empty directory. Verify the archive
before extraction.

```sh
lab=$(mktemp -d)
curl -fL --max-time 120 -o "$lab/ovmf.deb" https://snapshot.ubuntu.com/ubuntu/20260926T000000Z/pool/main/e/edk2/ovmf_2024.02-2ubuntu0.9_all.deb
echo "a094c13d06f2740691ff57d108dff32aa087179363ddb0de42d463b4f7f9bc13  $lab/ovmf.deb" | sha256sum -c - && dpkg-deb -x "$lab/ovmf.deb" "$lab"
export X86_FIRMWARE_IMAGE="$lab/usr/share/ovmf/OVMF.fd"
export X86_FIRMWARE_SHA256=101afad5f520753224b60b9555df60add435cf50c7a82b781d7d7d8c60db7eb5
make gate-x86_64-vtx
make gate-x86_64-firmware-reset
make qualification-nixos QEMU_TEST_TIMEOUT=210
```

Run `make qualification-rocky-deny QEMU_TEST_TIMEOUT=60` for the missing-POPCNT test. Require zero firmware reads and CPU refusal. See [Intel distribution results](rocky.md).
Use `make qualification-rocky QEMU_TEST_TIMEOUT=300` and
`make qualification-nixos-pci QEMU_TEST_TIMEOUT=260` for restricted PCI
media probes. Never attach a physical disk. The Rocky test selects the
installer shell through tmux and assigns a guest-only address.
For sequential direct reads, RAM hashes, uptime and pings after the NixOS
probe use `make qualification-nixos-load` (60 s) or
`make qualification-nixos-hour` (3600 s). These set their own deadline
including 360 s for boot and final reply. Keep the console, load.jsonl,
events.jsonl, guest.log and result.json private. See
[ARM and checkpoint results](arm-checkpoint.md) for the initrd control. Cache
verified ISOs in `~/.cache/agentos/isos` under their original filenames.
For the separate Linux test initrd on Ubuntu 26.04 use the same environment.

```sh
(cd "$lab" && apt-get download linux-image-7.0.0-30-generic=7.0.0-30.30 && dpkg-deb -x linux-image-7*.deb .)
make x86-userspace-initramfs
make gate-x86_64-userspace QEMU_TEST_TIMEOUT=230 \
  X86_BOOT_KERNEL="$lab/boot/vmlinuz-7.0.0-30-generic" \
  X86_BOOT_KERNEL_SHA256=0ad39b13e289e1a5cf806d14541ac8f221eefe849017f5915e0846917ed67785 \
  X86_BOOT_INITRD="$PWD/_build/x86-userspace/initrd.bin" \
  X86_BOOT_INITRD_SHA256=43f3b0bb3e26a1e45438c421d8fecfa3a1cf613138fef7b3a5132420357f0bd4
```

## Recovery and physical hold points

A normal run reaps its VMs. On failure retain the directory, inspect
`events.jsonl` for the last transition and inspect process identity and
arguments before intervening. Never kill by program name. A lost reply is
ambiguous. Do not resume a candidate while another process may own state.
By default guest state disappears with scratch. For opt-in recovery
across lab teardown follow the [ARM volume procedure](volume.md) and
preserve the latest successful receipt independently of the volume.
Confirm all run-specific processes are gone before starting a fresh run. Temporary keys and quorum data are
discarded on normal cleanup. After an abrupt controller failure inspect
the private scratch path for residual keys, retire that identity and
preserve failure evidence. The prototype cannot recover a quorum in place.

Before physical use record the model, serial, boot mode, trusted image
hash, console access, backup, exact one-time selection operation, device
identities and potential outage. Disconnect production storage and networks
where authorized, verify recovery boot and obtain separate approval for
any device write or firmware change. No disk write plan can be approved
until a device is identified. First request a one-time removable or
virtual-media boot with COM1 115200 8N1 capture, no firmware changes. Abort
on missing isolation, signature failure, missing domains, unexpected device
ownership or watchdog expiry. Remove test media, restore known-good boot
selection, verify baseline and archive the transcript. Review with
`PC99_ASSET=inventory-id PC99_CAPTURE=/path/to/cold-boot.log make qualification-hardware`.
Independently establish asset, cold boot, timing and shutdown. Never treat
a submitted text file as proof of origin. No board is approved for DMA
until remapping, ownership and reset probes pass.

For the future distributed path, isolate the failed host and revoke its
storage and network epoch first. Establish quorum and compare the last
committed ID against independent fence receipts. Hold both sides on
disagreement. After a confirmed fence, restore the last durable snapshot
under a new epoch, then verify the filesystem, checksums, clock and route.
Use the same procedure for failed upgrades. Never restore an old owner
record with a backup. This procedure is a design requirement. It cannot
be exercised by the local board harness.

### Disk and ownership fault matrix

For the [live resource lab](dec27/validation-release/), inspect both
validation/2 and release/2. A ready proposal plus a missing release
requires continued isolation. If the arbiter dies before validator
retirement, keep both workloads stopped. Verify the stale validator
cannot write or delete, compare the original decision revision and
confirm quarantine in release/2. Check owner, start/2, both grant
records, the two service counters and local disk identities before
considering a separately fenced replacement. Never erase a decision
or synthesize a ready release after an uncertain transaction.
The lab injects arbiter VM death with a surviving host. Loss of the
host or quorum requires independent fencing before recovery.

In the live replica lab, treat a transport timeout as an ambiguous
write. The [stalled-provider tests](dec26/replica-stall/) cover a
remote change after the local error. A free gate permits inspection.
It cannot prove that the remote request stopped. The
[lost reply test](dec27/replica-lost-ack/) kills the local writer after
the remote file changed. Even a surviving provider with an open client
must refuse reads, flushes and later writes while the marker exists.

1. Keep both workloads paused and withhold storage and network grants.
   Check the provider log for the affected offset and preserve
   `replica.pending`, the owner record and both histories.
2. Fence and stop both providers and the remote service before reading
   either backing file for recovery. Verify process exit and independent
   revocation receipts. Hold on disagreement or missing evidence.
3. Use a fresh private root and an independently verified committed
   snapshot under a new epoch. Never delete the marker to resume the
   old export or retry a write based solely on its error response.
   The disposable lab does not automate snapshot selection or regrant.

After installing the handoff and cluster dependencies above, use a
private checkout with no other board build active. Leave
`AOS_KEEP_CHECKPOINT` unset unless retaining guest memory is intentional.

```sh
make qualification-checkpoint
make qualification-checkpoint-idle
make qualification-checkpoint-abort
make qualification-checkpoint-quorum
make qualification-checkpoint-loss
```

Inspect each result and events file with the [ordered observations and
limitations](followup.md). Only the last two require etcd. The loss test
succeeds when both writers are dead and the stale owner is refused. It
deliberately leaves the record on the dead target until disposal. Never
reuse that record for recovery. The tests create fresh private volumes,
Unix sockets and QEMU processes. A failure is a reason to preserve the
directory and inspect the last confirmed epoch before retrying in a new
directory. No physical host or disk is a valid argument.

### Recover a transferred guest after a writer crash

Use the same private Buildroot and local quorum environment as the
[writer tests](writer.md). Serialize these commands per checkout.

```sh
unset AOS_KEEP_CHECKPOINT GUEST_EXPORT_TEST GUEST_IMPORT_TEST GUEST_EXECUTE_TEST
cargo test -p xtask
make test-host
make qualification-checkpoint-warm-writes
make qualification-checkpoint-warm-writes-loss
make qualification-checkpoint-warm-writes-recovery
make qualification-checkpoint-recovery
```

The second QEMU trial loses the committed target while paused. It must
leave zero running writers. The third kills the independently activated
target with the workload running, then cold boots from the checked
destination volume. The last trial exercises the earlier board transfer.
Inspect `result.json`, `active.console`, `cold-readback.console`,
`recovered.console` and `events.jsonl` for the active writer trial.
Require the source fence, target activation, acknowledged prefix, target
process exit, rejection of stale recovery, epoch 3 readback and release.

On a mismatch keep the evidence private. Never boot the source volume
as a fallback. Verify process exits and inspect the last successful
transaction before starting a fresh experiment. The temporary quorum
and media disappear with the lab. This cannot recover a production host
or survive loss of the controller and its private directory.

### Additional duration and fault tests

Use the firmware and read-only ISO setup above. Run
`make qualification-rocky-load` for 60 seconds after the installer starts
or `make qualification-rocky-hour` for 3600 seconds. Each duration starts
after the normal stage-two console proof. Failure leaves the console and
any completed samples under the printed evidence directory.

Run the following with the same dependencies as `make qualification-cluster`.
Start each scenario in a separate clean build directory or run sequentially.

```sh
make qualification-cluster-cooldown
make qualification-cluster-restart
```

The cooldown suite intentionally waits over five minutes. The restart
suite kills only its own disposable etcd processes. A previous election
has already removed one member. All three restart from the same private
data directories. The owner is never inferred from lease expiry. When
the store is unavailable keep new admissions stopped. After an uncertain
commit, leave both copies offline until the quorum, audit and independent
writer fence agree. There is no automatic recovery from a lost private
store. See [cluster evidence](results.md#ownership-and-persistence).

### Candidate image rollback

Use two private checkouts with matching SDK, build inputs and trusted
source. Keep the previous checkout read-only during the campaign.
`AOS_PRIOR_ROOT` must identify the previous checkout root. In that tree
at 61dedae5a0, run `make test-vnet-two-guest QEMU_TEST_TIMEOUT=300`.
Review its receipt and preserve the image and loader hashes. From the
candidate checkout use the verified pair.

```sh
export AOS_PRIOR_ROOT=/absolute/path/to/previous
prior="$AOS_PRIOR_ROOT/_build/qemu_virt_aarch64"
export AOS_PRIOR_IMAGE_SHA256=$(sha256sum "$prior/agentos.img" | cut -d' ' -f1)
export AOS_PRIOR_LOADER_SHA256=$(sha256sum "$prior/loader.elf" | cut -d' ' -f1)
timeout -k 30 4000 make qualification-vnet-rollback QEMU_TEST_TIMEOUT=300
```

The hash checks detect accidental substitution under a trusted runner.
They do not authenticate the checkout. Each switch kills and reaps the
previous QEMU instance, replays the same durable VNET configuration,
starts two fresh Buildroot guests and checks services and routing.
Only the OS image and loader alternate. The host controller and state
format stay fixed. No guest RAM survives. Inspect switches.jsonl and
guest-console.log in the vnet-two-guest directory on failure. Keep the
last known good pair together and stop on generation mismatch.

## Install the two boot environments offline

Use this step for the HP UEFI boot disk and Pi 5B firmware disk. The
[installer](../../xtask/src/qualification/provision.rs) writes two new
regular files in a private evidence directory. It takes no destination
device argument. Both systems still run the diagnostic compositions
described above. There is no writable cluster store or membership
service on these disks.

Build on Linux using the paired dependencies above, plus sgdisk,
sfdisk, fsck.fat, zstd and sha256sum. Keep the entire pair directory including
`arm/virtboot.bin`. Use the path printed by `make qualification-pair`.
The example sizes are decimal byte counts for emulation. For a future
physical trial, use exact measured capacities with 512-byte logical
sectors. A nominal GB label cannot establish capacity. Accepted sizes
are 66 MiB through 128 GiB for PC99 and 96 MiB through 128 GiB for Pi,
in 512-byte increments. Allow space for both full images if copying to
storage without sparse file support.

```sh
export AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
make qualification-pair
# Example using the existing checked pair in this workspace
export PAIR_INPUT="$PWD/_build/evidence/desktop-kit-XD1SPa/pair"
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 make qualification-provision
```

The new run prints a different path. Require `passed=true` in its
result.json. In its `boot-disks` directory run `sha256sum -c SHA256SUMS`
and `sha256sum -c SHA256SUMS.zst-files`. Both raw disks and both
Zstandard archives are published together after the decoder reproduces
each raw disk's size and digest. Allow local TMPDIR space for one
extra sparse disk. Preserve result.json separately from the transport
as the trusted record of the provisioned bytes.
Use the checksums from that run. The installer creates fresh GPT GUIDs
each time. Pi retains its MBR ID and both FAT serials are fixed. Never
use them as node identities. The remaining disk space is unallocated.
A padded copy of the original PC99 disk has an invalid backup GPT.

The [current pair](dec21/pi-board/diagnostic.sha256) includes the Pi
board guard. PC99 profiles have distinct raw and FAT pins. Service media
requires AOS_PC99_IPC=1 at installation. Set the same flag at readback
and rehearsal to reject a foundation image. The virt firmware pin and expected
Pi payload digest are in provision.rs. On a mismatch keep the failed
run and verify the full input build before considering a pin change.
A checksum supplied by the input directory cannot authorize new code.
On interruption, discard the unpublished `incomplete` directory only
after preserving evidence. Restart in a fresh run. Never boot the
intermediate files. No firmware or existing disk is modified by this
workflow. A physical write would require identifying the exact device,
recording its recovery plan and obtaining separate approval.

For a fresh provisioning run, change to its new boot-disks directory
and run both SHA256SUMS checks described above. For a transported kit
use the [manifest and export procedure](#export-the-two-verified-diagnostic-disks).

See the [installation evidence](results.md#receiver-period-media)
before selecting a disk. An 8 GB image may exceed the available space
on media sold as 8 GB. These examples do not establish device support.

## Check transported media and returned captures

Use `make qualification-readback` on a local regular file. Supply a
trusted raw digest and capacity from the original provisioning run
independently of the returned file. A checksum computed from the returned
file itself would miss changes outside the boot volume. The following
example uses the reviewed [receipt](dec21/pi-board/kit-provision.json) for
the two example archives. Each invocation checks one board.

```sh
export AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
bundle="$PWD/_build/evidence/desktop-kit-XD1SPa/boot-kit"
receipt=docs/qualification/dec21/pi-board/kit-provision.json
for board in pc99 pi5b; do
  READBACK_BOARD="$board" \
  READBACK_FILE="$bundle/agentos-$board.raw.zst" \
  READBACK_BYTES="$(jq -er ".evidence.$board.bytes" "$receipt")" \
  READBACK_SHA256="$(jq -er ".evidence.$board.sha256" "$receipt")" \
  make qualification-readback || exit 1
done
```

For an offline capture, substitute a complete raw file without the
`.zst` suffix. Never pass a device node. Use private local scratch
space up to the declared disk size. The decoder limits the window to
128 MiB and accepts archives up to disk length plus 1 MiB. It checks
for excess output and creates a sparse temporary snapshot. A mismatch
requires preserving the original, checking the selected receipt and
reacquiring the capture before use. Do not repair the evidence.

Inspect result.json, the whole-disk hash, layout and FAT logs and, for
PC99, check-gpt.log. The tool retains an extracted boot partition after
the whole-disk check. Protect the run directory. The test relies on a
trusted host and a stable local file. It cannot attest the capture
device or establish successful firmware handoff.

## Rehearse a transported pair

On Linux with the provisioning dependencies, QEMU for x86 and ARM,
OVMF and a short private scratch path, use an independent copy of the
successful provisioning receipt. For the [tested pair](results.md#pi-board-selection-and-refreshed-diagnostic-disks)
in this workspace run

```sh
export AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
unset BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT
TMPDIR=/var/tmp \
PAIR_INPUT="$PWD/_build/evidence/desktop-kit-XD1SPa/pair" \
BOOT_DISKS="$PWD/_build/evidence/desktop-kit-XD1SPa/boot-kit" \
BOOT_RECEIPT="$PWD/docs/qualification/dec21/pi-board/kit-provision.json" \
timeout -k 15 360 make qualification-rehearse
```

For a fresh build substitute the pair directory, the new provision
run's `boot-disks` and its separately retained `result.json`. Both
snapshots coexist. Allow space for the sum of the raw sizes plus
extracted FAT partitions. Increase the outer timeout for larger media.
Only the decoded contents are compared to the trusted receipt. Use
the archive checksums above for byte-identical compressed transport.

Check for two verified disks and the reader firmware digest before
the first emulator launch in events.jsonl. Inspect desktop-usb.ppm,
desktop-port.serial and pi-reader.log. A pass requires all three QMP
exits, no remaining children and scratch removal. The serial path uses
an emulated UART absent from the HP test profile. ARM virt must refuse
the Pi image and then read it on command. No Pi code should run.
If the receipt, either disk or the reader fails verification, retain
the failed run and reacquire the affected input from its trusted source.
Never replace the receipt with one computed from the suspect copy.

## Linux lab cleanup

Use a short, private local temporary path with sufficient space. Long
prefixes can overflow the QMP Unix socket address. With the same SDK,
guest inputs, QEMU and etcd as the cluster lab, run these separately.

```
export TMPDIR=/var/tmp
timeout -k 20 540 make qualification-cleanup
timeout -k 20 540 make qualification-cluster
timeout -k 20 540 make qualification-cluster-restart
timeout -k 20 540 make qualification-cluster-roles
timeout -k 20 540 make qualification-cluster-notifications
timeout -k 20 540 make qualification-custody-notifications
# Expect nonzero status and "expected live or loss" in result.json
timeout -k 20 300 make qualification-custody-notifications AOS_NOTIFY_MODE=invalid
```

On Linux the cluster and checkpoint suites, notification failover,
handoff, interrupted, recovery, partition and storage use
[an independent subreaper](../../xtask/src/qualification/cleanup.rs).
The launcher starts it in another process group. Its worker inherits
a private TMPDIR. The guardian checks for launcher loss every 25 ms,
stops the worker on loss and waits for it. For up to 15 seconds after
worker exit it reaps adopted children, killing only confirmed children.
It requires ECHILD and matching filesystem and inode numbers before
removing scratch. Unexpected orphans fail an otherwise successful run.
The fault exercise requires Linux pidfds and procfs. Its 25 s cleanup
limit measures time to observation, including polling. The launcher
is also a subreaper. It creates scratch and holds the directory open.
The guardian must be able to open its parent's descriptor via procfs.
If a signal kills the guardian, the surviving launcher waits for it,
drains adopted children and verifies the directory before removal.
The [guardian loss test](guardian-loss.md) requires a failed inner
run with guardian_lost set, even if the scenario returned success.

Use the printed evidence directory. Treat scenario.json as provisional.
Check result.json and cleanup.json for the protected run, including each
interrupted run named by the outer cleanup test. Require zero remaining
children and scratch_removed. Preserve events, logs, serial and checkpoint
evidence privately. Data written explicitly under evidence survives.
Removal does not guarantee secure erasure.

If both supervisors die, the host restarts or a cleanup receipt is absent,
quarantine the run and treat credentials as exposed. Use guardian.json
only as an investigative hint. Confirm process identity, descendants,
open files and directory ownership independently before retiring keys
or removing scratch. Never signal a saved PID or remove a recorded path
on the strength of that file alone. A hung kernel wait can exceed the
deadline. A timeout, process death or local cleanup cannot authorize
failover or establish remote fencing. The outer disposable test runner,
other suites and non-Linux hosts lack this guarantee.

## Rehearse the ARM v7 transfer with a revocable source

Follow the [fenced move procedure](volume.md#arm-v7-fenced-move).
Use a fresh private lab for each command. Keep the reported evidence
directory on failure. Do not manually resume either board or retry
a grant against the old socket. Require guardian cleanup before
recreating the lab. This scenario has no persistent restart authority.

For [destination faults](volume.md#destination-provider-and-fault-cuts)
check provider-destination.log alongside events.jsonl. On success,
qemu-write-denied should occur in source-revoked, target-early,
target-revoked order. Require destination-readback at early, committed,
granted and final. Match the final disk hash to execution.written_sha256
and the first and total indices to records.source and records.target
in result.json. No manual writer publication or recovery from this
temporary store is supported.

For an invalid ARM v7 cut inspect the private events.jsonl for
export-refusal before any source teardown. The current writer test
retries block-busy after resuming the source. A zero validity flag
with any other reason denies the cut. The existing FP-context and
virtual timer refusals use their separate retry status. An unknown
combination, ABI mismatch or unrecognized interrupt profile must
abort. Never copy a rejected diagnostic page into the receiver.
See [busy disk injection](volume.md#exercise-a-busy-arm-source).

## Two supervised emulator nodes

Use Linux with the quorum dependencies in [roles](roles.md), OpenSSL,
OVMF, both QEMU system emulators and the reviewed IPC pair. Start from
the repository root. The lab uses loopback and private Unix sockets.
It kills only processes it starts. No physical disk is opened.

```sh
PAIR_INPUT="$PWD/_build/evidence/pair-RQ8QH6" TMPDIR=/var/tmp \
  timeout -k 15 420 make qualification-cluster-nodes
```

To build current service inputs export `AOS_PC99_IPC=1` for both
`make qualification-pair` and node trials. Leave it unset for pair-RQ8QH6.
Use the printed directory as PAIR_INPUT. Check the raw PC99 disk and
native ARM loader and image against the [reviewed pins](../../xtask/src/qualification/quorum/membership.rs)
and [IPC disk pin](../../xtask/src/qualification/provision.rs). An ARM
build with different bytes needs provenance review before changing the
pin. Do not bypass the snapshot check. The Pi FAT payload cannot boot
on virt. This test uses the pair's native ARM files.

Inspect result.json, events.jsonl, per-boot serial captures, txn-*.in,
pc-minority.stderr and the command logs. Require six role denials, a
new leader and term, a minority timeout, two confirmed pauses and five
command denials. Check the guardian cleanup counters. If interrupted,
retain the evidence and start a new lab. Membership expires with the
private store. See [the authority model](roles.md#membership-across-pc99-and-arm-virt-restarts).

## Exercise gateway failures

Use the same reviewed inputs as the supervised emulator nodes. Require
Linux Landlock ABI 6 and seccomp on a little-endian x86_64 or AArch64
host. The tested layout has etcdctl linked against system libraries.
Run from the repository root.

```sh
PAIR_INPUT="$PWD/_build/evidence/pair-RQ8QH6" TMPDIR=/var/tmp \
  timeout -k 15 420 make qualification-cluster-gateways
```

Inspect the [role and fault contract](roles.md#confined-per-board-gateways).
Require four gateway readiness events, two missing pause receipts,
both survivor checks, two successful replacements and four retirement
records. Match each killed process's local pause log to its original
incarnation. Verify the leaked first-generation credentials cannot
write the public replacement token or read its permit. No guest disks,
physical network or shared quorum should be supplied. Preserve the
whole receipt on failure. Start another disposable run only after the
guardian reports no remaining children and removal of scratch data.

## Place a managed ARM guest

Follow the [gateway prerequisites](#exercise-gateway-failures) and
install the AArch64 seL4 toolchain and Buildroot inputs for
`make build TARGET_ARCH=aarch64 GUEST_OS=buildroot GUEST_MANAGED_BOOT=1`.
Use an isolated checkout. This scenario rebuilds the ARM board
and snapshots the loader and image twice using the first build's
digests. PAIR_INPUT supplies only the pinned PC99 IPC disk.

```sh
PAIR_INPUT="$PWD/_build/evidence/pair-RQ8QH6" TMPDIR=/var/tmp \
  timeout -k 15 600 make qualification-cluster-guest
```

Inspect managed.log and events.jsonl for the image hashes and
transactions. For each arm-N-race pair require one SUCCESS and one
FAILURE. Match the winning job ID to job-arm-N.jsonl and release.
The first guest must produce a creation witness and die with its board
after its gateway disappears. For the replacement check both guest
witnesses, the suspended and resuming lifecycle markers and private
page and queue teardown in gw-arm-2/native.serial. Check that a stale
permit was refused and late cancellation and busy reservations failed.
A missing response cannot authorize a retry. This disposable test
requires local process exit before slot release. It supplies no
authority to restart a production workload.

### Exercise managed storage and networking

Use the same isolated checkout and pair as above. Allow two additional
64 MiB private disk files in scratch. Do not attach physical disks.

```sh
export PAIR_INPUT="$PWD/_build/evidence/pair-RQ8QH6" TMPDIR=/var/tmp
timeout -k 15 600 make qualification-cluster-guest-io
timeout -k 15 600 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_DAMAGE=disk
```

Expect the second command to fail with unexpected disk change in
chunk 1023. Require a successful retained transaction, one release
only and zero children remaining. In the ordinary run match each
verified_disk SHA-256 to a nodes/disk put in the same successful
transaction as slot deletion. Inspect the HTTP request files, supervisor job
logs, events and serial receipts. The first connection ends with its
board. The second must finish one response across suspension.

### Recover a managed guest's data after gateway loss

Use the managed I/O prerequisites. The controller injects gateway
loss itself. The only storage used is private scratch.

```sh
export PAIR_INPUT="$PWD/_build/evidence/pair-RQ8QH6" TMPDIR=/var/tmp
timeout -k 15 600 make qualification-cluster-guest-recover
timeout -k 15 600 make qualification-cluster-guest-recover AOS_CLUSTER_GUEST_DAMAGE=source
timeout -k 15 600 make qualification-cluster-guest-recover AOS_CLUSTER_GUEST_DAMAGE=disk
```

Only the first command should succeed. Match the released source
digest to gw-arm-2/events.jsonl restored_disk, the parent comparison
in the successful create transaction and the final source_unchanged
event. Require failed bad-parent and attach-replay transactions.
Compare job-arm-2.jsonl inherited_sector to a SHA-256 of the old ID,
a hyphen, the prefix digest, newline and 414 zero bytes. Check the
three records on the replacement and both release receipts. Source
damage must stop before a second board boots. Destination damage must
retain the second slot. Require zero surviving children for all runs.

### Repeat the large archive and ARM transfer checks

With the pinned Intel VMX firmware and Ubuntu package from this
runbook, use the directory containing boot and usr as lab. The padded
archive is generated in private scratch.

```sh
export X86_FIRMWARE_IMAGE="$lab/usr/share/ovmf/OVMF.fd"
export X86_FIRMWARE_SHA256=101afad5f520753224b60b9555df60add435cf50c7a82b781d7d7d8c60db7eb5
export X86_BOOT_KERNEL="$lab/boot/vmlinuz-7.0.0-30-generic"
export X86_BOOT_KERNEL_SHA256=0ad39b13e289e1a5cf806d14541ac8f221eefe849017f5915e0846917ed67785
TMPDIR=/var/tmp QEMU_TEST_TIMEOUT=230 timeout -k 15 420 make qualification-large-initrd
```

In a separate Linux checkout with the [ARM storage prerequisites](volume.md#arm-v7-fenced-move),
run each command separately. The final one must fail.

```sh
TMPDIR=/var/tmp timeout -k 15 420 make qualification-checkpoint-fp-fenced
TMPDIR=/var/tmp timeout -k 15 420 make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=busy
TMPDIR=/var/tmp timeout -k 15 420 make qualification-checkpoint-fp-fenced AOS_FP_STORAGE=mismatch
```

Compare export and readback, destination revocation and journal
records in the receipts. Evaluate application_us and dispatch_ms
independently of process exit. A clean transfer can miss either
five-second target. Inspect the last failed promotion on mismatch
and require no commit or dispatch.

### PC99 client recreation gate

Run `make qualification-pc99-recycle` with the survivor prerequisites.
Require three signed client launches from one bounded reserve. Each must
observe a zero page, dirty it, exercise the service, retry a deleted slot,
fault on a peer address and lose its entire allocation. Require successful
whole-reserve retype after each revoke, a distinct kernel-delivered badge,
a stale call rejected in the surviving PD and 32 intact peer transactions
per generation. Require the serial sequence on DVD and disk, a unique
128-bar USB marker without serial, and rejection of a damaged bundle.
Any failure, stall or missing generation withholds acceptance. Keep this
probe out of the portable kit until independently qualified.

Use GNU objdump on PATH alongside the survivor prerequisites.
The final trial verifies a general-protection fault on a read of the
emulated COM1 scratch register. Run only under QEMU. The device check
is outside the distribution kit. The result directory contains
recycle-optical.serial, recycle-port.serial, three PPM captures,
events.jsonl, result.json and SHA256SUMS. A matching scanout has
four-pixel bars. The port run captures debug writes and USB runs
without a UART or debug port. Use the serial trials for timings.

For negative runs use a new disposable checkout for each row and
apply the linked patch with `git apply`. Run the same target and
require a failed result, marker false on recycle-optical, no boot
completion and the matching root rejection in the serial file.
A compiler error or a watchdog timeout is inconclusive.

|Patch|Expected point of refusal|
|---|---|
|[Allocator fallback](dec21/fallback.patch)|reserve before generation zero|
|[Reuse reporting badge](dec21/repeat-badge.patch)|second report handshake|
|[Retain the external fault cap](dec21/retain-fault.patch)|first reclamation|
|[Skip untyped revocation](dec21/skip-revoke.patch)|first reclamation|
|[Omit dirty pattern](dec21/clean-client.patch)|first reclamation|
|[Restore live authority at 49](dec21/live-alias.patch)|first survivor response|
|[Grant a live endpoint at 4](dec21/live-log.patch)|first survivor response|
|[Substitute UD2](dec21/other-trap.patch)|final I/O check|
|[Read a different port](dec21/different-port.patch)|final I/O check|
|[Report adjacent instruction](dec21/wrong-ip.patch)|final I/O check|

The final eight rejection cases share the root's recycle error.
Count prior successful reclamations and inspect the injected source
change. Never publish a modified boot image.

### Balancing with a fixed resident

Use the Linux cluster prerequisites above and a separate build tree
per concurrent invocation. Allow memory for three 2 GiB emulated
boards during overlap in addition to the build, gateways and voters.
Run the original control and the equal-host case separately.

```sh
timeout 420 make qualification-cluster
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=source
```

The controller boots a fixed Buildroot board on a separate restricted
network. See resident/events.jsonl and resident/*.console below the
printed evidence directory. Inspect resident-placement in events.jsonl.
The two entries in other_mib describe the candidate origin and
destination, in that order even during the reverse check. peaks_mib
compares current and proposed maximum load. The positive run must
finish with resident-intact and the moving workload released.

Run each negative control independently. Each must exit nonzero.
Check the actual error in result.json, zero surviving children and
scratch removal. A timeout or unrelated build error fails the test.

```sh
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=target
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=loss
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=unknown
```

Target must report "resident placement would not reduce peak" after
three refusals. Loss must show resident-reaped after a positive
recommendation, then "resident disappeared before admission". Neither
may attempt reserved-1 or launch target. Unknown must report "unknown
resident assignment" before build or voter launch. The local lab
discards the private store and both boards on refusal. A deployed
controller would keep the original workload running.

### Capacity revision faults

Use the Linux fixed-resident setup above. The normal source case now
requires inventory-bound and three inventory-advanced events. Each
advancement tests an independent etcdctl transaction with the prior
inventory revision. Its capacity-contender result must be FAILURE.

|Transition|Source MiB|Destination MiB|Required evidence|
|---|---:|---:|---|
|admitted-1|4096|0|Initial vector and inventory audit match|
|reserved-1|4096|2048|Receiver still absent at reservation|
|target-2|2048|2048|Source reaped and cooldown created|
|released|0|0|Both boards exited and owner absent|

Run these additional negative controls separately. Each uses a fresh
etcdctl client to write back the same capacity/pair bytes. Each must
return nonzero with a stale capacity error at the specified transition.

```sh
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=stale-reserve
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=stale-commit
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=stale-release
```

Require inventory-rewrite-denied, an increased inventory revision,
the original owner revision and no new transition audit. For reserved-1
check a running source and no target launch. For target-2 require a
reaped source, stopped receiver and no activation. For released require
the intact resident check and the retained target-2 record and cooldown.
Check the guardian for scratch removal and zero surviving children.

The reservation-refused and commit-refused events report the local
controller stopping after an error. Alone they cannot establish the
store outcome. If the quorum result is unclear, keep execution stopped,
preserve the receipt and check ownership, inventory, transition audit
and the local process fence before reuse. The harness destroys its
disposable store at exit. Reproduce with a fresh instance.

### Reclaiming a retained pair reservation

Use the Linux setup from [capacity revision faults](#capacity-revision-faults).
Each case has its own private voters, QEMU boards and workload. The
original stale-release case must still refuse automatic reclamation
without a certified exit.

```sh
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=reconcile
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=reconcile-race
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=stale-release
timeout 420 make qualification-cluster AOS_CLUSTER_RESIDENT=source
timeout 420 make qualification-cluster-restart
```

For reconcile require live-denied before receiver shutdown, then
boards-gone listing the source, resident and receiver PIDs in order.
Require store-down, a new election and store-restored with ten
unchanged records. Inspect pre-crash.log and post-crash.log under the
printed evidence directory. The first post-restart process dies by
SIGKILL without publishing a reply. Require release-lost, replay-denied
and reconciled with zero RAM charged and no owner. Check the retained
cooldown revision against the committed target revision.

The race control must exit nonzero with "inventory changed after
certified exit". Inspect changed-denied and retained-after-race. This
time there must be no release audit. Expect the original stale-release
control to exit nonzero with "stale capacity at released". Require
zero children remaining and scratch cleanup in all five receipts.

If any comparison fails, retain the charge. Never issue a standalone
owner deletion or free capacity based on a stale PID or an expired
lease. This exercise uses local process custody and a disposable store.
It provides no authority to reclaim an unreachable physical host.

### Pair recovery after cooldown expiry

Use the Linux setup above. The two delayed cases use real lease
expiry with a check after 300 seconds and a bounded wait for deletion.
Run each in its own tree or sequentially. The control uses a single
mobile board and a separate reverse transition after expiry.

```sh
timeout 660 make qualification-cluster AOS_CLUSTER_RESIDENT=reconcile-live
timeout 660 make qualification-cluster AOS_CLUSTER_RESIDENT=reconcile-late
timeout 660 make qualification-cluster-cooldown
timeout 660 make qualification-cluster AOS_CLUSTER_RESIDENT=reconcile-replaced
```

Live must record expired-denied and an advancing live-after-expiry
guest before boards-gone. The store then restores nine records without
the leased cooldown. Late restores ten records and waits for expiry
before requesting release. Both require a lost response, denied
replay, no remaining owner, zero allocation and a null cooldown
revision. Compare cooldown-start and cooldown-expired in events.jsonl.
Their interval starts after the lease grant.

Replaced must exit nonzero with "cooldown replaced after certified
exit". An etcdctl write retains the original lease and bytes but
changes the revision. Require replacement-denied and
retained-after-replacement, unchanged owner and inventory, and no
release audit. Check guardian cleanup on all cases.

### Export the two verified diagnostic disks

Use the Linux QEMU and firmware dependencies from the portable kit
instructions. For the local XD1SPa kit the independent digest comes
from the [transport record](dec21/pi-board/kit.sha256). For a newly
built kit use manifest_sha256 from its trusted build receipt. Never
choose the pin from an untrusted copy of the same kit.

```sh
AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p timeout 650 make qualification-rehearse \
  BOOT_KIT="$PWD/_build/evidence/desktop-kit-XD1SPa/boot-kit" \
  BOOT_KIT_SHA256=ca6d753093d7ab9140d860bb247e343d145e6706e83cedabc41924281b22419c \
  BOOT_KIT_EXPORT=raw
```

Require passed in result.json and the raw_disks path under evidence.
In that directory run `sha256sum -c SHA256SUMS`. Use only pc99.raw
and pi5b.raw from a successful run. Ignore partial directories. Omitting
BOOT_KIT_EXPORT performs rehearsal only. An export cannot name a
target device. The files are sparse. Allow 24 GB if copied without
hole preservation, plus space for logs, test partitions and scratch.

|File|Exact bytes for XD1SPa|Tested purpose|
|---|---:|---|
|pc99.raw|8000000000|Generic x86-64 UEFI seL4 survivor diagnostic with a visible marker|
|pi5b.raw|16000000000|Pi 5B firmware disk with payload read and checked by the ARM virt firmware reader|

A matching nominal capacity on the device label does not establish
the sector count. Rebuild using exact target capacities for real media.
Do not resize a signed-off image or copy it onto an arbitrary larger
device. This step creates files only. No physical boot, automated
installation, AMD guest virtualization or Pi payload execution is
established by this procedure.

### Test supervisor monitor custody

Run with the [Linux gateway prerequisites](#two-supervised-emulator-nodes)
and the retained native ARM and PC99 inputs from the local diagnostic
kit build. The two raw disks alone lack the ARM virt loader.

```sh
export PAIR_INPUT="$PWD/_build/evidence/boot-kit-27pHca/pair"
export AOS_PC99_IPC=survive
timeout 660 make qualification-cluster-gateways
timeout 660 make qualification-cluster-nodes
timeout 660 make qualification-cluster-guest
timeout 660 make qualification-cluster-guest-io
timeout 660 make qualification-cluster-guest-recover
```

In the gateway trial require four monitor-retained events with
gateway_qmp and gateway_cc false. For each token require
consume outcomes FAILURE, SUCCESS, FAILURE in that order and one
supervised-pause with paused status. Verify two missing confirmations,
two peer checks, two normal resumptions and four revocations. A missing
transaction reply is ambiguous. Keep the affected board fenced and
never reissue that pause.

Run each historical QMP fault in a fresh disposable copy of f8218912bf
with the same trusted test inputs. Apply one patch using git apply,
then repeat the gateway command. Never ship the resulting binary.

* [Leaked monitor](dec21/noqmp-leak.patch) deliberately clears the
  close-on-exec flag in the child. Require foreign inherited socket
  in gw-pc-1.stderr and no gateway readiness event. The supervisor
  reports end of stream during startup.
* [Withdrawn permit](dec21/noqmp-revoke.patch) deletes the PC permit
  after A. Require failed consumption following a successful issue and
  no supervised-pause. Check txn inputs and results by operation name.

Both must exit nonzero with zero remaining children and scratch removed.

### Test supervisor console custody

Run the five commands above. Require private_sockets 2 for ARM and
1 for PC99 in monitor-retained events. For each managed launch
require consume-create SUCCESS then FAILURE, one supervised_create
and the matching job-arm-1.jsonl or job-arm-2.jsonl. The first file
contains only creation. The second includes destruction.

Apply each fault with git apply in a separate disposable copy, using
the same inputs. Both commands must fail and clean up their children.

* [Leak CC](dec21/nocc-leak.patch) and run the gateways command.
  Require foreign inherited socket in gw-arm-1.stderr before ARM readiness.
* [Withdraw create](dec21/nocc-revoke.patch) and run the guest command.
  Require failed consume-create after issue, no supervised_create and
  no job receipt. Keep quorum and board logs for diagnosis.

### Kill the managed supervisor

Use the [monitor custody prerequisites](#test-supervisor-monitor-custody)
in a dedicated Linux checkout. These commands kill only disposable
local processes. Keep the same PC99 diagnostic input and allow room
for three etcd WALs and two private 64 MiB disks.

```sh
export PAIR_INPUT="$PWD/_build/evidence/boot-kit-27pHca/pair"
export AOS_PC99_IPC=survive
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=claimed
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=written
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=restore
```

Check events.jsonl for SIGKILL, the seven reaped processes, unchanged
voter IDs and a higher term. The nested supervisor and observer use
separate elapsed clocks. Order by event append order across processes.
For the claimed trial require no job-arm-1.jsonl. For written and
restore match its single witness to the original job. Require failed
overlap and reconsume, successful quarantine, failed repeat-retirement
and successful confirm-quarantine. Only restore may publish. Confirm
one publish-recovered success and one refusal, the digest in the
second ARM boot log, inherited sector and unchanged source file.
The final guest must destroy cleanly and deny three stale operations.

Each command below must fail. Check the decision records as well as
the exit code. Changed must reject quarantine and confirm the unchanged
reservation. Damage must detect chunk 1023 and confirm the hold without
a publish. Invalid must fail before launching the nested supervisor.

```sh
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=changed
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=damage
timeout 660 make qualification-cluster-guest-io AOS_CLUSTER_GUEST_LOSS=invalid
```

Require zero remaining children and scratch removal in every result.
The guardian discards these disposable stores including held slots.
These commands cannot recover an external deployment.

### Check offline rotation and temporary recovery authority

Run the [managed supervisor loss commands](#kill-the-managed-supervisor)
and repeat restore twice. Also run the following regressions with
the same inputs.

```sh
timeout 660 make qualification-cluster-roles
timeout 660 make qualification-cluster-guest-recover
```

After the fence, require 30 distinct old and new public keys,
a higher term and three matching voter IDs. For every API endpoint
match eight retired_client_denied events to the same remote-addr
in restart-N.log. Check the listener is client and the error is an
unknown issuer. Require six Rotated listener observations and three
retired peer denials. For successful restores verify job-retire acts
on quarantine and loses its grant before job-publish acts on
publish-recovered. Each principal must have six denial events
including one before grant and two after revocation. Match the replay refusals, the two
new board tokens and the restored disk hash to the source.

Use isolated disposable checkout copies for both fault patches. Never
deploy these builds. Apply one patch at a time and repeat the claimed
command. The [early injection](dec21/rotation-early.patch) appends the
old root certificate before inventory. Require an unexpected trust
bundle error and no restarted voter. The
[late injection](dec21/rotation-late.patch) appends it after inventory.
Require an unexpected response to retired/root on the live API.
Neither trial may reach overlap, quarantine or a new grant. Both
must exit nonzero with no surviving children and scratch removed.

### Verify recovery client confinement

Use the same supervised Linux environment and [rotation
procedure](#check-offline-rotation-and-temporary-recovery-authority).
Run the claimed, written, changed and damage cases plus three
independent restore runs. Also run the ordinary regressions.

```sh
timeout 660 make qualification-cluster-gateways
timeout 660 make qualification-cluster-guest-recover
```

For every successful restore require eight confined_role events per
temporary role. Six access probes must receive the etcd permission
denial and two transactions must produce a success followed by
a refusal. Match the first line of txn-N.stderr to the expected
role and check confirm-publication succeeds before gw-pc-2 or
gw-arm-2 boots. All checks run against fresh clients.

In separate disposable trees apply each patch with git apply. Never
deploy these fault builds. Repeat the claimed command for each of
the first three and the restore command for the fourth. Require a
nonzero exit, no replacement boot, no surviving children and removed
scratch. Check these specific failure points.

|Injection|Required evidence|
|---|---|
|[Extra root key](dec21/rolejail-key.patch)|Foreign recovery file before a grant|
|[Open root key](dec21/rolejail-fd.patch)|Unexpected recovery descriptor before a grant|
|[Skipped revocation](dec21/rolejail-revoke.patch)|The post-grant slot read succeeds unexpectedly. No recovery_revoked event|
|[Replaced disk digest](dec21/rolejail-digest.patch)|Publication and its replay test finish. The controller's confirm-publication comparison fails|

### Full HD desktop rehearsal

Use the same PC99 survivor and Pi kit prerequisites above, plus NASM and
SeaBIOS for the separate write test. Reserve scratch for two unpacked
disk images. Use a short local TMPDIR for Unix sockets. Run from the
checkout root in a clean shell. No device names enter these commands.

```sh
export TMPDIR=/var/tmp AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
timeout 90 make qualification-desktop-write
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout 660 make qualification-desktop-kit
```

Use the resulting boot-kit run directory for a new build. Keep its
manifest digest separately on the trusted build host. For the retained
December 21 run the following commands use the reviewed digest and
the local archive copy. For a rebuild replace both kit path and digest.
Disk GUIDs and elapsed times can change across runs.

```sh
kit="$PWD/_build/evidence/desktop-kit-XD1SPa"
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=ca6d753093d7ab9140d860bb247e343d145e6706e83cedabc41924281b22419c
BOOT_KIT_EXPORT=raw timeout 660 make qualification-rehearse
```

Read back raw-disks under the successful rehearsal directory or use the
retained copy below. Check both return codes and the manifest pin first.

```sh
raw="$PWD/_build/evidence/desktop-disks-XD1SPa"
(cd "$raw" && sha256sum -c SHA256SUMS) || exit 1
printf '%s  %s\n' "$BOOT_KIT_SHA256" "$BOOT_KIT/SHA256SUMS" | sha256sum -c - || exit 1
(cd "$BOOT_KIT" && sha256sum -c SHA256SUMS) || exit 1
for b in pc99 pi5b; do
  READBACK_BOARD="$b" READBACK_FILE="$raw/$b.raw" \
  READBACK_BYTES="$(jq -er ".evidence.$b.bytes" "$BOOT_KIT/provision.json")" \
  READBACK_SHA256="$(jq -er ".evidence.$b.sha256" "$BOOT_KIT/provision.json")" \
  timeout 660 make qualification-readback || exit 1
done
unset BOOT_KIT BOOT_KIT_SHA256
export PAIR_INPUT="$kit/pair"
timeout 660 make qualification-cluster-nodes
timeout 660 make qualification-cluster-gateways
timeout 660 make qualification-cluster-guest-io
unset PAIR_INPUT AOS_PC99_DISPLAY AOS_PC99_IPC
```

The cluster commands need the Linux lab prerequisites and separate pair
directory, including ARM virt inputs. The local tar contains only boot-kit.
For an isolated PC run use AOS_PC99_DISPLAY=1080p with
`make qualification-pc99-survive`. Expect 64 alternating bars in the
upper left. Capture desktop-port.serial and desktop-optical.serial for
the IPC evidence. The USB trial captures only QMP counters and pixels.
Never write the test floppy, negative images or disk fixtures to media.
These diagnostics stop after the checks. They have no installer or
persistent cluster agent. Preserve a known-good boot disk for fallback.

### Reproduce the Pi diagnostic from the retained inputs

The local XD1SPa directory holds a separate pi-inputs tree. It includes
the U-Boot 2024.07 source archive, both generated configurations, the
pinned Microkit 2.3.1 SDK, the firmware files and Broadcom licence, and
the agentOS build recipe, probe and licence. Keep that tree beside the
diagnostic kit. The portable tar contains only boot-kit. These are
private lab files. No redistribution or licensing review is implied.

Use the [host prerequisites](arm-checkpoint.md) and the repository
[checksums](dec21/pi-board/offline.sha256) as the independent reference.
The directory under /var/tmp must permit execution. This builds only
the Pi disk and its virt control and takes no device argument.

```sh
repo="$PWD"
kit="$repo/_build/evidence/desktop-kit-XD1SPa"
lab=$(mktemp -d /var/tmp/pi-repeat.XXXXXXXX) || exit 1
cp -R "$kit/pi-inputs" "$lab/inputs" || exit 1
export ARM_INPUTS="$lab/inputs"
(cd "$ARM_INPUTS" && sha256sum -c "$repo/docs/qualification/dec21/pi-board/offline.sha256") || exit 1
mkdir "$lab/build" || exit 1
make -C "$lab/build" -f "$ARM_INPUTS/boards/rpi5/media.mk" || exit 1
(cd "$lab/build" && sha256sum -c "$ARM_INPUTS/inputs-built.sha256" &&
  sha256sum -c "$repo/docs/qualification/dec21/pi-board/offline-output.sha256") || exit 1
cmp "$lab/build/pi.raw" "$kit/pair/diagnostics/agentos-pi5b.raw" || exit 1
cmp "$lab/build/virtboot/u-boot.bin" "$kit/pair/arm/virtboot.bin" || exit 1
unset ARM_INPUTS
```

Keep this 96 MiB source disk separate from the capacity-specific
pi5b.raw produced by provisioning. Never select a physical disk by
its label alone.

### Direct QEMU launcher loss on Linux

Use an isolated Linux checkout. The board and TAP launchers tie
noninteractive direct QEMU children to the spawning thread with
PR_SET_PDEATHSIG. The normal guard still handles orderly shutdown.
For the fast process test and board checks run

```sh
cargo test --offline -p xtask separate_group_dies_with_launcher
make test-target-all QEMU_TEST_TIMEOUT=120
make test-vnet-two-guest QEMU_TEST_TIMEOUT=420
```

For the injection, start the last command in its own disposable run.
Use the QEMU pid line from that invocation. Confirm the emulator's cwd
is the disposable checkout and its process group equals its PID.
Read its PPid from /proc and verify that process has the same cwd,
the exact local _build/cargo/debug/xtask executable and the qemu-test
vnet-dual arguments. Verify both identities again immediately before
sending SIGKILL to that xtask only. Never use a name-based kill.
Expect nonzero Make status and disappearance of the child within
five seconds. If the child survives, preserve evidence, recheck its
identity and terminate only that test instance. Repeat without the
injection and require the final spoof denial and durable VNET pass.
Keep the TAP logs. Run the offline check with

```sh
cargo xtask run-tests --board qemu_virt_aarch64 --input-log "$ARM_SERIAL"
```

Repeat against copies with the serial-slot-probe line removed, with a
lone success sentinel and with the x86 root transcript. All must fail.
A replay tests parsing alone. A test launcher can still consume output
from a compromised PD on the same serial channel. Separate interactive
runs, non-Linux hosts and arbitrary descendants are outside the Linux
parent-death test.

### Rehearse disk membership, gateway rotation and cold recovery

For direct membership from the private compact diagnostic kit see
[the compact rehearsal](dec28/compact-quorum/README.md). It uses the
separate zpq2Mm ARM virt disk. The Pi 5B archive is checked but never
booted by that target. The expanded disk workflow follows below.

Use the Linux desktop rehearsal dependencies and local mTLS quorum tools
above, with aarch64-linux-gnu-gcc, U-Boot build tools, mtools, sfdisk,
sgdisk and fsck.fat on PATH. All suites use private copies of regular
files and require no privileged writes. The last two also need the
managed Buildroot guest build environment. Run separately.

```sh
kit="$PWD/_build/evidence/desktop-kit-XD1SPa"
export ARM_INPUTS="$kit/pi-inputs" PAIR_INPUT="$kit/pair"
export PC99_INSTALLED="$PWD/_build/evidence/desktop-disks-XD1SPa/pc99.raw"
export PC99_INSTALLED_SHA256=7636a9ac11d7415c007fba2713ddc3fefcf97fba2778877fd2156051400f4d5a
TMPDIR=/var/tmp /usr/bin/timeout -k 20 660 make qualification-installed-nodes
TMPDIR=/var/tmp /usr/bin/timeout -k 20 660 make qualification-installed-gateways
TMPDIR=/var/tmp /usr/bin/timeout -k 20 660 make qualification-installed-guest-io
TMPDIR=/var/tmp /usr/bin/timeout -k 20 660 make qualification-installed-guest-recover
unset PC99_INSTALLED PC99_INSTALLED_SHA256
```

For a new build use the full HD survivor pair, 8000000000 byte PC disk
from the verified raw export and the SHA-256 of the uncompressed disk
from the trusted build receipt. Do not derive the expected hash from
the disk under test. For the first two tests the pair supplies
arm/loader.elf and arm/agentos.img.
ARM_INPUTS supplies boot.tar.gz. The two PC99_INSTALLED variables also
select this mode for the corresponding cluster commands. Unset both
before direct-launch tests. The guest suites build their own signed
workload images and matching firmware. To exercise the source fault,
repeat the recovery command with AOS_CLUSTER_GUEST_DAMAGE=source
before unsetting the variables. Require a digest mismatch, no second
ARM launch and successful cleanup. The non-I/O guest variant requires
the direct path. For installed supervisor loss use the I/O command
with AOS_CLUSTER_GUEST_LOSS=restore.

Require zero exit, passed and installed_disks true, zero children remaining,
six refusal events, and matching prepared and after-restart hashes. Keep
armvirt.bin, armvirt.config, armvirt.raw, events.jsonl, serial logs and
result with the run. The firmware and disk belong together on QEMU virt
only. On rejection inspect the failed stage and restore reviewed inputs.
Do not issue a manual boot command or write this disk to a Pi.

### Inspect the retained QEMU media

Local archives under _build/evidence contain the corresponding U-Boot
source tarball, generated configuration, Make recipe, loader, OS image,
firmware, FAT disk and checksums. Treat these as internal development
artifacts. Neither archive includes the writable runtime volume.
The managed profile expects the exact device wiring in the
[launch record](dec21/native-disk/recovery.commands). The other profile
starts with an empty guest registry. The files are local to the lab
and excluded from version control.

```sh
receipt="$PWD/docs/qualification/dec21/native-disk"
(cd _build/evidence && sha256sum -c "$receipt/archives.sha256") || exit 1
scratch=$(mktemp -d) || exit 1
tar --zstd -C "$scratch" -xf _build/evidence/armvirt-managed-NBWfvm.tar.zst
(cd "$scratch" && sha256sum -c "$receipt/managed.sha256") || exit 1
mkdir "$scratch/rebuild" || exit 1
cp "$scratch"/{loader.elf,agentos.img,boot.tar.gz} "$scratch/rebuild/"
(
  set -e
  cd "$scratch/rebuild"
  make -f ../native.mk managed=1 \
    managed_image=$(sha256sum agentos.img | cut -c1-64) \
    managed_loader=$(sha256sum loader.elf | cut -c1-64) \
    managed_isize=$(printf %x 81453520) managed_imax=$(printf %x 81453521) \
    managed_lsize=$(printf %x 89456) managed_lmax=$(printf %x 89457)
  cmp armvirt.raw ../armvirt.raw
  cmp armvirt.bin ../armvirt.bin
  cmp virtboot/.config ../armvirt.config
)
```

Use Bash and the recorded cross compiler for this rebuild. The sizes
above apply only to the archived NBWfvm inputs. The installed suites
calculate them from the checked local build automatically.

### Disk lab without a checkout

For a trusted Linux x86-64 development host, start in the repository
root. Use the digest from the [receipt](dec21/disk-runner/archive.sha256)
through a trusted channel. The adjacent copy alone cannot authenticate
the archive. Keep the original kit private.

```sh
set -eu
archive=$PWD/_build/evidence/portable-475JjF
receipt=$PWD/docs/qualification/dec21/disk-runner/archive.sha256
(cd "$archive" && sha256sum --strict -c "$receipt")
dest=$(mktemp -d /var/tmp/lab.XXXXXX)
tar --zstd -xf "$archive/agentos-lab.tar.zst" -C "$dest"
cd "$dest/agentos-lab"
```

Follow [LAB.md](../../boards/qemu-aarch64/LAB.md) there. The tested
runner also needs the dynamic loader and libraries reported by
`ldd ./agentos-lab`, including OpenSSL 3, libzstd, libz, libgcc
and glibc. Use fresh private extraction paths for repeated
experiments and retain _build/evidence before discarding a lab.

After the five examples, repeat the last command with restore replaced
by claimed and written. Both must return success with the slot held.
Then run changed, damage, desktop, boot-disk and firmware individually.
Require nonzero exits, the corresponding [errors](dec21/disk-runner/README.md),
no publication and no second ARM boot. Damage injections target private
copies only. Never release a held slot in response to a timeout.

In a checkout, setting ARMVIRT_BOOT_DIR to the absolute empty directory
from the extraction for nodes and gateways, or managed for either guest
suite, replaces the ARM_INPUTS and PAIR_INPUT build steps. Keep both PC
variables. Unset ARMVIRT_BOOT_DIR and AOS_PORTABLE_LAB before rebuilding
from source. Run `make qualification-portable-kit` with the offline Cargo
cache and the three archived directories desktop-kit-jDGMGk,
armvirt-zpq2Mm and armvirt-managed-NBWfvm under LAB_MEDIA_ROOT
(default _build/evidence). It prints a new output directory. Compiler,
linker and checkout paths may change the runner digest. Requalify a new
binary before use.

### USB firmware inventory and diagnostic installation

The [installer acceptance criteria](acceptance.md#removable-uefi-diagnostic-installer)
and [ledger](results.md#december-21--uefi-installation) cover disposable
QEMU drives. The new media are separate from the portable cluster lab.
The two 64 MiB FAT images each contain BOOTX64.EFI and BOOTAA64.EFI.

* **inventory.img** reports the [firmware console inventory](dec31/efi-console/),
  capacities and block sizes on the firmware
  console. The displayed sizes include the USB boot device. Photograph
  the entire screen within 20 seconds. A shutdown request follows.
  No writer or disk records are linked into this program. Record the
  Serial I/O handle count, transport hints and text dimensions. Capture
  the actual output independently. A USB adapter can be attached with
  zero firmware serial handles. Have display capture available for the HP.
  Confirm SSH to the separate manager independently at each stage.
  An EFI handle alone cannot confirm a runtime UART or routing after reboot.
* **install.img** is an automatic writer for the two pinned diagnostics.
  It has no confirmation prompt. Keep it off physical machines. It
  scans for an enrolled disk, writes, checks and requests shutdown.
  A normal blank disk is deliberately ineligible. Booting the writer
  on AAVMF exercises an ARM UEFI workstation. The resulting Pi SD
  layout uses the separate Pi boot chain. A Pi 5 does not need to run
  the writer.

The private handoff directory is _build/evidence/uefi-RNAYPa. Verify
files against trusted receipts. Use Linux x86-64 with the full HD
desktop prerequisites above, QEMU system x86 and AArch64, qemu-img,
OVMF in /usr/share/OVMF, clang with Windows GNU cross targets, lld-link,
mtools, GNU tar, dpkg-deb and zstd. No root, loop devices, mounts,
hardware arguments or disk writer utilities are required. The local
dependency cache holds GNU-EFI 4.0.0 upstream source and Ubuntu
qemu-efi-aarch64 2025.11-3ubuntu7.4. These came from Ubuntu resolute
source and package indices using apt-get source --download-only gnu-efi
and apt-get download qemu-efi-aarch64. Require the exact hashes before
extraction. From the repository root run the following in Bash.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/installer"
lab="$PWD/_build/evidence/uefi-RNAYPa"
(cd "$lab" && sha256sum --strict -c "$proof/media.sha256")
(cd "$lab/deps" && sha256sum --strict -c "$proof/dependencies.sha256")
export TMPDIR=/var/tmp
work=$(mktemp -d /var/tmp/efi.XXXXXX)
dpkg-deb -x "$lab/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" "$work/dep"
(cd "$work" && sha256sum --strict -c "$proof/firmware.sha256")
export AAVMF_DIR="$work/dep/usr/share/AAVMF"
export GNU_EFI_SOURCE="$lab/deps/gnu-efi_4.0.0.orig.tar.gz"
unset BOOT_KIT BOOT_KIT_SHA256
timeout -k 20 300 make qualification-efi-inventory
export BOOT_KIT="$PWD/_build/evidence/desktop-kit-XD1SPa/boot-kit"
export BOOT_KIT_SHA256=ca6d753093d7ab9140d860bb247e343d145e6706e83cedabc41924281b22419c
timeout -k 20 1600 make qualification-efi-install
unset BOOT_KIT BOOT_KIT_SHA256
export PAIR_INPUT="$PWD/_build/evidence/desktop-kit-XD1SPa/pair"
PC99_BYTES=101187072 PI5B_BYTES=108004864 timeout -k 20 1600 make qualification-efi-sized
```

Each command prints an evidence directory. Require passed, scratch
removed and no remaining children in result.json. The inventory test
compares the 1080p firmware screen with a reviewed pixel digest. A
different font or firmware can fail this check. The fixed writer uses
8000000000 and 16000000000 bytes. For the sized writer supply exact
512-byte multiples measured independently on the intended blank media.
It builds and verifies new raw files in source/boot-disks including a
new GPT identity, so each rebuild changes the expected hashes. The
small geometry example exercises partial final pages. The existing
provisioning limits are input bounds. Larger disks may exceed emulator
timeouts. These commands only create new files.

On a refusal leave the target untouched and preserve the evidence.
On interruption consider the whole target suspect, including any
backup GPT. Do not boot, mount, resume or re-enroll it. For lab
recovery discard only the private scratch drives via the guardian
and repeat with fresh files. For physical work first obtain an
independent device and capacity inventory, name and positively
identify each disposable target, protect the internal drives and
retain the original cards and recovery media. Prepare exact write
and recovery operations and obtain separate authorization. A capacity,
ordinal, USB label or enrollment string alone cannot identify a device.
No hardware write instructions are authorized by this rehearsal.

### ARM worker turnover kit HwWYu0

Keep the earlier XD1SPa directory intact for rollback. The two kits have
different Pi loaders and payloads. Never mix files. For the new offline
bundle, use the dependency setup in [USB firmware inventory and diagnostic
installation](#usb-firmware-inventory-and-diagnostic-installation)
through the GNU_EFI_SOURCE export. Use private regular files on local
Linux storage. These commands only exercise emulators. No disk enrollment,
physical write or network configuration is authorized by this procedure.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/arm-turnover"
kit="$PWD/_build/evidence/desktop-kit-HwWYu0"
export ARM_INPUTS="$kit/pi-inputs"
(cd "$kit" && sha256sum --strict -c "$proof/archive.sha256")
(cd "$kit/boot-kit" && sha256sum --strict -c SHA256SUMS)
(cd "$ARM_INPUTS" && sha256sum --strict -c "$proof/offline.sha256")
export AOS_PC99_DISPLAY=1080p AOS_PC99_IPC=survive TMPDIR=/var/tmp
unset BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT PAIR_INPUT
timeout -k 15 660 make qualification-arm
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout -k 15 800 make qualification-desktop-kit
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=99c8fa4b211c39fa7dc3cd455a84b056d3a6bb30148d6fc2e15011fb0174dd48
BOOT_KIT_EXPORT=raw timeout -k 15 660 make qualification-rehearse
timeout -k 20 1600 make qualification-efi-install
unset BOOT_KIT BOOT_KIT_SHA256
timeout -k 20 300 make qualification-efi-inventory
PAIR_INPUT="$kit/pair" PC99_BYTES=101187072 PI5B_BYTES=108004864 timeout -k 20 1600 make qualification-efi-sized
(cd _build/evidence/desktop-disks-HwWYu0 && sha256sum --strict -c "$proof/disks.sha256")
(cd _build/evidence/uefi-HwWYu0 && sha256sum --strict -c "$proof/media.sha256")
```

The last two checks refer to retained artifacts. A fresh build creates
new identities, so check its own receipts. The fixed installer test above
uses the retained reviewed archive. **Keep writer/install.img off physical
machines.** It can overwrite enrolled targets automatically. The separate
inventory program has no writer. Neither image installs cluster services.

### Verified body before boot header

Use the private **QEMU-only** rehearsal media at
`_build/evidence/uefi-verified-lU8qcn`. Keep the automatic writer off
physical machines. It has no interactive confirmation. The same 64 MiB
writer image has both UEFI architectures. It installs the HwWYu0 PC99
and Pi 5 diagnostic disks according to the exact enrollment and disk
geometry. The separate inventory image contains no writer.

Verify the private bundle, then use the [HwWYu0 commands](#arm-worker-turnover-kit-hwwyu0)
for QEMU. The older retained writer checksum belongs to the original
build. Use the following manifest for the new writer. For the host
comparison test use a private directory and the pinned GNU-EFI headers.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/efi-body"
lab="$PWD/_build/evidence/uefi-verified-lU8qcn"
(cd "$lab" && sha256sum --strict -c "$proof/media.sha256")
work=$(mktemp -d /var/tmp/body.XXXXXX)
tar -xzf "$lab/deps/gnu-efi_4.0.0.orig.tar.gz" --strip-components=1 -C "$work"
GNU_EFI_INC="$work/inc" make qualification-efi-body
export GNU_EFI_SOURCE="$lab/deps/gnu-efi_4.0.0.orig.tar.gz"
dpkg-deb -x "$lab/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" "$work/dep"
(cd "$work" && sha256sum --strict -c "$proof/../installer/firmware.sha256")
export AAVMF_DIR="$work/dep/usr/share/AAVMF" TMPDIR=/var/tmp
kit="$PWD/_build/evidence/desktop-kit-HwWYu0"
unset PAIR_INPUT BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT PC99_BYTES PI5B_BYTES
timeout -k 20 300 make qualification-efi-inventory
PAIR_INPUT="$kit/pair" PC99_BYTES=101187072 PI5B_BYTES=108004864 timeout -k 20 1600 make qualification-efi-sized
BOOT_KIT="$kit/boot-kit" BOOT_KIT_SHA256=99c8fa4b211c39fa7dc3cd455a84b056d3a6bb30148d6fc2e15011fb0174dd48 timeout -k 20 1600 make qualification-efi-install
```

The expected cut-gap result is a body verification failure before header
commit. The retry must report a nonempty target and leave it unchanged.
Preserve the failed evidence and discard the lab scratch disks through
the guardian. Never interpret partial body contents as resumable media.
See [measurements](dec21/efi-body/README.md).

### Firmware flush faults

The [fault matrix](dec21/efi-flush/README.md) uses private QEMU files
only. Verify the new bundle separately from the original body-check
writer. The inventory image stayed byte-identical. **Never boot this
automatic writer on physical equipment.** The final header may be
visible even after an error. Neither an EFI success code nor a visible
boot partition establishes persistence across power loss.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/efi-flush"
lab="$PWD/_build/evidence/uefi-readback-44rumL"
(cd "$lab" && sha256sum --strict -c "$proof/media.sha256")
```

Use the [body verification commands](#verified-body-before-boot-header)
starting at the work directory creation with this proof and lab. The
new fault cases are automatic in both sized and fixed installation
tests. No disk selector is accepted. The final message should report
readback passed with persistence unverified. A header flush failure
or a final header read failure means the disk is uncertain. Do not boot
it, edit it or retry on physical hardware. Keep the logs and the prior
known-good image separate. The harness reopens a private test disk only
to check that the writer refuses it without further writes. The guardian
then discards the temporary test files.

### ARM audit kit 5we5mi

Use a private Linux build directory with local sparse file support.
The two diagnostic disks and the UEFI images are lab artifacts outside
Git. Keep the automatic writer off physical machines. It overwrites
eligible enrolled disks. The separate inventory image only probes
geometry. Neither provides a cluster installation. Use only the private
emulated disks created by these targets.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/arm-audit"
kit="$PWD/_build/evidence/desktop-kit-5we5mi"
lab="$PWD/_build/evidence/uefi-5we5mi"
export ARM_INPUTS="$kit/pi-inputs" TMPDIR=/var/tmp
export AOS_PC99_DISPLAY=1080p AOS_PC99_IPC=survive
unset PAIR_INPUT BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT PC99_BYTES PI5B_BYTES
(cd "$kit" && sha256sum --strict -c "$proof/archive.sha256")
(cd "$kit/boot-kit" && sha256sum --strict -c SHA256SUMS)
(cd "$ARM_INPUTS" && sha256sum --strict -c "$proof/offline.sha256")
(cd "$lab" && sha256sum --strict -c "$proof/media.sha256")
(cd _build/evidence/desktop-disks-5we5mi && sha256sum --strict -c "$proof/disks.sha256")
work=$(mktemp -d /var/tmp/arm-audit.XXXXXX)
dpkg-deb -x "$lab/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" "$work/dep"
(cd "$work" && sha256sum --strict -c "$proof/../installer/firmware.sha256")
export AAVMF_DIR="$work/dep/usr/share/AAVMF"
export GNU_EFI_SOURCE="$lab/deps/gnu-efi_4.0.0.orig.tar.gz"
timeout -k 15 820 make qualification-arm
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout -k 15 900 make qualification-desktop-kit
timeout -k 20 300 make qualification-efi-inventory
PAIR_INPUT="$kit/pair" PC99_BYTES=101187072 PI5B_BYTES=108004864 timeout -k 20 1600 make qualification-efi-sized
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=5f600a2dd5ac6321869cd33bc728bbd08340c188f138de9ac50a222cd94c5f41
BOOT_KIT_EXPORT=raw timeout -k 15 660 make qualification-rehearse
timeout -k 20 1600 make qualification-efi-install
```

For a source-only run omit retained-artifact checks, unset ARM_INPUTS
and run the ARM and desktop kit targets with upstream downloads enabled.
Fresh kits have new identifiers. Check their own manifest before
rehearsal. The fixed writer requires a separately reviewed digest.
The timing comparison uses a dedicated virt image with no collector
checks. It cannot serve as isolation evidence or replace the ordinary
diagnostic. Preserve the complete serial and event files for each run.

### Collector pressure and paired disk checks

Follow [the pressure procedure](dec21/arm-pressure/README.md) with the
offline inputs from [kit 5we5mi](#arm-audit-kit-5we5mi). The diagnostic
and two pressure controls share a CPU model and memory size.
Inspect pressure.serial for observation of sample zero before the worker
retires. In audit-starvation.serial expect repeated completed batches
and no worker entry. Both controls are separate from the Pi filesystem.
The installed suites use a private expanded PC99 file and emulated ARM
virt media. Avoid changing a shared disk or running the UEFI writer.

### Witnessed activation recovery

Use [the private QEMU procedure](dec21/witness-cold/README.md). The
opt-in cold mode requires independent witness custody. Unset
AOS_CUSTODY_COLD for ordinary terminal cleanup. Do not automatically
retry a failed admission or clear an owner without proving exclusion.
See [the recovery boundaries](custody.md#cold-service-after-a-witnessed-release).

For retained service writes start with the
[decision directory procedure](volume.md#reconcile-after-controller-death).
Use a new pair for each [stop failure scenario](dec21/cold-stop/README.md).
Keep the ledger out of the guest and volume directories. Leave
AOS_COLD_LEDGER unset for ordinary readers and disposable recovery.
On worker loss require a complete quorum read after revocation.
On observer loss the only supported local recovery input is the
previously protected decision. A missing decision or disagreement
about the stopped volume requires keeping the root offline.

### HP and Pi SD export from the private archive

Use the [jDGMGk diagnostic disks](dec21/arm-pressure/README.md)
with the additional SD test below. The retained private handoff is
`_build/evidence/diagnostic-sd-jDGMGk/agentos-hp-pi5b-diagnostics.tar`
on madmax. It contains the compressed disks, reader, manifest,
emulator device tree, license notices and [instructions](dec21/export-sd/USAGE.txt).
Keep it local. No automatic installer is included. Run in a private
Linux x86-64 checkout with the full HD rehearsal dependencies,
qemu-img, mtools and QEMU AArch64 with the raspi4b machine and SD
trace events. Allow 24 GB plus scratch when sparse files are expanded.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/export-sd"
src="$PWD/_build/evidence/diagnostic-sd-jDGMGk"
lab=$(mktemp -d /var/tmp/diagnostics.XXXXXXXX)
(cd "$src" && sha256sum --strict -c "$proof/archive.sha256")
tar xf "$src/agentos-hp-pi5b-diagnostics.tar" -C "$lab"
export TMPDIR=/var/tmp AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
export BOOT_KIT="$lab/boot-kit" AOS_SD_DTB="$lab/raspi4b.dtb"
export BOOT_KIT_SHA256=c41ac2f44a0500533b8e76807a5730c9281905233ad661a18f2070279188c5b6
BOOT_KIT_EXPORT=sd timeout -k 15 650 make qualification-rehearse
```

Set F to the printed evidence directory. Check before using either file.

```sh
set -eu
jq -e '.passed and .cleanup.scratch_removed and .cleanup.children_remaining==0
  and .evidence.survivor and .evidence.desktop_full_hd and .evidence.sd.payload_matched
  and .evidence.sd.board_refused and .evidence.sd.write_operations==0' "$F/result.json"
(cd "$F/raw-disks" && sha256sum --strict -c "$proof/disks.sha256")
```

For a local rebuild use the current pinned boot kit and the raspi4b.dtb
saved by make qualification-arm. AOS_SD_DTB is an emulator input. The
Pi image retains its own BCM2712 device tree. See the
[scope and evidence](dec21/export-sd/README.md). Physical geometry,
authorization and recovery preparation remain separate steps.

### Recovery publication under concurrent metadata changes

Use the pinned [disk lab](../../boards/qemu-aarch64/LAB.md) on private
storage. For the checkout path, use the same extracted pc99.raw, PC99
digest and absolute managed ARMVIRT_BOOT_DIR. Unset AOS_PORTABLE_LAB.

```sh
timeout -k 20 660 make qualification-installed-guest-recover
AOS_CLUSTER_GUEST_LOSS=restore timeout -k 20 660 make qualification-installed-guest-io
AOS_CLUSTER_GUEST_DAMAGE=parent-digest timeout -k 20 660 make qualification-installed-guest-recover
AOS_CLUSTER_GUEST_DAMAGE=parent-attachment timeout -k 20 660 make qualification-installed-guest-recover
```

The last two must fail after verification of both guest disks. Require
reject-release FAILURE followed by retain-claim SUCCESS, then the
matching parent_damage event and complete cleanup. Preserve the
transaction inputs alongside events.jsonl. An ambiguous publication
requires holding the slot until an independent quorum read reconciles
the exact claim and durable disk. Never force-delete a reservation to
recover capacity. This lab tears down the store on exit.

### Supervisor death during release

The [compact publication gate](dec28/compact-publication/README.md)
exercises intact and damaged guest records on both sides of release.
Use the managed ARM virt archive and the compact diagnostic kit.
It also replaces the private runner path during each trial.

```sh
unset PC99_INSTALLED PC99_INSTALLED_SHA256 PAIR_INPUT AOS_PORTABLE_LAB
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export BOOT_KIT="$PWD/_build/evidence/boot-kit-ClAkw9/boot-kit"
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-managed-NBWfvm"
timeout -k 25 1430 make GUEST_OS=none qualification-compact-publication
```

Each test runs its damaged case before its intact control. Expect two
inner disk record failures and a successful outer test result. For
individual trials set AOS_CLUSTER_GUEST_LOSS to before-release,
after-release, before-release-damage or after-release-damage and run
`make GUEST_OS=none qualification-installed-compact-guest-io`. The
individual target leaves the executable in place. Both damage cases
must return nonzero with the specific record mismatch, successful
post-error state comparison and no replacement boot. Preserve the
original release and attached storage for investigation. A release
record by itself cannot establish disk integrity.

Use the installed PC99 and managed ARM virt inputs described above.
The [standalone lab](../../boards/qemu-aarch64/LAB.md) can also run
these with the corresponding runner build. Run each command separately.

```sh
AOS_CLUSTER_GUEST_LOSS=before-release timeout -k 20 660 make qualification-installed-guest-io
AOS_CLUSTER_GUEST_LOSS=after-release timeout -k 20 660 make qualification-installed-guest-io
AOS_CLUSTER_GUEST_LOSS=release-claim timeout -k 20 660 make qualification-installed-guest-io
AOS_CLUSTER_GUEST_LOSS=release-pin timeout -k 20 660 make qualification-installed-guest-io
AOS_CLUSTER_GUEST_LOSS=restore timeout -k 20 660 make qualification-installed-guest-io
```

Before and after must pass. Both kill the nested supervisor after the
ARM emulator and gateway exit. Require the matching five adopted PIDs,
unchanged voters, new term and new credential set. Before requires one
publish-recovered success and one replay denial. After requires an
unchanged release revision without granting job-publish. Both require
confirm-publication, deny-republication, one cold replacement and a
verified three-record disk. In the two conflict cases require quarantine
refusal, conflict-held success, no replacement and a failing result with
the exact error in LAB.md. Restore must still reap seven and recover.
Always check cleanup. The outer process supplies the cut for the test
oracle and injects conflicts. Its append clock differs from the nested
process. Match job IDs across the boundary.

### Pending release at supervisor loss

Use the installed PC99 and managed ARM virt settings in the preceding
section with etcd 3.5.16 and /usr/bin/curl. Use a fresh private store
each time. No other workload may access its metrics or ports. On Linux
the supervisor stops only its own two unreaped follower children. It
exits by SIGKILL with the client still waiting. The observer must adopt
and reap all remaining children before reopening any voter.

```sh
set -eu
for trial in 1 2 3
do
    AOS_CLUSTER_GUEST_LOSS=pending-release timeout -k 20 660 make qualification-installed-guest-io
done
```

Match the client PID and both stopped follower PIDs from
outstanding_release against the six reaped PIDs. Require an increase
of one in started KV Txns, no handled increase and one pending proposal.
Compare the pre-release leader's term and member identities with the
reopened cluster. Verify publication_candidate and publication_reconciled
against the [portable procedure](../../boards/qemu-aarch64/LAB.md).
A missing observation or unexpected child fails the test. A repeated
run need not produce the same decision. Each must verify the original
disk twice, reject publication replay, admit a single successor and
verify the three-record disk. Repeat the before-release, after-release,
release-claim and release-pin controls in the preceding section.

### USB-only UEFI diagnostic writer

The [USB transport campaign](dec21/usb-target/README.md) uses the
reviewed desktop-kit-jDGMGk files and the firmware dependency versions
in [USB firmware inventory](#usb-firmware-inventory-and-diagnostic-installation).
Use local private Linux storage with sparse file support. These Make
targets create their own disposable regular files. Keep all writer
images off physical drives. No real target path is required or accepted.

```sh
set -eu
kit="$PWD/_build/evidence/desktop-kit-jDGMGk"
proof="$PWD/docs/qualification/dec21/usb-target"
lab="$PWD/_build/evidence/uefi-jDGMGk"
export TMPDIR=/var/tmp AOS_PC99_DISPLAY=1080p AOS_PC99_IPC=survive
unset PAIR_INPUT PC99_BYTES PI5B_BYTES BOOT_KIT BOOT_KIT_SHA256 BOOT_KIT_EXPORT AOS_EFI_PROVISION
(cd "$lab" && sha256sum --strict -c "$proof/media.sha256")
(cd "$kit/boot-kit" && sha256sum --strict -c SHA256SUMS)
work=$(mktemp -d /var/tmp/aos-usb.XXXXXXXX)
dpkg-deb -x "$lab/deps/qemu-efi-aarch64_2025.11-3ubuntu7.4_all.deb" "$work/dep"
(cd "$work" && sha256sum --strict -c "$proof/../installer/firmware.sha256")
export AAVMF_DIR="$work/dep/usr/share/AAVMF"
export GNU_EFI_SOURCE="$lab/deps/gnu-efi_4.0.0.orig.tar.gz"
mkdir "$work/src"
tar -xzf "$GNU_EFI_SOURCE" -C "$work/src" --strip-components=1
export GNU_EFI_INC="$work/src/inc"
make qualification-efi-body
timeout -k 20 300 make qualification-efi-inventory
PAIR_INPUT="$kit/pair" PC99_BYTES=101187072 PI5B_BYTES=108004864 timeout -k 20 1600 make qualification-efi-sized
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=c41ac2f44a0500533b8e76807a5730c9281905233ad661a18f2070279188c5b6
timeout -k 20 1600 make qualification-efi-install
```

Require the export digest to equal usb_writer and differ from
private_pci_fixture. Both extracted EFI/BOOT loaders must match the
corresponding loader events in the outer directory. The pci-fixture
subdirectory records different loaders. Verify all four deny cases
reported transport refusal, zero writes and unchanged comparison.
Require all three USB writes, both desktop boots, the Pi FAT reader
and independent disk digest checks. The positive virtio write and
the injected I/O errors exercise the private fixture only.

### Diagnostic writer without serial

Use the USB-only procedure above. Inspect deny-screen and write-screen
in both the sized and install evidence directories. Each pair of PPM
files (initial and -later) must match its own reviewed hash in
xtask/src/qualification/provision/efi/monitor.rs. Inspect the complete
frames before considering any change to these pins. Firmware builds,
fonts, video modes and resolutions may change the result. The first
frame must show transport refusal for SATA, the second scenario must
show PC99 readback with the persistence warning. Check the corresponding
t0 counters and before/after SHA-256 logs. The USB result must equal
the PC99 receipt. A blank screen, missing result or power-off alone
cannot establish success. Retain the image and logs for diagnosis and
keep uncertain disks out of service.

### Fresh UEFI disk check

Follow [USB-only UEFI diagnostic writer](#usb-only-uefi-diagnostic-writer)
through the GNU_EFI_INC export, using the original USB lab for pinned
dependencies. Use a private sparse-capable filesystem. The new command
does its own writes to disposable regular files and accepts no physical
disk path. The separate reader boots after each writer exits.

```sh
export BOOT_KIT="$kit/boot-kit"
export BOOT_KIT_SHA256=c41ac2f44a0500533b8e76807a5730c9281905233ad661a18f2070279188c5b6
timeout -k 20 1600 make qualification-efi-verify
```

Check the printed evidence directory for result.json, events.jsonl,
verify-screen.ppm, verify-screen-later.ppm, serial logs and verify.img.
Require the [acceptance checks](acceptance.md#fresh-uefi-disk-check)
and compare both loaders against the outer events. The writer events
are in the writer subdirectory. Never substitute either writer loader.
Both firmware architectures use the kit's embedded sparse records.
There is no enrollment on a completed disk. The verifier selects by
exact capacity and refuses ambiguity. Attach only the verifier and a
single dedicated lab target, without concurrent writers. A size match
does not establish disk identity. Keep suspect disks offline and keep
the original source image for comparison. The lab tests open writable
disks so unintended writes can be observed. See the [results and
limitations](dec21/cold-efi/README.md).

### Local Arm execution admission

Use the Linux x86-64 ARM diagnostic build host with clang, LLD,
aarch64-linux-gnu GCC, U-Boot build prerequisites, mtools, dosfstools,
sfdisk and QEMU 10.2.1. Start from a local checkout with dependencies
available offline. ARM_INPUTS can be omitted to fetch the pinned inputs.
The older kit provides build dependencies only.

```sh
set -eu
export TMPDIR=/var/tmp
export ARM_INPUTS="$PWD/_build/evidence/desktop-kit-XD1SPa/pi-inputs"
timeout -k 15 820 make qualification-arm-admission
timeout -k 15 820 make qualification-arm
cargo test --offline -p xtask
make qualification-desktop-write
make test-host policy-check
timeout -k 30 1800 make gate
```

For the new suite require result.json passed and check SHA256SUMS in
the printed arm-admission directory. Review node.serial, exposed.serial
and node-fat.serial using [the criteria](acceptance.md#local-arm-execution-admission).
The negative case intentionally prints a fault and premature execution
failure. Any such line in the ordinary boot fails qualification. The
node-fat.raw disk uses the QEMU payload with virtboot.bin. Only
agentos-pi5b.raw contains the BCM2712 payload. Neither is a cluster
installer. Keep them separate from the standard diagnostic pair and
its automatic writer. Do not put the negative control on removable
media. No writes to a physical device are part of this procedure.

For recovery, quit the emulator, discard the disposable workload state
and boot a fresh verified instance in isolation. Local epochs restart.
A replacement needs external fencing before it can assume ownership
of any existing external resource. No such promotion is supported.

### Arm private IPC and child fault qualification

Use the [local Arm admission](#local-arm-execution-admission) commands
with the [current criteria](acceptance.md#arm-admission-under-ipc-load).
For the current private bundle on madmax, verify files before building.

```sh
set -eu
kit="$PWD/_build/evidence/arm-admission-XZeMt2"
proof="$PWD/docs/qualification/dec21/arm-flood"
(cd "$kit" && sha256sum --quiet --strict -c "$proof/media.sha256")
export ARM_INPUTS="$kit/inputs" TMPDIR=/var/tmp
timeout -k 15 820 make qualification-arm-admission
```

Keep the full evidence directory. Require both normal reports to
match boards/rpi5/admission.caps. Compare any CNode change manually,
including implicit fault and notification slots. Replacing the baseline
to silence a failure would defeat the authority check. The miswired
case must differ and fail the private service check. The exposed case
must report premature execution. Neither can continue to admission.
The crash, raw and service-crash boots must retire the correct pair
and complete the independent successor checks. Node and node-fat
exercise explicit eviction while first is still issuing calls.

The traces include a pending field. It counts extra service denials
relative to completed worker publications, after subtracting three
initial refusals. Zero and one are permitted. One does not distinguish
a delayed reply from a worker stopped before updating the page.
Do not try to resume a retired worker, service or interrupted call.
See [results](dec21/arm-flood/README.md) for failures and limits.

### Private Arm management UART

Run the [local admission commands](#local-arm-execution-admission).
The same suite builds port.img, port.raw and port-boot.bin for QEMU
virt only. Use the loader and disk as a matched pair. Check result.json,
SHA256SUMS, port.system, port-report.txt, port.serial, port-close.serial,
port-fat.serial and events.jsonl in the printed evidence directory.

```sh
sha256sum --strict -c SHA256SUMS
jq -c '.event | select(.operator or .exhausted)' events.jsonl
```

Keep both management and QMP sockets private. Never expose them over
TCP. A failed read, truncated stream or lost response leaves execution
uncertain. Terminate that QEMU instance and confirm exit before any
replacement. Never retry a START across boots or grant external writable
state on this evidence. See the [protocol and results](dec21/arm-port/README.md).

### Arm worker authorization with local quorum

Use a private Linux x86-64 build host with the [Arm port prerequisites](#private-arm-management-uart),
etcd and etcdctl 3.5.16, OpenSSL and free loopback ports. Set
ARM_PORT_IMAGE to the exact port.img from the admission results, or
use the verified madmax package below. The harness creates disposable
local voters. No existing cluster credentials or endpoints are needed.

```sh
set -eu
export TMPDIR=/var/tmp
export ARM_PORT_IMAGE="$PWD/_build/evidence/arm-port-wqiJHU/port.img"
timeout -k 15 150 make qualification-arm-authority
```

Verify the printed result.json and inspect healthy and minority
subdirectories. Compare issue-8.in files byte for byte. Expect one
SUCCESS and one timeout with empty stdout. Inspect both serial logs
and the final STATUS in minority/events.jsonl. Only the healthy control
may resume worker two. See [recorded results](dec21/arm-authority/README.md).

A timeout leaves the decision unknown. Never replay it. The lab tears
down the board and all voters. Verify process exit before starting a
fresh lab. There is no durable replacement or disaster recovery path
for an external workload here.

### Linux Arm authority cleanup

Use the same ARM_PORT_IMAGE and prerequisites as
[Arm authorization](#arm-worker-authorization-with-local-quorum).
Use a short absolute TMPDIR and a local checkout.

```sh
export TMPDIR=/var/tmp
timeout -k 15 180 make qualification-arm-cleanup
timeout -k 15 180 make qualification-arm-authority
timeout -k 20 540 make qualification-cleanup
```

The last command also needs the existing cluster guest inputs.
For the injected scenario require a passing outer result and a
failed inner result with four reaped PIDs, no remaining children
and scratch_removed true. Keep the inner run's serial and event logs.
For ordinary authorization require both the scenario and cleanup to
pass. See [the Linux cleanup results](dec21/arm-cleanup/README.md).

### Recovering Arm grants before dispatch

Use the [local Arm authorization prerequisites](#arm-worker-authorization-with-local-quorum).
The new suite creates a private three-voter lab and a new QEMU instance
per case. It kills only its own voters. Allow space for three local
etcd data directories, and use the pinned direct payload.

```sh
set -eu
export TMPDIR=/var/tmp
export ARM_PORT_IMAGE="$PWD/_build/evidence/arm-port-wqiJHU/port.img"
timeout -k 15 230 make qualification-arm-reconcile
```

Require result.json passed and, on Linux, cleanup.json with zero children
and removed scratch. From the new evidence directory inspect all four
runs with the following commands.

```sh
for case in discard timeout pending claimed
do
  jq -c '.event | select(.decision or .voters_restored or .new_permit != null or .boot)' "$case/events.jsonl"
done
cmp pending/delayed.in pending/issue-9.in
```

In timeout a terminal request timeout is ambiguous. Either the pending
or committed branch may be required. Follow the recorded decisions.
Never delete an issuance or dispatch key to get past an uncertain write.
If the dispatch claim is present leave the slot occupied and stop the
local board. A response lost after START could mean the worker is live.
Do not start a replacement from these receipts. See the
[reconciliation evidence](dec21/arm-reconcile/README.md).

### Arm cold replacement after UART loss

Use the [local quorum setup](#arm-worker-authorization-with-local-quorum),
the same pinned QEMU virt image and a short private local scratch path.
This suite disconnects its own UARTs, kills and restarts disposable
voters and forcibly kills two successive local QEMU processes. No external endpoint is used.

```sh
set -eu
export TMPDIR=/var/tmp
export ARM_PORT_IMAGE="$PWD/_build/evidence/arm-port-wqiJHU/port.img"
timeout -k 15 230 make qualification-arm-fence
```

Require a passing result.json and, on Linux, a clean cleanup.json.
In the printed directory inspect the source and replacement serial
logs alongside these records.

```sh
for case in partial start stop claimed active crash crash/repeat
do
  jq -c '.event | select(.decision or .transport_lost or .bound_pid or .takeover_denied or .waited_pid or .replacement_pid)' "$case/events.jsonl"
done
```

If a UART reply is incomplete, never send the command again. Stop
admission until the supervisor can confirm exit using its own child
handle and the controller can commit or confirm the matching exit
record. Do not manually clear dispatch records or infer exit from
a paused board, a dead socket or a PID reported by a caller. Failed
runs must retain their evidence. There is no external resource
takeover procedure for physical nodes in this profile.
Expect seven cold replacements in this checkout. In claimed and active,
require operator death by SIGKILL and a separate live QEMU process
before pausing. Confirm zero replies before START in claimed, at least
4096 in active, takeover refusal while paused and exit before admission.
See [operator loss](dec21/arm-operator/README.md). In the crash case
compare crash/events.jsonl with crash/repeat/events.jsonl. The first
replacement PID must be the next waited PID. The second election must
advance from the first restored term. Require a distinct third boot
token and stable retirement. See [original UART trials](dec21/arm-fence/README.md)
and [consecutive crashes](dec21/arm-repeat/README.md). The older portable-zaPwAK
archive has the earlier single-replacement case. Use portable-vJSp6m
for consecutive crashes and operator loss.

### Expanded portable cluster kit

The Linux x86-64 kit updated for [issue 454](https://github.com/jordanhubbard/agentos/issues/454)
is private emulator media. It does not install onto the target machines.
Use a local build checkout, an offline Cargo cache, GNU tar, strip and
zstd. Follow the [existing disk kit prerequisites](../../boards/qemu-aarch64/LAB.md).
LAB_MEDIA_ROOT must contain the reviewed desktop-kit-jDGMGk,
armvirt-managed-NBWfvm and armvirt-zpq2Mm inputs. For LAB_ARM_MEDIA
use the printed evidence directory of make qualification-arm-admission
with port.raw and port-boot.bin. The following example uses the retained
build inputs on madmax.

```sh
set -eu
export LAB_MEDIA_ROOT=/mnt/ubumeh-sources/Src/madmax/agentos/_build/evidence
export LAB_ARM_MEDIA="$HOME/.cache/agentos/next.ftY9dNpZ/period/preflight/v5/_build/evidence/arm-admission-V8L4LQ"
make qualification-portable-cluster-kit
```

The original make qualification-portable-kit still packages the older
disk profiles without the admission pair. Never collect a live expanded
PC disk, writable guest overlay, credentials or evidence tree.

To run the retained build, use a trusted copy of this checkout and
a short private local directory on Linux x86-64.

```sh
set -eu
root=$PWD
archive="$root/_build/evidence/portable-vJSp6m"
(cd "$archive" && sha256sum --strict -c "$root/docs/qualification/dec21/arm-operator/archive.sha256")
stage=$(mktemp -d /var/tmp/aos.XXXXXXXX)
tar --zstd -xf "$archive/agentos-lab.tar.zst" -C "$stage"
cd "$stage/agentos-lab"
sha256sum --strict -c SHA256SUMS
sha256sum --strict -c MEDIA.sha256
unset ARM_PORT_IMAGE
export TMPDIR=/var/tmp AOS_PORTABLE_LAB=1
timeout -k 15 230 ./agentos-lab qualify arm-fence
```

Run the remaining commands in LAB.md inside the archive. Preserve
the printed result directories and require the [recorded acceptance
conditions](acceptance.md#portable-arm-worker-media). If an input
differs, discard that extraction and verify the trusted archive again.
Never replace the trusted digest with one from an unverified copy.

### Expand the reviewed admission archive

Use a private Linux x86-64 checkout with the desktop and Arm emulator
tools and 60 GB free on local scratch. Keep the archive private. From a
clean shell with no kit, disk, DTB or pair selectors set, run

```sh
TMPDIR=/var/tmp timeout -k 15 650 make qualification-admission-disks \
  ADMISSION_ARCHIVE="$PWD/_build/evidence/admission-3ekKwy/agentos-hp-pi5b-admission.tar"
```

The path can point to another regular copy of the same reviewed bytes.
The host snapshots the 5,488,640-byte file before checking its
[digest](dec21/admission-kit/archive.sha256). It extracts only the kit
and emulator DTB from the verified copy, checks the enrolled inner
manifest and runs SD export. No user-provided checksum can enroll a
replacement. Use the separate build workflow below for other images.

Use the printed evidence path as `result`. Require a successful command
and verify the receipt and the independently recorded disk hashes.

```sh
proof="$PWD/docs/qualification/dec21/admission-kit"
jq -e '.passed and .cleanup.scratch_removed and (.cleanup.owner_lost == false)
  and .cleanup.children_remaining == 0 and .evidence.survivor
  and .evidence.sd.board_refused and .evidence.sd.write_operations == 0' "$result/result.json" &&
  (cd "$result/raw-disks" && sha256sum --strict -c "$proof/disks.sha256")
```

The 8 GB pc99.raw and 16 GB pi5b.raw files are diagnostic images.
The emulator refuses to execute the Pi 5 payload on Pi 4. Physical boot,
deployment and cluster membership remain separate gates.

### HP and Pi admission media

For the frozen compact diagnostic kit, run the [read-only input preflight](dec31/compact-media/) before QEMU rehearsal. Keep the automatic EFI writer off physical machines.

For the [v0.9.0 diagnostic payloads](dec26/boot-media/), use the
host tooling containing the Pi SDK selection and PC99 provisioning
updates from issues #533 and #534. The original tag predates these
builder fixes. Keep the kit private. The optical image for testing
is `pair/diagnostics/agentos-pc99.iso`. Never package the negative
control from the pc99 build directory. The independent SSH management
environment remains separate. These disks cannot install an operational
cluster.

For [EFI and SSH qualification](dec26/efi-management/), set
`MGMT_PROFILE=release09` only with the raw install.img from the exact
reviewed v0.9.0 kit. The [combined diagnostic build](dec27/integration/)
packages the Full HD survivor without root module debug sections and
uses `MGMT_PROFILE=compact` with its own reviewed raw writer. A fresh
kit can have a different GPT identity and receipt. Check its manifest
against the specific enrollment before the EFI steps. Leave the profile
unset for the legacy compressed writer. All automatic writers are for
disposable QEMU files only.

For an [Arm virt cold boot from the disk just written](dec31/arm-installed/),
run `MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-arm-installed`
with the pinned Arm payload, EFI headers and management dependencies.
The private writer has a separate tag. Keep the Pi disk readback and
physical Pi boot as independent checks.

With ARM_INPUTS set, run `make qualification-pi-sdk` to check the
standalone board tools against a conflicting SDK path. SEL4_SDK
selects the outer agentOS build. The Pi tools obtain their own
Microkit SDK from the verified archive.

For the exact enrolled compact diagnostic kit use the same prerequisites
and run `make GUEST_OS=none qualification-compact-kit`. To repeat just
the disk and archive stages from an existing compact admission build,
use `PAIR_INPUT="$build/pair" make GUEST_OS=none qualification-rebuild-compact`.
Both commands publish `boot-kit` under a new evidence directory only
after pinned rehearsal. Check the new result.json for this run's timing.
The transported provision.json retains the original enrollment timing.
These replicas share disk identifiers. Keep them in separate disposable
QEMU environments. See [checks and EFI commands](dec28/compact-rebuild/).

Use the Linux x86-64 desktop build environment and pinned ARM_INPUTS
from the earlier kits. Allow at least 60 GB free on local scratch.
Build from the repository root. Keep the evidence directory printed
by xtask as the absolute path in `build`. Confirm the guardian passed
and removed its scratch before copying any output.

```sh
export TMPDIR=/var/tmp AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout -k 15 950 make qualification-admission-kit
```

The build runs the admission scenario including both the direct and
FAT QEMU virt tests. Only the rpi5b_2gb image is selected for the Pi
disk. For local replay after inspecting the build, record its manifest
digest independently. GPT identifiers and receipt timings can change
on rebuild. For transported media use the trusted digest published
with that specific kit. Never trust a digest supplied only by a sender.

```sh
export BOOT_KIT="$build/boot-kit"
export AOS_SD_DTB="$build/pair/arm/raspi4b.dtb"
export BOOT_KIT_SHA256=$(sha256sum "$BOOT_KIT/SHA256SUMS" | cut -d' ' -f1)
BOOT_KIT_EXPORT=sd timeout -k 15 650 make qualification-rehearse
```

Require the new result to pass with zero children remaining, no owner
loss and scratch removed. In its raw-disks directory run
`sha256sum --strict -c SHA256SUMS`. The wrong-board emulator must stop
at U-Boot. Never copy raspi4b.dtb onto the card. The HP image needs
UEFI and Full HD output. These sizes are test geometries only.
No device write, installed cluster membership or physical boot is
authorized or established by these commands.

For the [reviewed admission archive](dec21/admission-kit/README.md),
follow the [disposable USB installation and cold reader tests](dec21/admission-efi/README.md).
Only the named manifest is enrolled for these admission tests. A rebuilt
pair with new GPT IDs needs independent review. The private writer is
automatic and must stay off physical machines.

### Build a portable admission lab

Use a private Linux x86-64 checkout with the offline Cargo cache,
resolved workspace lockfile, GNU tar, strip and zstd. Use the same
LAB_MEDIA_ROOT and LAB_ARM_MEDIA as for the previous portable cluster
kit. This variant replaces the desktop-kit-jDGMGk requirement with the
reviewed HP and Pi archive. With the retained inputs on madmax, run

```sh
base=/mnt/ubumeh-sources/Src/madmax/agentos/_build/evidence
LAB_MEDIA_ROOT="$base" \
LAB_ARM_MEDIA="$HOME/.cache/agentos/next.ftY9dNpZ/period/preflight/v5/_build/evidence/arm-admission-V8L4LQ" \
ADMISSION_ARCHIVE="$base/admission-3ekKwy/agentos-hp-pi5b-admission.tar" \
make qualification-portable-admission
```

The printed directory contains agentos-lab.tar.zst and its SHA-256.
For a new local build record this digest independently. For a retained
build verify against its own trusted receipt before extracting. Use
a short private directory and follow the bundled
[LAB.md](../../boards/qemu-aarch64/LAB.md) with 60 GB free. No source
checkout or Cargo is required at runtime. Keep both archives internal.
A media mismatch requires restoring the reviewed pair and repeating
from a fresh extraction. The legacy target remains restricted to the
earlier desktop. See [trial evidence](dec21/archive-lab/README.md).
With the admission build, keep ARMVIRT_BOOT_DIR set to the extracted
empty profile through [cold membership restart](dec26/portable-cold/).
Switch to managed only for the guest scenarios. A failed restart leaves
its own evidence directory. Preserve it and start a fresh disposable run.

### SSH during installation and after boot

Exercise the [USB installer over SSH](dec31/usb-ssh/) with
`make GUEST_OS=none test-management-usb` on a KVM host. This creates
new virtual disks only and requires the small diagnostic image pair.

Follow the [management build and operator procedure](dec21/management/README.md).
The SSH session lands in a private Linux VM with root privileges. Open
the corresponding diagnostic link before target boot. Terminate the
management VM and rotate credentials at the transition to runtime.
For 8 GB PC and 16 GB Pi archives use the [compressed upload procedure](dec31/usb-full/)
and `make GUEST_OS=none test-management-usb-full`. Both tests attach
only newly created files to QEMU. Physical installation remains separate.
The [private UEFI preparation image](dec31/usb-boot/) boots its own
Linux installer from virtual USB. Run `make GUEST_OS=none test-installer-usb`
for SSH and local keyboard coverage and `test-installer-console` for a
disconnected screen and keyboard check.
For the emulator-only PC99 and Arm virt workload images use the separate
[USB placement procedure](dec31/usb-pair/). It includes lost-result and
offline journal tests. Keep the Arm virt disk off Raspberry Pi devices.

For a PC with no firmware UART, the [display qualification](dec31/ssh-display/)
uses a dedicated manager session for screen snapshots. Use installer
or runtime only. Never attach a target UART, second producer or debugger
to the same channel. The capture host keeps monitor authority. Supply
a complete, trusted 1920×1080 binary PPM file on that host. An HDMI
capture source for physical machines remains unqualified.

Use a new private archive directory. Set MGMT_OUT to the running
manager's private directory on the capture host. Set MGMT_IDENTITY,
MGMT_KNOWN_HOSTS and MGMT_PORT as for management-read. Set MGMT_MANAGER
to the expected manager boot UUID from the independently pinned SSH
session. Transfer the sender receipt over a trusted path if the operator
and capture host are separate. Both the raw file and archive expose
all visible screen content. Restrict retention and access accordingly.

```sh
set -eu
umask 077
snap=$(mktemp -d /var/tmp/aos-display.XXXXXXXX)
unset MGMT_PREVIOUS MGMT_PREVIOUS_SHA256
MGMT_PPM="$source_ppm" make -s GUEST_OS=none management-send-display >"$snap/sent.json"
export MGMT_DISPLAY_SHA256=$(jq -er .packet_sha256 "$snap/sent.json")
export MGMT_ARCHIVE="$snap/first.frame"
make -s GUEST_OS=none management-read
MGMT_PPM="$snap/first.ppm" make -s GUEST_OS=none management-extract-display
```

Complete each read and extraction before sending again. For the next
read set MGMT_PREVIOUS to the previous successful frame path, refresh
the packet pin and use new output filenames. A sender receipt only
confirms local submission. If SSH read a partial packet, preserve it
and repeat the read to a fresh path with the same previous cursor and
same pin, without sending again. Stop on loss, manager change or an
uncertain send. Start a new isolated session before resuming. No image
can establish current liveness or justify replaying a control command.

For a [two-target installation rehearsal](dec31/installed-pair/), use
`make GUEST_OS=none qualification-installed-pair` with private QEMU
storage. This test deliberately stops the PC99 emulator while the Arm
worker tests run. Use the paired replay target to verify the archived
session and restart records. No physical disks may be supplied.

For [placement of one diagnostic progress job](dec31/arm-placement/)
use `make management-place` with the enrolled private manager inventory
in MGMT_POOL. Require exclusive control of a fresh target and manager.
A successful job retires worker 1 and consumes sequences 1 through 6.
Never retry an uncertain dispatch or redirect it to another member.
The progress claim is local to one manager boot. Never clear it to
recover capacity. Fence the target, preserve receipts, reconcile state
and enroll a new manager for a fresh target boot.

Rebuild the arm-runtime management initrd for the [monotonic
progress interval](dec31/arm-interval/). The manager waits at least
500 ms between the first progress reply and the next STATUS. A clock
error or insufficient progress requires fencing even when STOP was
sent. Preserve stderr, the manager ID and request ID. Reconciliation
does not repeat the timed operation.

For a missing SSH receipt on the updated diagnostic managers, preserve
the original MGMT_POOL and the MGMT_MANAGER and MGMT_REQUEST printed on
stderr before submission. Fence against additional work. Set those exact
values and run [`make management-reconcile-arm`](dec31/arm-reconcile/)
or [`make management-reconcile-pc`](dec31/pc-reconcile/) for the original
job. These operations inspect historical evidence without dispatch.
An unavailable manager, uncertain channel, missing receipt or validation
failure leaves the outcome unresolved. Success cannot establish current
liveness or grant permission to reuse a worker. Keep the control lock
and claim intact and never guess a new command sequence.

A [PC SSH timeout](dec31/pc-timeout/) can occur before a grant or
after the entire job has finished. A timeout alone cannot distinguish
them. Keep the original manager alive and preserve its console. On
the same pinned boot, repeat only the read-only inspection with the
same request ID. Compare the returned challenge with the single grant
and terminal survivor log. An empty claim can also result from a
crash between sending and recording, so even an empty claim requires
fencing. A later confirmation cannot erase a missed deadline.

For [operator-side history](dec31/manager-history/), create a persistent
private directory (0700) and export its absolute path as MGMT_JOURNAL
**before** submission. Use a local Linux filesystem supporting O_TMPFILE
and hard links through procfs. The [publication test](dec31/manager-publication/)
uses ext4. Unsupported storage fails closed. Before first use, set
TMPDIR to a private scratch directory on the same mount, outside the
journal, and run `make GUEST_OS=none test-management-place`.
Keep MGMT_JOURNAL set for live reconciliation. Save the
boot ID and request ID separately. With those MGMT_MANAGER and MGMT_REQUEST
values, run `make GUEST_OS=none management-history-arm` or
`make GUEST_OS=none management-history-pc`. Neither needs MGMT_POOL.
A historical receipt confirms a recorded result only. If only the intent
survives, use live reconciliation with the original manager if available.
Otherwise preserve the unresolved record and fence independently. Never
delete entries to unlock work, retry under another ID or infer nonexecution
from missing files. Monitor space and back up the directory privately.

The [private Linux QEMU watchdog](jan01/primary-fence/) pairs one owned
Arm process with one manager before the target runs. Use
`make GUEST_OS=none test-primary-auto-fence` for this scenario. It stops
the target on manager exit and requires a successful reap before
replacement. Ordinary SSH submissions do not arm it. A lost connection,
a hung manager or a remote machine still requires independent fencing.

If the operator lost the IDs, stop concurrent submissions and reconciliation
against this journal. From the trusted operator account run
`make -s GUEST_OS=none management-journal-list` with just MGMT_JOURNAL
set. Check success and parse the complete JSON array before using any row.
The [offline inventory](dec31/manager-inventory/) lists the recorded job,
manager boot ID and request ID. An `unconfirmed` row needs reconciliation
or independent fencing even when another job on the same boot completed.
Preserve unexpected files and inspect a private backup on errors. The
inventory supports up to 4096 requests. Individual history lookups remain
available for larger journals.

Within a runtime role, follow the [target restart procedure](dec31/managed-reboot/).
Stop control traffic and preserve the management cursor. Confirm the
old instance is fenced before accepting a new boot. Never retransmit an
unconfirmed command or infer target continuity from the SSH connection.

If a [snapshot reports collector unavailable](dec31/collector-stop/),
keep the last verified cursor. Treat the interval as unknown. Check
the independent management shell, logger process state and private
diagnostic link. Do not use an empty file as evidence of idle time.
After recovery resume from the last verified frame on the same
management boot and inspect skipped bytes. Preserve the old archive
if the manager rebooted and start a fresh one. Never replay control
commands to test whether the console is working.

Use [management-watch](dec27/management-watch/) for bounded SSH
monitoring. Use a new archive and cursor for each manager boot.
Use a private directory on the Linux management host with procfs mounted.
The reader refuses a symlink as the archive directory. If the directory
changes during a watch, stop and verify the original directory before
[resuming](dec28/console-archive-pin/) from its last complete frame.

The [Arm control helper](dec31/arm-control/) checks receipts against the
two-worker admission state machine. Exit 4 means START was granted but
the worker was already retired at observation. Treat inconsistent
replies as uncertain execution. Do not replay or guess the next sequence.
The [interrupted exchange guard](dec31/control-loss/) blocks further
helper commands on that manager. Preserve the console and operator
logs. Never remove or truncate /run/node.lock to resume. Fence the
target independently, reconcile possible side effects, discard the
old channel and enroll a fresh manager for a confirmed fresh target
boot. Apply this procedure for an ambiguous SSH disconnect even
when the manager has no marker. Obtain approval before physical actions.

In the [disposable Arm restart test](dec31/arm-late/), preserve
`late-read.json` with `late.partial` or `late.received`. The first
file separates the remote reader's exit status and declared size from
the locally received byte count. A missing header leaves the remote
outcome unknown. Only `late.bin` has passed the STATUS 14 comparison
against STATUS 13. Even a valid late reply leaves the guard in force.

For a separate serial source see [receive-only input](dec31/serial-input/).
Use a dedicated management instance and private channel. The tested
source is a Linux PTY. No firmware console path has been qualified.

#### Two diagnostic jobs through one inventory

See the [PC99 admission procedure](dec31/pc-admission/) for the
private QEMU scenario. Use fresh manager boot IDs and pinned keys
in the [ordered inventory](dec31/arm-placement/). Only a pc-runtime
manager can accept `make management-place-pc`. Launch the manager
before PC power-on and submit during that boot. Ordinary runtime
remains read-only. The separate arm-runtime manager accepts
`make management-place`. Neither command transfers executable code.
A missing receipt leaves execution uncertain. Retain both captures,
isolate and stop the disposable VMs, then provision new boot IDs and
keys. Do not clear a claim, reissue after reconnect, or infer fencing
from a closed SSH session. This lab provides no HP USB console path.

#### Verify a recorded watch before resuming

Keep the JSON lines from `management-watch` on separately protected
storage outside the frame directory. Each successful line includes
`archive_sha256` covering the watch through that frame. Treat the
metadata and digests as private. Stop recording and keep the directory
unchanged during the [offline audit](dec28/console-audit/). The command
needs Linux procfs and the same user, with no manager or SSH credentials.
Use the original sample count, the archive's absolute path, and the
same MGMT_PREVIOUS frame used at watch startup, if any.

For a ten-sample watch started without a previous frame, set the
trusted digest from the tenth saved line. Use a private work directory.

```sh
umask 077
unset MGMT_PREVIOUS MGMT_PREVIOUS_SHA256
export MGMT_ARCHIVE="$work/watch-a" MGMT_SAMPLES=10
export MGMT_ARCHIVE_SHA256="$(jq -er 'select(.archive_sha256) | .archive_sha256' "$work/trusted-final.json")"
make -s GUEST_OS=none management-audit >"$work/audit.json" || exit 1
jq -e '.pin_verified and .skipped == 0' "$work/audit.json" || exit 1
export MGMT_PREVIOUS="$MGMT_ARCHIVE/$(jq -er .last "$work/audit.json")"
export MGMT_PREVIOUS_SHA256="$(jq -er .last_sha256 "$work/audit.json")"
unset MGMT_ARCHIVE_SHA256
MGMT_ARCHIVE="$work/watch-b" make -s GUEST_OS=none management-watch
```

The last step uses the original SSH environment and interval. The
resume pin checks the exact bytes read before opening the connection.
It does not revalidate earlier frames. Each input frame must be regular,
owned by the operator, inaccessible to group and others, with one link.
The audit checks exactly the requested files 000 onward, including
empty samples. Extra files, missing numbers, a changed boot or an
incorrect digest cause a nonzero exit without a cursor.

After interruption, preserve the directory first. If only a prefix was
published, use its exact length and corresponding saved digest. Record
the incomplete watch separately. A positive `skipped` count means
console history was lost. On a fresh watch it includes bytes discarded
before the initial read. On a resumed watch it starts at the previous
cursor. Without MGMT_ARCHIVE_SHA256, the command reports structural
consistency with `pin_verified=false`. Never use a digest recomputed
from suspect files to establish their authenticity.

### Installed enrollment and voter restart

Follow the [pinned disk procedure](dec23/enrollment/README.md).
The commands start a fresh private authority. Do not use a new lab to
overrule a previous owner's fencing state.

### Independent installed launcher restart

Use [the cold supervisor procedure](dec23/cold/README.md) for
`make qualification-installed-cold`. Never clear a durable reservation
on lease expiry alone.

### Intel installed-distribution tests

For supervised withdrawal of old NBD clients, use the [EFI fencing procedure](dec24/efi-fence/README.md). Both firmware variables are required before installation.
For disk-only guest boot, follow the [EFI setup and controls](dec24/disk-efi/README.md) for the extra GRUB, mtools and FAT dependencies.
For pinned SSH, package upgrades and optional cold disk transfer, use the [EFI session procedure](dec24/efi-transfer/README.md). Keep the retired and received images private.

Use the [disk and session receipts](dec23/guest-disk/README.md) to
distinguish each stage. Run from an initialized checkout on Linux with
nested Intel KVM, the pinned OVMF and absolute paths in NIXOS_MEDIA_ISO and ROCKY_MEDIA_ISO.
Use a private workspace with at least 40 GiB free for each concurrent
run, a distinct checkout for each build and a local executable TMPDIR.
Keep all raw images private. They contain host secrets and test state.

Install xorriso, QEMU x86, OpenSSH client, curl, e2fsprogs, GNU coreutils,
tar, xz, squashfs-tools and Bubblewrap with user namespaces available.
NixOS fetches release expressions and binary cache inputs. Rocky's
session fetches one pinned earlier RPM from the Rocky vault on the host.
The installer VM has no network. Session traffic uses loopback SSH
and the isolated guest network. Never attach a physical device.

```sh
export TMPDIR=/var/tmp
timeout -k 20 2500 make qualification-rocky-disk
timeout -k 20 2500 make qualification-nixos-disk
timeout -k 20 2700 make qualification-rocky-root
timeout -k 20 2700 make qualification-rocky-efi
timeout -k 20 3600 make qualification-nixos-root
timeout -k 20 3600 make qualification-nixos-efi
timeout -k 20 3600 make qualification-rocky-session
timeout -k 20 4200 make qualification-nixos-session
```

Each run emits its evidence directory. Inspect result.json including
cleanup, events.jsonl, per-stage logs, console and terminal transcripts.
A successful scenario.json with a failed or missing final result is
incomplete. Keep failed directories for diagnosis. Retry with a fresh
image and credentials. Never publish raw disks, key material, packet
captures or complete unreviewed transcripts.

A clean offline checkout without a lock could not resolve the cached
spin versions. In a fresh checkout use the [tested dependency
snapshot](dec23/guest-disk/qualification.lock) before the first Make
command. Preserve existing working locks in other checkouts.

```sh
test ! -e Cargo.lock && cp docs/qualification/dec23/guest-disk/qualification.lock Cargo.lock
cargo fetch --locked
cargo test --locked --offline -p xtask
make test-host policy-check qualification-desktop-write
make test-x86-config-host test-x86-acpi-host test-x86-acpi-loader-host
make gate
```

For the three-wave serial stress test, see [short-period pressure](dec24/peer-pressure/README.md).
For committed receiver loss before storage grant, see the [cold recovery procedure](dec24/live-cold/README.md).

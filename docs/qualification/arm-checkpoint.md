# ARM media, guest export and large initrd qualification
See [Intel CPU admission and Rocky boot](rocky.md) for the updated distribution boundary.

The [later v4 import lab](receiver.md) supersedes the v2 export and
no-import status below. The full board stream is still required to resume.

December 20, 2026 · local lab. Use the [runbook](runbook.md) SDK, toolchain,
isolated Linux workspace and firmware pins. The selected [receipts](dec20/)
include failures. Rebuild in a short private checkout. Generated evidence goes
to `_build/evidence/<suite>-*`. Do not upload raw dumps or developer credentials.

## ADR · keep board bring-up separate from the production descriptor

The previous Pi makefile selected a Pi 4 target. The root task and device
drivers still assume the QEMU virt memory and interrupt map. An alias or
a copied ELF cannot safely authorize BCM2712 devices. Ordinary
`make build BOARD_NAME=rpi5` now stops. The old raw-device script is retired.

```text
QEMU virt -> loader.elf + signed agentos.img -> seL4 -> root -> native PDs
Pi SD -> firmware + Pi 5B DTB -> U-Boot -> Microkit image at 0x10000000
QEMU virt -> separate Microkit diagnostic at 0x70000000
QEMU virt -> qemu_arm64 U-Boot -> virtio disk -> FAT -> same diagnostic
    diagnostic seL4 -> Microkit monitor -> worker --PPC--> active observer
                                             <--reply--   private log ring
                              reader and writer --fault--> observer
                              successor --PPC (channel 1)--> observer
                              observer --notify after worker fault--> successor
                              collector --read PPC (channel 2)--> observer
                              spinner --counter page (RO to observer)--> observer
```

Use `make qualification-arm` on Linux x86-64 with the four-board agentOS SDK
and the usual QEMU prerequisites. Additional tools include curl, GNU tar,
sha256sum, clang, lld, aarch64-linux-gnu GCC and binutils, flex, bison, m4,
bc, OpenSSL and GnuTLS development headers, dtc, sfdisk, mtools and
dosfstools. Use an executable temporary filesystem. For offline rebuilds
set ARM_INPUTS to an absolute directory matching [inputs.sha256](../../boards/rpi5/inputs.sha256).
[media.mk](../../boards/rpi5/media.mk) pins URLs, verifies bytes before use,
and builds only regular files. The two builds use different SDKs.
With relocatable packages, point BISON_PKGDATADIR at the installed
share/bison directory and M4 at its executable. Use a consistent host
development toolchain. Mixing an incomplete private libcrypto directory
with system libraries caused a static link failure in fit_check_sign.

### Loading the diagnostic from a disk

The ordinary ARM and pair targets build two independent configurations
from the same pinned U-Boot 2024.07 archive. Only rpi_arm64_defconfig
goes on Pi media. Both default boot commands derive the exact payload
length and digest from their own Microkit image. The build rejects
empty or larger than 16 MiB images. It checks the generated command
and requires ENV_IS_NOWHERE and disabled USE_PREBOOT. This removes the
saved environment and the default Pi preboot command that enumerated PCI
and started USB. Firmware and U-Boot can still initialize devices.

[fatload](https://docs.u-boot.org/en/v2024.07/usage/cmd/fatload.html)
requests at most the expected size plus one byte. A short or oversized
file must fail the exact length test. A same-length file must pass
[hash -v](https://github.com/u-boot/u-boot/blob/v2024.07/cmd/hash.c)
against the compiled SHA-256 before go. The digest and payload reside
on the same removable medium. This catches mismatched builds or damage
under trusted firmware. An operator with console access can run other
commands. Replacing U-Boot or booting old media bypasses this protection.

For virt the harness uses qemu_arm64_defconfig as
firmware and a private disk derived from the 96 MiB FAT image. It
removes agentos.img and creates variants with the exact virt payload,
one bit changed in the middle or 512 bytes appended. It reads back the
positive copy, then boots QEMU with a read-only virtio PCI disk.
No QEMU loader injects a kernel for these four boots.
The firmware scans virtio and uses fatload on device 0,
partition 1. A successful read must report the expected length and
jump to 0x70000000. The loader must report EL2 and the worker must
complete within five host seconds. With the file absent the firmware
must report refusal and return to its prompt without jumping. The other
controls require hash and length refusal respectively, with the expected
read counts and no jump.

Compare the source image hash before and after. The disposable copies
still contain Pi-specific files, but virt uses the separate firmware
via -bios. Only the firmware uses the disk. The diagnostic PDs receive
no hardware access. This checks MBR and FAT loading with a different
board, transport and load address. Pi firmware selection, MMC, the
0x10000000 jump, UART, DMA safety and persistent installation remain
unqualified. There is no hardware root of trust in this experiment.

### Pi SD rejection on another board

The December 21 update adds a [separate SD test](../../xtask/src/qualification/arm/sd.rs)
to qualification-arm, qualification-pair and kit builds. Require
QEMU with raspi4b support (tested 10.2.1). The build extracts the
actual U-Boot from the Pi FAT readback, supplies the upstream Pi 4B
DTB built alongside it, and connects AUX serial. Each QEMU instance
gets a private SD snapshot. This QEMU version rejects a read-only
SD device. The test pads the private 96 MiB file to 128 MiB for the
SD model and leaves its partition boundaries intact. It compares
the underlying file and original image digests after QMP quit.

Require one MMC0 boot, the exact 2813332-byte read, payload match,
board refusal and prompt. The changed image must print both the
corrupted and expected hashes. Missing and oversized images must
report load and length failures. In all cases reject any jump, abort
or restart. The test bypasses VideoCore firmware and config.txt.
The Pi 4B DTB is for QEMU only. Retain the BCM2712 DTB on Pi 5 media.
See [evidence](results.md#pi-board-selection-and-refreshed-diagnostic-disks).
The old Pi image hash in the December 20 results is historical.
Provisioning and rehearsal now require the board-checked image.

### Board scope

* Native AArch64 uses the [agentOS SDK](sdk.sha256) release, one Cortex-A57
  under TCG, 2 GiB, EL2, MCS, GICv2, no guest. Use agentos.img and loader.elf
  together. [arm.rs](../../xtask/src/qualification/arm.rs) records the exact
  invocation and requires signature, logging, serial and boot checks before
  QMP quit. These files are for QEMU only.
* Both diagnostics use upstream [Microkit 2.3.1](https://github.com/seL4/microkit/releases/tag/2.3.1)
  debug kernels. The [composition](../../boards/rpi5/probe.system) grants
  separate worker and successor call channels at the observer.
  Priorities are 104 (observer), 99 (worker), 98 (successor), 97 (collector). No agentOS
  root, guest, assigned device, guest payload, NIC or cluster agent.
  Two negative children test memory permissions. The observer validates
  fault origin, direction and length. A third child consumes CPU.
  The worker requires exact replies
  to 128 calls, rejection of a zero-length request and a replay, and one
  truncated write. Debug output and monitor are trusted. No verification
  result transfers to this configuration.
* Pi board rpi5b_2gb uses BCM2712, one node, 54 MHz timer, MCS, ARM
  hypervisor support, GICv3 and SMMU disabled. Limit testing to Pi 5B with
  at least 2 GiB and the SDK's initial 2 GiB mapping. The 96 MiB MBR/FAT32
  agentos-pi5b.raw contains its own diagnostic agentos.img. It passed
  partition verification, FAT checks and full file readback. Both builds
  produced SHA-256 `a4622296c6fe941a4d74be9da8ddd1eb568b98266be935b5d233ddba25e37b68`.
  The two native pairs had different digests across source/build variants.
  Check the adjacent SHA256SUMS before use.
* Follow [seL4 Pi 5](https://docs.sel4.systems/Hardware/Rpi5.html)
  and [U-Boot 2024.07](https://github.com/u-boot/u-boot/tree/v2024.07)
  rpi_arm64_defconfig. CONFIG_OF_BOARD uses the firmware DTB. The upstream
  fallback names BCM2711, so verify the detected board and firmware tree on
  first boot. Keep the exact U-Boot source, generated uboot.config and build
  recipe with any redistribution for GPL compliance. Keep the pinned
  Raspberry Pi firmware licence with its binaries. These inputs retain
  their own terms. Requalify firmware, SDK and toolchain changes.

### Physical gate still blocked

The intended Pi 5B has no authorized test card or physical capture yet. This is removable diagnostic media, with no installer
or persistent configuration. No disk or EEPROM changes were performed.
Before writing a card, inventory a dedicated spare and its stable device
identity, prepare an exact write, readback, impact and recovery plan, then
obtain authorization. Preserve the known-good card. Use a separate 3.3 V
debug adapter on the [Pi 5 debug UART](https://www.raspberrypi.com/documentation/computers/configuration.html#configuring-uarts)
at 115200 8N1. Start capture before applying power. Record board revision,
RAM, EEPROM version, DTB, card hash, adapter and operator. Verify U-Boot
loads mmc 0:1 after its two-second countdown. Require `RPI 5 Model B (`,
`AOS payload matched` and `AOS Pi 5B selected` before
the jump at 0x10000000, observer ready,
the two memory stops, worker entry, spinner stop, retirement, worker
write fault, successor claim and
`agentOS ARM rpi5b_2gb PASS calls=128 denied=2 lost=1` within 120 s on
three cold boots. Preserve each log separately.

```sh
make qualification-pi5-capture PI5_ASSET="$asset" PI5_CAPTURE="$log"
```

For the [admission kit](dec21/admission-kit/README.md), keep the same
capture procedure and three independent cold boots. Select the workload
explicitly for each closed, regular UTF-8 serial file below 16 MiB.
Use the actual file path, without symlinks.

```sh
make qualification-pi5-capture PI5_PROFILE=admission PI5_ASSET="$asset" PI5_CAPTURE="$log"
```

This profile expects a 2825196-byte read, Pi selection and the jump,
both passive services before first resume, at least 4096 flood replies,
eviction, second resume, cross-write retirement, consistent frozen
counts and the stable-capacity PASS line. It rejects probe records.
Omitting PI5_PROFILE selects the original probe. See the
[parser controls](dec21/admission-capture/README.md).

Only ordered serial syntax is checked. Independently verify time, provenance
and detected platform. On failure power down and return to the original card.
Do not attach tenant networks or workloads. Next require RP1 interrupt and
DMA containment, reset, storage, NIC and driver ownership evidence before
placing any work. Intel PC99 media and acceptance remain in the runbook.
A mixed fleet must schedule by ISA and machine model. No ARM to Intel
execution migration is supported.

## ADR · separate guest diagnostics from board execution transfer

```sh
make qualification-checkpoint
make qualification-checkpoint-abort
# Optional on an isolated encrypted workspace with approved retention
make qualification-checkpoint AOS_KEEP_CHECKPOINT=1
make qualification-handoff
make qualification-failures
```

Allow at least 2 GiB of private temporary space plus guest builds. One
Buildroot guest, one vCPU, 512 MiB at GPA 0x40000000, QEMU 10.2.1 virt-10.2
A57 TCG with 2 GiB on each side. A separate QEMU hub and local HTTP peer
stay alive. No bridged network, physical disk or remote capability transfer.

```text
operator -> CC handle 0 -> VMM removes guest SC and pauses virtual time
root frame list + VMM registers and queues -> VMM-only diagnostic page
trusted host -> stop board -> QMP physical reads -> private CPU/device/RAM files
guest vda -> libvmm -> blk_virt -> driver -> source.raw
source.raw -> verify staged copy -> target.raw on paused destination
QEMU board stream -> paused receiver -> reap source -> fsync receipt
                  -> run receiver -> fresh CC authentication -> resume guest
```

[Root](../../kernel/agentos-root-task/src/main.c) allocates a test page
before giving up UART ownership. It reports the physical page address on
privileged serial, maps it into the primary VMM at 0x37500000 and grants
no frame cap to the guest. [VMM](../../platform/guest-vmm/guest_vmm.c)
reads the TCB without cancelling fault IPC, samples vCPU registers, checks
the block backend is idle and converts ready ring addresses back to bounded
GPAs. Resume clears exported register and device fields. Never run this
composition with recycled frames or multiple guests. Use a separate build
directory and rebuild without GUEST_EXPORT_TEST for normal deployments.

[Harness](../../xtask/src/qualification/handoff/checkpoint.rs) validates
the [v2 layout](../../kernel/agentos-root-task/include/contracts/guest_export.h)
and extracts 256 distinct 2 MiB frames in guest order. The temporary page
contains host addresses and stays private. The opt-in sensitive directory
contains manifest.json, disk.raw at the cut, ram.bin, cpu.bin (36 user words
in SDK seL4_UserContext order followed by 24 seL4_VCPUReg words), and
devices.bin (block, net, console, 23 little-endian 64-bit words each).
No seL4 capabilities or host pointers are part of those CPU/device formats.
Default runs discard dumps. Restrict the entire directory to its operator.
A killed harness can leave private files behind. Check the owner and active
QEMU processes before disposing of test files.

This is a privileged lab snapshot. QMP can read the entire board. Checking
address ranges does not prove ownership against a compromised VMM. The
device sample precedes the outer stop. Incoming traffic, timer, VGIC list
registers, FP/SIMD state, IPC replies, pending completions and backend state
are not atomically captured by this format. There is no independent import.
Only the enclosing QEMU migration stream resumes execution.

The private 64 MiB raw disk is copied separately while stopped. Guest sync,
idle block queues, host fsync, a full digest comparison, deliberate one-byte
corruption rejection, atomic publication and a directory sync precede target
launch. The destination must resume the same shell, complete the outstanding
TCP download with the expected hash, maintain nondecreasing sampled uptime,
drop caches, read the original token and write a second token. The final
test compares the entire disk with expected bytes and rehashes the source.
This is one quiescent disposable volume on one host. A local process reap
and receipt do not fence a failed physical host. If control is lost after
reaping, fail closed. Discard the test and start fresh. Never restart both
copies. No crash durability, nonconvergent pre-copy, live migration, sustained
write-load, partition-safe ownership or uninterrupted execution claim.

## Intel control and distribution results

Use the exported firmware and extracted kernel from the [runbook](runbook.md).

```sh
make qualification-large-initrd QEMU_TEST_TIMEOUT=120 \
  X86_BOOT_KERNEL="$lab/boot/vmlinuz-7.0.0-30-generic" \
  X86_BOOT_KERNEL_SHA256=0ad39b13e289e1a5cf806d14541ac8f221eefe849017f5915e0846917ed67785
make qualification-nixos QEMU_TEST_TIMEOUT=210
make qualification-rocky QEMU_TEST_TIMEOUT=210
```

The original Rocky profile failed here. See [the later PCI results](pci.md) for the replacement. Only the initrd ceiling rose to
256 MiB. Kernel and ordinary firmware DMA stay bounded to 64 MiB. The
[firmware selector](../../platform/guest-vmm/x86_config.c) rejects larger
operations except within provisioned initrd bounds. Profile hashes remain
mandatory. Large copies can monopolize the VMM. Measure latency and enforce
memory admission before using this with competing workloads.

A 256 MiB guest failed the padded control at the 65536-exit limit. A larger
experimental exit budget also failed. The final fixture uses 1 GiB guest RAM
and the original exit limit. All 228806140 bytes reached firmware. The 2856
byte userspace archive at the end executed ring-3, console, network and
teardown checks. NixOS 26.05 passed the independent read-only media probe.
Rocky 9.9 packaged and launched but gave no console within 210 seconds.
Listing the stock initrd and inspecting modules.builtin showed virtio PCI
but no virtio_mmio driver. This is a compatibility gap, not a proven cause
of the silence. Require boot stage traces and an appropriate stock transport
before admission. RHEL is untested.

The requested x86 Windows target is [Windows 11 26H2 x64](https://www.microsoft.com/en-us/software-download/windows11).
Read-only inventory of ubumeh.local under /meh4/ISOs found 24H2 x64
Business Editions updated October 2025, SHA-256
`6c0abf3a5793bcee14022f16fb4a1f188cfe83b513f43466ef463a5e99a92356`,
and a separate ARM64 image. No 26H2 x64 ISO or test license confirmation.
No installation, key handling or distribution. The existing EFI Linux path
does not qualify Windows installation, TPM, Secure Boot, storage, display
or network drivers.

## Evidence and remaining gates

Runs used scratch checkouts of a5db0a8a51 with the local changes, on the
[baseline builder](results.md). Full local logs are under
`~/.cache/agentos/arm.lYQ2DS53/` on madmax, in the src, clean, mig and reg
checkouts. Generated results below are selected test records, separate from
the earlier campaign. Use the exact Make targets above to generate new ones.

|Run|Observed evidence|Boundary|
|---|---|---|
|[arm-4sTizg](dec20/arm-4sTizg.json)|Fresh downloads. Native boot checks 2040 ms and diagnostic 238 ms including QMP shutdown. [Output hashes](dec20/arm-4sTizg.sha256), [inputs](dec20/pi-inputs.sha256).|Physical Pi pending. [Negative intake](dec20/pi5-capture-k0dEWY.json) rejected the QEMU log.|
|[checkpoint-veK17G](dec20/checkpoint-veK17G.json)|[Events](dec20/checkpoint-veK17G.jsonl) show corrupt staging rejection and fence ordering. Export and copy 1242 ms from suspend request, resume acknowledgement 3186 ms, final challenge 7659 ms. Same shell PID 136. Guest uptime 19.12 to 23.44 s.|QEMU reported running after 1689 ms from the transfer phase, which excludes the initial stop and disk copy. These are host elapsed bounds, not a measured service outage or 10 Gbit/s hardware result.|
|[checkpoint-LuR5rY](dec20/checkpoint-LuR5rY.json)|After adding abort support, successful transfer acknowledged resume in 3046 ms. Final challenge 7280 ms, whole run 38677 ms.|One active download. Two uptime samples. Only the target changed its disk.|
|[checkpoint-vf4ywy](dec20/checkpoint-vf4ywy.json)|Repeat with retention and rehash. CPU 480 B, devices 552 B, RAM 512 MiB, disk 64 MiB.|Private diagnostic files only.|
|[checkpoint-abort-c4Y7QH](dec20/checkpoint-abort-c4Y7QH.json)|[Receiver killed](dec20/checkpoint-abort-c4Y7QH.jsonl) after 858380 bytes. Source rollback 132 ms in transfer phase, resume acknowledgement 1421 ms from suspension request. Source completed TCP and wrote the new token. Target stayed byte-identical to the cut.|Before ownership commit, one trusted lab supervisor.|
|[Idle attempt](dec20/checkpoint-dBjvly.json) and [disconnect retry](dec20/checkpoint-asV4s0.json)|Both transfers reached target execution but CC greeting timed out. The final probe waits for source CC reset and sends the second HTTP half after commit. The active TCP case passed.|No idle guarantee. Diagnose target idle wakeup and virtio-serial delivery independently. A 60 s frame deadline can overrun the 30 s connection retry window.|
|[Handoff](dec20/handoff-zf0Psx.json), [interruption](dec20/interrupted-Uli2mW.json), [gateway loss](dec20/partition-sAfXV8.json), [cold recovery](dec20/recovery-ltA1RP.json), [receipt full](dec20/storage-yEORs0.json)|Baseline no-disk regressions passed, including a receiver reaped on receipt ENOSPC.|Volatile restart loses state. No durable quorum or shared-volume claim.|
|[Large initrd](dec20/large-initrd-OKJDQp.json), [serial excerpt](dec20/large-initrd.txt), [NixOS](dec20/nixos-JV2flN.json), [Rocky](dec20/rocky-Qe4b7t.json)|Control and NixOS passed. Rocky failed.|Intel nested VMX only.|

The [later idle tests](followup.md) passed with a QEMU wakeup workaround. Require unassisted resume before deployment.
Then implement an atomic per-guest cut, version admission and fresh-object
restore with complete interrupt, timer, vCPU and device state. Test
non-replayable ownership transfer with durable fencing before moving to
two machines. Require sustained writes, clock and connection probes during
faults. M1 physical, M4 compatibility and M5–M8 remain open under the
[original thresholds](acceptance.md).

### Regression scope

`make gate` exited zero on the development snapshot in reg, including
[45 board pass records](dec20/gate-markers.txt) through the rebooted
two-guest VNET test. Some individual probes stop at loader evidence.
This run began before final diagnostic and CLI changes. It does not run
the opt-in export. The subsequent final-source `make test-host`,
`make qualification-large-initrd` and [ARM rerun](dec20/arm-Dqh7QX.json)
passed in src. The latter used cached, hash-verified inputs. The [native
image and both diagnostics](dec20/arm-Dqh7QX.sha256) matched arm-4sTizg,
while the QEMU loader differed between build paths. Keep the pairs together.
The final normal and abort checkpoint runs in clean used the same export
path before the unrelated large-initrd command wrapper was added.
[Source hashes](dec20/source.sha256) cover final changed implementation
files. [Log digests](dec20/logs.sha256) refer to the local lab directory.

### Intel early console follow-up

The [Rocky diagnostic](dec20/rocky-VC4cPx.json) replaces silence with a
[reproducible kernel fault](dec20/rocky-early.txt) on the baseline CPU.
The stock kernel faults allocating the tracer ring buffer, before a
storage driver can fix boot. `make qualification-rocky QEMU_TEST_TIMEOUT=210`
preserves guest.console even on failure. An Oops latches failure before a
bounded three-second, 16 KiB diagnostic tail. A subsequent login cannot
pass the trial. The [NixOS control](dec20/nixos-nms5Ed.json) passed on
the baseline without the mirror. The host gate and 185 xtask tests
passed. Local logs are in `_build/evidence/dec20-early`.

### Supervised fault probes

The [debug composition](../../boards/rpi5/probe.system) now uses an active
parent at priority 104. Child 1 at 103 attempts a load at 0x04000000
without a mapping. Child 2 at 102 first reads the sentinel at 0x04001000,
then attempts a store through a read-only mapping. Neither child has a
worker channel. The [observer](../../boards/rpi5/probe.c) checks the
Microkit child identifier, VMFault label, length, data access, address
and ARM write bit before stopping the corresponding child. It withholds
the fault reply. Both local words must remain intact for every subsequent
authorized call. The separate priority-99 worker runs after both faults.

Child 3 at priority 101 runs a tight loop with a 2000 µs budget per
10000 µs period. Both SDK debug kernel configurations enable MCS on
one core. The child alone writes a dedicated page at 0x04002000.
The observer samples one aligned relaxed atomic counter. It publishes
no associated data and the page lives for the whole boot. No other
probe maps it. The worker retries its first three calls until each
observes fresh progress. The parent suspends child 3 on the third
sample and checks the count is unchanged on the remaining 125 calls.
The test trusts the instrumented child to count loop iterations. It
does not infer exact charged time from that count or prove long-term
suspension, resistance to state forgery or multicore interference.

The [Microkit 2.3.1 manual](https://docs.sel4.systems/projects/microkit/manual/2.3.1/)
describes parent fault delivery. The SDK monitor, initializer, kernel,
parent and debug serial receiver remain trusted. No general supervisor
API, kernel capability revocation, dynamic PD creation or device driver
is exercised. Debug print access can spoof text. Serial capture is an
operator diagnostic, never a remote attestation.

The [harness](../../xtask/src/qualification/arm.rs) requires the observer
line, exactly one `agentOS ARM stopped reader=1 writer=2`, worker entry,
spinner suspension, retirement, worker suspension, successor, audit and success in order. The Pi capture
check also requires the U-Boot version first. Five controls are generated only
for virt, after FAT readback. The read variant maps the private frame,
the write variant grants write access to the sentinel. Both must report
the specific unexpected access and fail the worker challenge. Never
deploy an overgrant image. The third control gives child 3 the full
period. QEMU must show repeated heartbeats over two host seconds without
worker entry. A hung emulator or silent system cannot pass this control.

The fourth control gives child 4 write access to the successor page.
Require the unexpected write and failure markers without a stop, claim
or pass. In the ordinary image the following sequence must complete.

1. Worker 4 writes and reads a pattern through a two-word SWAP on
   observer channel 0. RETIRE on epoch 1 clears the observer slot.
   The observer denies a second retirement, both epoch guesses on SWAP
   and a forged claim. The final denied=2 counts only the sample protocol.
2. A store to 0x4003000 must fault. The observer checks child, address,
   ARM syndrome and protocol phase, stops the worker, withholds the
   fault reply and notifies the successor.
3. The successor checks every word of its private 4096-byte mapping.
   Observer channel 1 cannot swap before a claim. Only epoch 2 can
   claim once, with the spinner counter unchanged. The first swap must
   return zero. An epoch 1 swap must leave the new value intact.

This tests two fixed principals. A stopped caller still owns its static
endpoint. The observer retains historical instrumentation and clears
only the service slot. Neither a recycled frame nor a reused CSpace is
exercised. See the [turnover evidence](dec21/arm-turnover/README.md).

### Diagnostic audit reader

The [protected call contract](../../kernel/agentos-root-task/include/contracts/arm_probe_audit.h)
returns six words for an exact retained sequence. The observer serializes
all calls and overwrites its oldest record after 16 events. Only channel 2
may read. Invalid cursors and malformed requests return no event data.
There is no client mapping, acknowledgement dependency or destructive read.
The observer records completed sample and service decisions, fault stops
and spinner suspension. It skips retry polls and collector queries.
At sequence exhaustion recording stops. There is no persistence,
timestamp, integrity protection or scheduler trace in this experiment.

With the collector delayed by priority, the two service clients finish
their challenges. Each tries to read a valid sequence and must be denied.
The collector checks malformed, expired and future requests, attempts a
service mutation and checks every field of records 135 through 150,
including the worker stop and the successor's denied read. The 134
overwritten events are separate from the sample buffer's one lost entry.
A fifth virt control changes the observer endpoint to 3. Require completed
turnover then explicit audit failure with no success marker. This exercises
loss of collector access during the probe.

### Continuous collector

The [pressure profiles](dec21/arm-pressure/README.md) change only the
emulated diagnostic. The same channel 2 reader now runs above both
tenants and continuously polls the observer for sequences 4 and 150.
The sequence 4 reply must describe the first completed worker sample
before eviction. The second reply makes the tail available for exact
validation. A reader with a full budget can starve both clients.
Keep the ordinary reader below both tenants and cap its execution.
This test does not measure the observer's own scheduling charges,
bound arbitrary traffic, or establish a physical response deadline.

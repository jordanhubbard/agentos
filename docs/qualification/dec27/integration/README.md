# Combined diagnostic media and software qualification

[Issue 591](https://github.com/jordanhubbard/agentos/issues/591) ·
[Criteria](criteria.txt) · [Input branches](heads.tsv) ·
[Tool versions and source hashes](versions.txt) · [Trust model](../../../TCB.md#dedicated-management-guest)

The integration includes all 59 post-v0.9.0 pull request tips in the
input inventory. The five branch tips were #590, #589, #577, #554
and #552. The local branch preserved the histories. The first
[merge attempt](merge.log.gz) found a conflict between the CM5 worker
and export refill diagnostics in the root task. The combined code
retains both branches' checks. The host tests check scheduler calls
for each guest slot. Directly defining SOURCE_REFILLS and
CM5_WORKER_SPLIT together with the AGENTOS_ prefix previously compiled
despite the Make restriction. The shared contract now rejects that
combination. [Four negative builds](schedule.log.gz) require the
specific conflict diagnostic.

## Disks available in the private lab

|File|Bytes|Observed behavior|
|---|---:|---|
|pc99.raw|8000000000|Q35 UEFI, EPYC-Milan-v2 under TCG, Full HD marker, IPC survivor and USB checks|
|pi5b.raw|16000000000|rpi5b_2gb payload, verified FAT bytes, wrong board stopped in U-Boot|
|agentos-pc99.iso|17186816|[Positive PC99 optical diagnostic](pc99.jsonl.gz)|

The [private inventory](private.sha256) covers the ISO, development
symbols, QEMU fixtures and compressed kit. The [raw disk hashes](raw.sha256)
were [verified again](raw.verify) after sparse copying. The two
disk sizes are test geometries. No physical write, hardware boot,
power-loss durability or cluster installation was demonstrated.
Keep automatic writers confined to disposable QEMU files. No boot
media or operator credentials are distributed in this repository.

### Why the desktop pin changed

The integrated developer root ELF and the earlier v0.9.0 module had
1,800 differing bytes. Both embedded modules were checked against
the recorded module hashes. Their [stripped copies](elf.sha256)
matched exactly using LLVM objcopy. The desktop packager now removes
debug sections from a separate staging copy, checks the original
still matches and records both digests. The negative test corrupts
a private copy of the staged module. Debugging uses the full ELF.

Two packaging runs produced [identical disk, ESP, ISO and executable
hashes](comparison.txt). Both used the same build tree and can reuse
compiled objects. GPT checks and extraction of EFI/BOOT/BOOTX64.EFI
matched the generated executable. [PC99 QEMU](pc99.jsonl.gz) booted
optical, port and USB paths and refused a changed nameserver. The
[provisioner](provision.jsonl.gz) initially [refused](rebuild.json)
the new disk. Only the exact disk and ESP pair was added to diagnostic
provisioning. The cluster input list remains unchanged.

The first attempts recorded a [missing mformat](kit.json), missing
local [Bison data](retry-prepare.log.gz), unavailable
[m4 subprocess](paired-prepare.log.gz) and
[host link failure](stable-prepare.log.gz). Put mtools and the Arm
cross toolchain on PATH. For relocated Bison set BISON_PKGDATADIR
and M4 to the actual package paths. Using the host development
libraries instead of forcing the relocated static OpenSSL archive
resolved the link errors. The [SDK conflict test](pi-sdk.log.gz)
passed, including the expected missing-SDK refusal.

### Build and rehearse

Use the existing [boot media setup](../../runbook.md#hp-and-pi-admission-media),
the four-board SDK, pinned ARM_INPUTS, LLVM objcopy, local Linux
scratch and the [EFI dependencies](../../dec21/admission-efi/).
Start with an empty private output location. Use the printed
Qualification evidence directory for build. No device path is used.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export SEL4_SDK="$MICROKIT_SDK"
make GUEST_OS=none test-guest-scheduling-host qualification-pi-sdk
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout -k 15 950 make qualification-admission-kit
jq -e '.passed and .cleanup.scratch_removed and (.cleanup.children_remaining==0)' "$build/result.json"
export BOOT_KIT="$build/boot-kit" AOS_SD_DTB="$build/pair/arm/raspi4b.dtb"
(cd "$BOOT_KIT" && sha256sum --strict -c SHA256SUMS)
export BOOT_KIT_SHA256=$(sha256sum "$BOOT_KIT/SHA256SUMS" | cut -d' ' -f1)
BOOT_KIT_EXPORT=sd timeout -k 15 840 make qualification-rehearse
```

The [paired build](kitfinal.json) ran the Arm virt admission
workload directly and from FAT. [Arm evidence](arm.jsonl.gz)
distinguishes these boots from the Pi payload. The [export](sd.json)
used a private copy of the kit. The emulated Pi 4 read the Pi 5
payload, refused execution and recorded zero writes. Do not put
the Pi 4 test DTB on Pi 5 media.

### Exact EFI enrollment

Use the enrolled private kit for this step. A new build can have
different GPT identifiers and [receipt](provision.json) timings.
Compare against the trusted [inventory](kit.sha256) and digest.
An unknown digest must stop before EFI execution.

```sh
export BOOT_KIT_SHA256=18b79f73d8693d388d16e5cad86e24da93e0e5123a44e7427e8cf07041890ee0
test "$(sha256sum "$BOOT_KIT/SHA256SUMS" | cut -d' ' -f1)" = "$BOOT_KIT_SHA256" || exit 1
timeout -k 20 1700 make qualification-efi-install
timeout -k 20 1700 make qualification-efi-verify
```

The [writer](unreviewed-install.json) and [verifier](unreviewed-verify.json)
both refused this manifest before enrollment. After enrollment both
[writer](damaged-install.json) and [verifier](damaged-verify.json)
refused a copy with the first byte of agentos-pc99.raw.zst set to
zero. Neither published an image on these failures.

[Installation](install.json) passed in 708.521 s. The
[writer log](install.jsonl.gz) covers transport and enrollment
denials, interrupted writes, flush failures and retry. The private
PCI fault fixture has separate permissions from the USB writer.
[Cold verification](verify.json) took 267.025 s. A fresh firmware
instance checked each image. [Verification logs](verify.jsonl.gz)
also show rejection of SATA, ambiguous selection, header, gap and
tail corruption. These are emulated storage and reboot checks.

### Management

Use [isolated management prerequisites](../../dec21/management/)
including MGMT_DEPS and KVM. Set install_dir to the successful
EFI install evidence directory. Keep the result, keys and raw
console streams private. The compact management profile admits
only the raw writer matching [this receipt](management-compact.json).

```sh
export MGMT_ARM="$build/pair/arm"
export MGMT_PROFILE=compact MGMT_WRITER="$install_dir/install.img"
lab=$(mktemp -d)
MGMT_RESULT="$lab/results" timeout -k 15 710 make qualification-management
```

The [compact run](compact.log.gz) and [v0.9.0 run](release09.log.gz)
passed. [Compact roles](roles-compact.json) and
[release roles](roles-release09.json) verify UID 0 in a dedicated
management VM, revoked and incorrect key denial, host verification,
reverse forwarding refusal and replay prevention. Console collection
resumed across reconnects. The summaries omit identity strings and
ports. Both [compact](wrong-compact.json) and [release09](wrong-release09.json)
rejected the other profile's raw writer before launching QEMU.
The PC99 runtime uses a debug port and the Arm runtime uses a separate
Arm virt admission image. Neither proves HP USB serial access or
remote debugging on a physical Pi.

## Other integrated checks

* [Rust](all.log.gz) passed 648 tests with 59 ignored using
  `cargo test --locked --offline -p xtask`. [Host suite](host.log.gz)
  passed with the [pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
* [Media staging](stage.log.gz) passed. The [FreeBSD DVD](dvd.log.gz)
  was already cached. [Block](test-block-isolation.log.gz) and
  [network](test-network-isolation.log.gz) passed eight probes each
  across Buildroot and FreeBSD. [Virtualizer authority](test-virtualizer-authority.log.gz)
  passed two probes.
* [Native quorum](native.log.gz) passed on six QEMU boards. One
  admitted launcher verified [144 native tiles](quorum.log).
  [Six-worker cold boots](arm.log.gz) passed 21 boots with
  [six, zero and six maps](six-disk.json) across the policy rollback
  and recovery sequence. No physical GPU was tested.
* [Replay](replays.log.gz) verified the signed dispatch and rejected
  a substituted key. The trace campaign still misses its cost targets.
  The [extra refill](fence-candidate.log.gz) and
  [control](fence-control.log.gz) migration series replayed to their
  original five-second deadline failures with identical JSON.
  Both replays use [previous transfers](../source-refills/).

Use the [Arm cross setup](../../dec26/cm5-input/#arm-guest-regression)
and [local quorum dependencies](../cm5-native-permit/) for the
last two live commands. Use fresh directories for each invocation.

```sh
make GUEST_OS=none test-guest-media-stage
make fetch-guest GUEST_OS=freebsd
make test-block-isolation test-network-isolation test-virtualizer-authority QEMU_TEST_TIMEOUT=120
make GUEST_OS=none qualification-trace-outline-replay qualification-cm5-native-quorum-replay
timeout -k 15 490 make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"
timeout -k 20 1200 make -j6 qualification-cm5-six-disk CM5_LAB="$(mktemp -d)"
```

### Regression commands

The [workspace suite](workspace.log.gz) passed 893 tests with 59
ignored using the CI exclusions and an isolated Cargo target directory.
This total includes the xtask tests above. Ignored tests receive no
credit from the workspace run.

```sh
CARGO_TARGET_DIR="$(mktemp -d)" timeout -k 10 590 taskset -c 0-7 cargo test --locked --offline --workspace --exclude health-monitor --exclude log-aggregator --exclude agentos-pd
make test-host
timeout -k 30 2000 taskset -c 16-27 make gate
```

The [first gate](gate-first.log.gz) stopped in test-serial-rx.
At generation 56 the paired interval took 62,614,953 guest ticks
against 62,500,000 allowed, about 1.84 ms late. The plain control
took 31,394,958 ticks and the traced batch took 31,208,372.
The [standalone retry](serial-retry.log.gz) passed all 100 samples
using `timeout -k 10 180 taskset -c 16-27 make test-serial-rx`.
The bounded-pl011 image identifiers matched. The deadline and
code were unchanged. The cause is unresolved. Keep
[issue 492](https://github.com/jordanhubbard/agentos/issues/492)
open for serial timing and overhead.

The [full rerun](gate.log.gz) exited zero with 27 Arm, 10 RISC-V
and 10 x86-64 QEMU passes, including test-serial-rx and two-guest
routing and durable reconciliation. This result does not establish
repeatable deadline compliance.

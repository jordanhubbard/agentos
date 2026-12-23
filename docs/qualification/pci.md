# Intel guest PCI transport v1

This experiment addresses stock installer initrds which have virtio PCI
drivers and lack the MMIO driver. Scope is a single vCPU under Intel
VMX on the Q35 test bed. The AMD HP and Pi 5B cannot use this composition.

See [installed-root experiments](dec23/guest-disk/README.md) for newer writable disk, cold boot and session evidence. Earlier read-only media results retain their original scope.

## Device and authority contract

Schema 2 device bit 6 selects v1. Keep the bit clear for existing MMIO
guests. A future incompatible topology requires a distinct binding. The
[profile compiler](../../xtask/src/cmd_guest_profile.rs) and
[target validator](../../platform/guest-vmm/profile.c) require x86 UEFI
and exactly the console, block and network devices. The firmware binder
checks artifact hashes and owner, memory, network client and medium.
Selecting this transport changes no root grants.

```text
host driver PDs <--> virtualizer PDs <--> owner queues
                                                |
                           VMM PD (private address space)
                           libvmm backend and GPA checks
                                  |            |
guest IN/OUT, BAR fault --> PCI registers     virtual IOAPIC --> guest
```

The [firmware exit loop](../../platform/guest-vmm/x86_firmware.c)
dispatches CF8/CFC cycles and decoded memory accesses. Only the three
virtual functions below enter the [PCI handler](../../platform/guest-vmm/x86_virtio_pci.h).
The host PCI bus remains inaccessible through these registers.

|Guest BDF|ID|INTA GSI|Backend|
|---|---|---|---|
|00:05.0|1af4:1043|16|hvc0 serial|
|00:06.0|1af4:1042|17|vda, read-only ISO in these tests|
|00:07.0|1af4:1041|18|restricted QEMU user network through net_virt|

Each BAR0 is one trapped 4 KiB page. Size probes suppress decode.
Relocation excludes RAM, other BARs and the APIC/firmware region.
PCI memory enable controls decode. Bus mastering permits local virtqueue
activation and notifications. It confers no physical DMA authority.
The alternative guest MMIO register bank is disabled. The INTx mask
suppresses delivery and an ISR read acknowledges pending interrupts.

Split ring addresses are staged as GPAs. Queue enable checks size,
RAM extent and disjoint ring metadata across active queues before
libvmm translates the spans. Guest payloads are still hostile and may
alias guest memory. Never treat this check as payload immutability.
The VMM refuses block reset with outstanding work. Retirement discards
the register bank, translations and backend references. Invalid accesses
can stop the guest. No availability guarantee for malformed drivers.
No MSI-X, packed queues, passthrough, hotplug, SMP, suspend or PCI
checkpoint import. The firmware profile test boots an extracted EFI
kernel and initrd with the original ISO as the only medium.

## ACPI reproduction

The following is the source for the constant AML in
[x86_acpi.c](../../platform/guest-vmm/x86_acpi.c). Save in a scratch
directory as pci.asl and run `iasl pci.asl` (20251212). Compare the
128 bytes after the 36-byte ACPI header via
`tail -c +37 pci.aml | od -An -tx1 -v`. The VMM supplies its own header
and checksum. The MMIO branch retains its previous DSDT.

```text
DefinitionBlock ("","DSDT",2,"AGNTOS","AOSPCI",1) {
 Scope (\_SB) {
  Device (PCI0) {
   Name (_HID,EisaId ("PNP0A03"))
   Name (_BBN, Zero)
   Name (_CRS,ResourceTemplate () {
    WordBusNumber(ResourceProducer,MinFixed,MaxFixed,PosDecode,0,0,0,0,1)
    DWordMemory(ResourceProducer,PosDecode,MinFixed,MaxFixed,NonCacheable,ReadWrite,0,0x80000000,0xFEBFFFFF,0,0x7EC00000)
   })
   Name (_PRT,Package () {
    Package () {0x0005FFFF,0,0,16},
    Package () {0x0006FFFF,0,0,17},
    Package () {0x0007FFFF,0,0,18}
   })
  }
 }
}
```

## Trial ledger

Use the [pinned firmware and Make procedures](runbook.md). Inputs are
relative to 61dedae5a0. The [development manifest](dec20/pci-development.sha256)
and [rerun manifest](dec20/pci-source.sha256) predate later changes to
the host suites and logging policy. Check the final code from the root
with `sha256sum -c docs/qualification/dec20/campaign-source.sha256`.
Logs under `_build/evidence/dec20-pci` include private terminal and host
details. Keep them local. Times below include startup and harness work.

* [Rocky 14](dec20/rocky-qr6R57.json) exceeded 210 s after reaching
  Anaconda. [19](dec20/rocky-4netcv.json) reached the text/VNC prompt.
  I stopped that diagnostic QEMU process after observing the prompt.
  Neither trial had a working challenge.
* [NixOS 15](dec20/nixos-xSAErI.json) faulted in feature negotiation.
  A duplicate profile field prevented scratch run 16 from launching.
  [17](dec20/nixos-7adCmb.json) identified a zero write to driver feature
  word two. Accept zero clears and reject unsupported nonzero words.
  [18](dec20/nixos-CE3gDK.json) used a temporary PCI variant of the
  original profile. [20](dec20/nixos-pci-JAju7U.json) used the new
  dedicated profile. [22](dec20/nixos-pci-kiI0h4.json) also required
  three driver symlinks. These were development probes.
* [Rocky 21](dec20/rocky-NxuA3V.json) completed the first shell
  challenge in 133.028 s. [23](dec20/rocky-Gl7kdk.json) required all
  three PCI IDs, vda1/vda2, Switch Root, Anaconda startup, Rocky release
  identity, disk and RAM hashes, three replies and the completion marker
  in 140.489 s. The installer provided its own tmux shell on hvc0.
  [24](dec20/rocky-deny-Mb49VC.json) refused admission without POPCNT.
* [NixOS 25](dec20/nixos-pci-Fk3Zh7.json) passed with three driver
  symlinks, matching hashes and all three pings in 82.351 s.
  [26](dec20/nixos-zElUFT.json) passed on the unchanged MMIO profile
  in 63.640 s. Different startup times do not measure transport overhead.
* The host ACPI desktop test initially expected the wrong topology.
  A subsequent command referenced a nonexistent profile target. Preserve
  pci1.log and pci2.log. The corrected check uses `guest-profile-check`.
  The console reader now rejects unrelated provisioning completion text
  during media tests. These are functional checks with cooperative guests.
  The shell runs inside a disposable guest on a restricted network.
  No guest console authorizes operations on a host.

Remaining diagnostics include ACPI GlobalLock and RealTimeClock errors,
PCIe control negotiation on the legacy PCI root, and NixOS module taint.
No hardware RTC, PCIe native controls, persistent guest installation,
Windows, RHEL or virtual device migration is qualified here.

### Short workload

[27](dec20/nixos-load-6JmGXO.json) ran 78 ordered cycles in 60.859 s
after the NixOS PCI challenge. The [individual samples](dec20/nixos-load-6JmGXO.jsonl)
range from 414 to 1834 ms, median 595 ms. Each reads the first 1 MiB
with guest O_DIRECT, hashes it and a fresh 16 MiB file, reaches the
QEMU gateway, and returns increasing guest uptime. The host checks both
hashes and the cycle number after each command. This tests a repeated
region on read-only storage. Host caching is possible. The guest RAM
file is overwritten, so this does not cover arbitrary memory retention
or fill 2 GiB. No physical link or network continuity claim follows.
The 60-second result does not meet the M4 duration gate.

### Repeated media checks

Runs 28 through 31 repeated the [CPU denial](dec20/rocky-deny-huiadP.json),
[Rocky challenge](dec20/rocky-ICbloW.json), [PCI](dec20/nixos-pci-meemXv.json)
and [MMIO](dec20/nixos-qX45Qe.json) probes. After the CC serial change
the following runs passed again. The packet excerpts are from the outer
QEMU network. They show traffic to the isolated gateway only.

|Command|Receipt|Elapsed|Packets|
|---|---|---:|---|
|`make qualification-rocky-deny`|[33](dec20/rocky-deny-GUjJOS.json)|26.350 s|CPU rejected before entry|
|`make qualification-rocky`|[34](dec20/rocky-hkYzKc.json)|123.256 s|[ICMP](dec20/rocky-hkYzKc.icmp.txt)|
|`make qualification-nixos-pci`|[35](dec20/nixos-pci-TMyImt.json)|70.669 s|[ICMP](dec20/nixos-pci-TMyImt.icmp.txt)|
|`make qualification-nixos`|[36](dec20/nixos-d31IFB.json)|63.917 s|[ICMP](dec20/nixos-d31IFB.icmp.txt)|

### Installer workload

[Rocky 37](dec20/rocky-load-D7O2rn.json) completed [74 cycles](dec20/rocky-load-D7O2rn.jsonl)
in 60.407 s after stage two. Each command enables pipeline failure
checking, hashes the first 1 MiB via direct block reads and a newly
written 16 MiB temporary file, requires a gateway ping and returns both
digests, sequence and uptime. The host rejects the other distribution's
digest, stale time and out-of-order responses. The guest is cooperative
and the Anaconda shell is privileged inside the disposable VM.

### Failed state and rerun

A negative PCI host test initially failed at test_x86_virtio.c:145.
Checking only FEATURES_OK accepted a queue transition after the guest
also set FAILED. Queue enable now requires exactly 11 or 15 for the
supported status progression. The host test rejects activation in the
failed state, then resets and negotiates a new queue, raises and clears
INTx, sets FAILED again and verifies that notification does not reach
the backend. The [rerun inputs](dec20/pci-failed-state-source.sha256)
passed the PCI host tests, VMX entry, firmware reset and test-host.
The [denial](dec20/rocky-deny-pAb2Gv.json) took 29.557 s, the
[Rocky installer](dec20/rocky-lJuIXD.json) 125.984 s, [NixOS PCI](dec20/nixos-pci-9fYD4l.json)
65.042 s and [NixOS MMIO](dec20/nixos-fL4c9Q.json) 65.591 s.

The [initial Rocky duration attempt](dec20/rocky-hour-vguM19.json)
failed after 22 cycles. A tmux redraw split the echoed format string
immediately after the proof prefix. The host treated this partial echo
as an invalid reply. The [revised workload](../../xtask/src/qualification/media_load.rs)
defines an in-memory shell function once, keeps the proof prefix out
of the command and accepts split terminal output only when the complete
framed response verifies. No changes were made to the installer ISO.

### NixOS duration result

The [NixOS PCI run](dec20/nixos-hour-YEuwK1.json) completed 4,211
[ordered checks](dec20/nixos-hour-YEuwK1-samples.json) in 3,600.682 s.
The host verified both digests and strictly increasing sampled guest
uptime every cycle. Cycle times ranged from 362 to 3,334 ms, with a
634 ms median and a 1,796 ms nearest-rank p99. The outer capture counted
4,214 ICMP echo requests and 4,214 replies involving the gateway,
including three probe pings. Use `tcpdump -nn -r capture.pcap 'icmp[0] = 8 and host 10.0.2.2'`
and repeat with type 0. This run preceded the later PCI failed-state
guard and Rocky harness changes. See the [development snapshot](dec20/pci-development.sha256).
The ISO and repeated direct reads are read-only. This is one timed
workload on a simulated Intel machine. It cannot establish host isolation,
native performance or Windows compatibility.

### Rocky duration result

After the console correction the [Rocky rerun](dec20/rocky-hour-RcaGjG.json)
completed 4,871 [ordered checks](dec20/rocky-hour-RcaGjG-samples.json)
in 3,600.185 s. Cycle times ranged from 271 to 2,781 ms with a 493 ms
median and 1,623 ms nearest-rank p99. The packet capture counted 4,874
requests and 4,874 replies including startup. The [source snapshot](dec20/rocky-hour-source.sha256)
includes the failed-state guard. The two distribution trials shared
host resources with other QEMU scenarios. They use different guest
shells and workloads. No comparative performance claim is warranted.

Both hour-long series passed independent sequence and sampled uptime
checks on the retained JSONL. The receipt hashes refer to the original
files under `_build/evidence/dec20-pci/<run>/`. The compact tables
preserve all four fields per cycle. The tests cover the duration row
only. Installed storage, physical interrupts and DMA isolation, other
guests, the Ryzen target and cross-host operation still need separate
qualification.

### Driver notification regression on December 20

On [this source set](dec20/receiver-rx.sha256) the nested Intel VMX
Q35 single-vCPU guests ran the 60 s PCI load on the existing read-only
media. The OVMF SHA-256 was
`101afad5f520753224b60b9555df60add435cf50c7a82b781d7d7d8c60db7eb5`.

|Make target|Guest result|Completed cycles|Elapsed load|
|---|---|---:|---:|
|qualification-nixos-load|[NixOS](dec20/nixos-load-laxvGj.json)|[70](dec20/nixos-load-laxvGj.jsonl)|60.549 s|
|qualification-rocky-load|[Rocky](dec20/rocky-load-wBATEn.json)|[82](dec20/rocky-load-wBATEn.jsonl)|60.003 s|

Both manifests matched their sample and console files on readback.
The PCI driver polls without a physical IRQ. These tests cover its
notification change. MMIO IRQ acknowledgement needs separate ARM tests.
The older hour runs do not qualify this build. See the [runbook](runbook.md)
for pinned inputs and the scope of the guest workload.

## Poweroff and secondary disk qualification

The initial installed sessions failed at the last VM exits. See the
[failure record](dec23/guest-disk/initial-failures.txt). The PCI AML
now contains a root S5 package with sleep type zero. The existing
PM1a control register accepts SLP_EN only on a word write for that
type on the single-vCPU PCI model. See the ACPI 6.6 descriptions of
[system states](https://uefi.org/specs/ACPI/6.6/07_Power_and_Performance_Mgmt.html)
and [PM control registers](https://uefi.org/specs/ACPI/6.6/04_ACPI_Hardware_Specification.html).
Port 0x61 has a guest-private byte register retaining the two speaker
control bits. There is no sound output or emulated PIT channel 2.

The [firmware handler](../../platform/guest-vmm/x86_firmware.c)
parks the VMM before re-entry and sends status 11 to its existing
proof endpoint. Root checks sender badge, label, length, exit reason
and PM value before emitting the S5 event. The verifier requires
a fresh root event after the authenticated request. The harness then
ends the board process and starts a new one. S5 has no suspend image
or implicit restart. This proof covers the qualification composition.
It cannot establish crash consistency, media flush durability under
power loss, production lifecycle reclamation or machine power controls.

The two-disk test uses a separate notification because the block PD's
debug message was absent from the root COM1 stream. Both PCI transports
belong to the driver. The guest sees only the primary. In the test
profile the other host disk remains writable to make unintended writes
observable. Absence of a second guest disk is probed using the same
virtio block major and minor 16, then every byte of that separate
disk is compared by the host. This covers the tested device model and
Linux probe, without treating guest output as a proof of DMA safety.

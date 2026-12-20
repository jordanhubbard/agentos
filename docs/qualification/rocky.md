# Intel distribution experiment · December 20

**Rocky Linux 9.9 minimal reaches systemd in the installer initrd.**
The installer test still fails. No installed system, root disk, working
hvc0, usable stage-two media or RHEL compatibility has been established.
The [stock artifacts](../../guest-profiles/rocky-amd64-media.toml) are
unchanged. Only the VMM, profile metadata and kernel arguments changed.

## Reproduce

Use the [pinned OVMF environment and SDK](runbook.md) with nested VMX,
KVM, QEMU 10.2.1 and a single checkout per run. No physical block device
is used. Run the failing command last.

```sh
make test-x86-cpu-host test-x86-profile-host test-x86-config-host
cargo test -p xtask
make test-host policy-check
make gate-x86_64-vtx gate-x86_64-firmware-reset QEMU_TEST_TIMEOUT=120
make qualification-rocky-deny QEMU_TEST_TIMEOUT=210
make qualification-nixos QEMU_TEST_TIMEOUT=210
make qualification-rocky QEMU_TEST_TIMEOUT=210
```

Inspect the printed directory's result.json, guest.log, guest.console and
events.jsonl. Keep raw logs private. The negative trial requires failure
of the inner login probe, empty guest console, zero kernel, initrd and
command-line reads, and the precise root CPU rejection report. A timeout
alone cannot pass. Discard this disposable guest on failure.

## CPU contract

The [profile](../../platform/include/platform/guest_profile.h) uses bit
6 of the existing feature mask. Old validators reject this unknown bit.
Only a one-vCPU x86 UEFI profile may name `x86-64-v2-clflush64`. Requiring
it selects the model. Omitting or prohibiting it leaves the baseline.
The [host compiler](../../xtask/src/cmd_guest_profile.rs) and
[target](../../platform/guest-vmm/profile.c) reject inconsistent profiles.
The [firmware VMM](../../platform/guest-vmm/x86_firmware.c) checks host
support after binding and before entering firmware. The [synthetic
leaves](../../platform/guest-vmm/x86_cpu.c) retain the original vendor,
timers, topology, VMX, crypto and AVX policy. This changes CPUID exposure
and cannot filter every instruction a hostile guest executes.

The additional instructions follow the [x86-64 psABI levels](https://gitlab.com/x86-psABIs/x86-64-ABI/-/blob/master/x86-64-ABI/low-level-sys-info.tex).
CLFLUSH with 64-byte granularity is an extra model requirement. See
[the Intel instruction reference, CPUID](https://cdrdv2-public.intel.com/789581/325383-sdm-vol-2abcd.pdf).

|Leaf|Added fields|
|---|---|
|1 ECX|SSE3, SSSE3, CX16, SSE4.1, SSE4.2, POPCNT|
|1 EDX and EBX|CLFLUSH and a line size of eight 8-byte units|
|80000001 ECX|LAHF/SAHF in long mode|

This profile does not qualify the AMD HP desktop. No host identity,
physical UART or new IRQ is passed through. A guest can consume CPU with
port writes even when the [diagnostic mirror](../TCB.md#intel-boot-diagnostics)
drops them. The initial 16 KiB output limit cut the trace off at initrd
unpack. The opt-in limit is now 64 KiB. The one-byte buffer still drops
on pressure. The post-Oops collection limit is independently 16 KiB.

## What changed the outcome

The [baseline trace](dec20/rocky-early.txt) records a write fault at 0x20
in alloc_cpumask_var_node during tracer setup. Disabling KASLR in a
scratch trial reproduced the fault. With the extra instruction bits and
no CLFLUSH information the fault persisted. Reporting CLFLUSH with its
line size let the same kernel proceed to unpack and run /init. The tests
vary the bit and size together. They do not isolate either field alone.

A separate direct QEMU/KVM control used the extracted Linux artifacts
without seL4, OVMF, disk or network. The qemu64 boot reached glibc and
aborted for missing x86-64-v2. The extended control reached systemd,
then the 35-second harness deadline. The literal CPU model name
`x86-64-v2` was unavailable, so the repeat used explicit feature flags.
These controls isolate a userspace prerequisite. Neither tests agentOS.

```sh
cd _build/guest-images/rocky
for cpu in qemu64 qemu64,+cx16,+ssse3,+sse4.1,+sse4.2,+popcnt,+sse3,+lahf-lm
do
  timeout -k 3 35 qemu-system-x86_64 -nodefaults -no-reboot \
    -machine q35,accel=kvm -cpu "$cpu" -m 2048 -smp 1 \
    -kernel vmlinuz -initrd initrd -display none -serial stdio -nic none \
    -append 'earlycon=uart8250,io,0x3f8 console=ttyS0,115200 inst.stage2=hd:LABEL=Rocky-9-9-x86_64-dvd inst.text rd.driver.pre=virtio_mmio panic=1'
done
```

## Evidence and remaining transport work

The [CPU denial](dec20/rocky-deny-3RVN4r.json) and
[serial excerpts](dec20/rocky-regression.txt) include the negative CPUID
trial and the ordinary VMX and firmware reset gates. The inner CPU
failure is expected only in the negative trial. [NixOS](dec20/nixos-xsS6cS.json)
still reached its shell and received three gateway replies. It used
the default CPU and did not opt into the mirror.

The [Rocky boot excerpt](dec20/rocky-initrd.txt) includes ACPI global
lock and RTC errors, the initial console warning and systemd starting
inside the initrd. [Lower verbosity](dec20/rocky-yYDHcE.json) and
[the full early log](dec20/rocky-gNHF3P.json) both missed the installer
gate. The latter used the [CPU and profile sources](dec20/rocky-cpu.sha256)
relative to 4923ef6684. The [final hashes](dec20/rocky-final.sha256)
also include the negative-test harness. See local
`_build/evidence/dec20-early` for raw trials. Final host checks passed,
including 186 xtask unit tests. The earlier installer trials used
disposable builds and are diagnostic evidence only.

From `_build/guest-images/rocky` inspect the verified files read-only.

```sh
blkid -p -o value -s LABEL medium.iso
xz -dc initrd | cpio --quiet --to-stdout -i 'usr/lib/modules/*/modules.builtin' | grep virtio
xz -dc initrd | cpio --quiet -t | grep -E 'virtio_(mmio|console|net|blk|pci)'
```

The ISO label is `Rocky-9-9-x86_64-dvd`, matching the profile. The
built-ins include virtio PCI. The archive has virtio console, network
and block modules. Neither listing includes virtio_mmio. The existing
[PCI configuration](../../platform/guest-vmm/x86_config.c) exposes a
host bridge and power management. The [device dispatcher](../../platform/guest-vmm/x86_virtio.c)
uses MMIO. Passing a driver name cannot supply a missing transport.
Testing a virtual PCI frontend is tracked in
task_0a88cd6e034e4219808e367dd961ccc2. Keep the guest on emulated devices,
retain the MMIO profiles and require stage-two reads and an interactive
console before changing the support matrix.

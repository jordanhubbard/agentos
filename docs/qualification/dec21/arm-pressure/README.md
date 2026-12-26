# ARM collector interference

[Acceptance](../../acceptance.md#arm-observer-under-collector-pressure)
and [ordinary media procedure](../../runbook.md#arm-audit-kit-5we5mi).
Use the same build environment and run the following in a local checkout.

```sh
set -eu
cargo test --offline -p xtask
make qualification-desktop-write
make test-host policy-check
for trial in 1 2 3 4
do
    timeout -k 15 820 make qualification-arm
done
PC99_BYTES=8000000000 PI5B_BYTES=16000000000 timeout -k 15 900 make qualification-desktop-kit
timeout -k 30 1800 make gate
```

The build overlays first.sha256 on the NVMe base. versions.txt ends with
the source parent then the build base. Retain the generated events.jsonl,
serial files, system descriptions, Microkit reports and result.json
under the qualification evidence directory. See the
[Microkit 2.3.1 manual](https://docs.sel4.systems/projects/microkit/manual/2.3.1/)
for priority, budget and period semantics. This uses the pinned debug
SDK for both boards. Only qemu_virt_aarch64 runs the pressure controls,
on one emulated Cortex-A57 with 2 GiB RAM under TCG.

The pressure build in boards/rpi5/probe.mk replaces only collector.elf
with pressure.elf from boards/rpi5/probe.c. The composition in
xtask/src/qualification/arm.rs changes priority from 97 to 100, above
worker 99 and successor 98, below spinner 101 and observer 104.
Both controls run the same code. The observer sees the same endpoint.
The only difference between controls is a 1000 or 10000 microsecond
reader budget per 10000 microseconds. The serial trace can interleave
the successor's final print with collector output once the observer has
recorded its last reply. Both lines must appear exactly once.

pressure_ms is elapsed host time from launch through observation of all
markers, sampled every 100 ms. Boot times separately include QMP quit.
Each audit-starvation tick counts 4096 completed PPCs. The interval begins
when the host first sees a batch and ends on further progress after at
least two seconds. Tick totals include all batches since launch. These
are observations under emulator load. They cannot establish hard timing
bounds or isolate observer execution cost.

## Observations

| Trial | Bounded reader, ms | Full-budget batches | Observed starvation, ms |
|---|---:|---:|---:|
| arm-IPPPDc | 157 | 22 | 2002 |
| arm-sSz2Fw | 155 | 24 | 2002 |
| arm-34FqBb | 156 | 18 | 2003 |
| arm-coYxW6 | 155 | 23 | 2002 |

[Suite results](trials.jsonl) record the four standalone runs. Per trial,
the JSON lines select boot, pressure and cost events. Text extracts
preserve the agentOS lines of pressure.serial then audit-starvation.serial.
In every bounded run, the reader saw sample zero, the worker retired,
the successor completed and the reader verified the full 16-event tail
with 134 overwrites. Full-budget trials showed continuing reader activity
without worker entry. Each trial matched the same four image digests.
The Pi raw output also matched the retained 5we5mi pair via cmp.
Concurrent builds and the existing soak shared this host. Separate cost
controls varied from −628 to +987 ns/call in median paired differences.
The sign changed across runs. No reliable cost limit follows.

The host runs passed 339 unit tests and six integration cases. The
ignored identical SATA write test passed separately with QEMU. See
checks.txt for summaries. No physical disks were accessed by the tests.

## Paired media

[Kit result](kit.json) uses relative paths. The QEMU rehearsal took
233530 ms for the entire suite. The [source pair](pair.sha256)
matched the existing 5we5mi diagnostic pair for the ISO and both raw
images. Provisioning the desktop to 8000000000 bytes created a new
GPT identity, with the earlier FAT payload digest. Do not mix install
receipts between kits. The 16000000000-byte Pi image matched its earlier
digest. The Pi payload remains unexecuted on Pi hardware.

The new kit is retained at
`_build/evidence/desktop-kit-jDGMGk/boot-kit` on the build host.
Verify its manifest against [kit.sha256](kit.sha256) before use.
Only the QEMU harness uses these files. The following commands assume
the local build environment above, private temporary files, no existing
pc99.raw and the original paired result directory (or a fresh matching
diagnostic pair). Use the original [provisioning receipt](provision.json)
for the expanded disk digest. Rebuilt kits require their own independent
receipt and digests.

```sh
set -eu
proof="$PWD/docs/qualification/dec21/arm-pressure"
kit="$PWD/_build/evidence/desktop-kit-jDGMGk/boot-kit"
(cd "$kit" && sha256sum --strict -c "$proof/kit.sha256" && sha256sum --strict -c SHA256SUMS)
export PAIR_INPUT="$PWD/_build/evidence/desktop-kit-jDGMGk/pair"
(cd "$PAIR_INPUT" && sha256sum --strict -c "$proof/armvirt.sha256")
(cd "$PAIR_INPUT/diagnostics" && sha256sum --strict -c "$proof/pair.sha256")
scratch=$(mktemp -d /var/tmp/arm-pressure.XXXXXX)
export PC99_INSTALLED="$scratch/pc99.raw"
export PC99_INSTALLED_SHA256=03704bb5fb38f25da1fc89b69dde0ed09d52220896b03f57f18f90e8473f01d6
zstd -qd --sparse "$kit/agentos-pc99.raw.zst" -o "$PC99_INSTALLED"
for suite in nodes gateways guest-io guest-recover
do
    timeout -k 20 660 make "qualification-installed-$suite"
done
```

The node suite ran on one Linux host with local mTLS quorum, no onboard
credentials, two restarts and clone refusal. The gateway suite used four
gateways with two rotations and two kills. Lost commands were not retried.
The guest I/O suite checked a successful managed Buildroot create and
destroy with three stale denials, and a lost create reply in a separate
case. Both cases released their slots and refused a busy request.
These are QEMU virt workloads. The physical Pi and HP are outside this
test. No guest ISA conversion or migration occurred.

The separate [recovery case](guest-recover.json) passed in 99449 ms
including setup and teardown. After a lost create reply, the replacement
guest referenced the interrupted instance and reported an inherited
sector. Its handle became stale after destroy. This demonstrates storage
continuity for that probe. RAM and running connections were outside the
test. [Node](nodes.json), [gateway](gateways.json) and [guest I/O](guest-io.json)
receipts also show no children remaining on cleanup.

The full make gate run exited zero. [Board checks](gate.txt) include
25 AArch64, 10 RISC-V and 10 x86-64 pass markers. Two-guest networking
produced 71 VNET success markers. Paths are relative to the gate checkout.

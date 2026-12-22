# Timer completion and console interrupt delivery

[Issue 458](https://github.com/jordanhubbard/agentos/issues/458) ·
[Acceptance](../../acceptance.md#observed-timer-maintenance-before-retry-458) ·
[Commands](../../volume.md#v7-timer-maintenance) ·
[Prior comparison](../timer-load/README.md)

These concurrent runs share an x86-64 Linux host and overlap other
qualification work. The QEMU Arm virt-10.2 Cortex-A57 TCG boards use
the Buildroot v7 512 MiB workload, 250 µs sleep requests, native IPC,
three loopback voters, NBD, a retained TCP flow, a prebooted receiver
and the seven-vmm schedule with pipelined copy and file readback.
The source admission span ends at suspension. The application interval
begins later at controller loss. Neither measures guest downtime.

## First comparison

[Fixed B](fixedB460.json) reached its direct callback but its
[file case](fixedB460-file.jsonl) exhausted 12 attempts over
4625437 µs. All 12 samples had virtual console IRQ 53 in a list
register, three also had virtual timer IRQ 27 and none had a queued
interrupt. The [source resumed](refusal.txt), passed its FP witness,
revoked storage and [released slot 3](fixedB460-release.json).
These snapshots cannot identify an individual interrupt occurrence
or prove the reason for continued occupancy.

| Completed pair | Attempts for 10 cuts | Capture range µs | Direct and file callback times µs |
|---|---:|---:|---|
| [Fixed A and C](replayFixed460.json) | 26 | 105667–3491730 | 5493956, 4262010, 4853684, 4401992 |
| [EOI A and B](replayEoi460.json) | 27 | 104429–403545 | 5882827, 4873367, 4028720, 3878202 |

Both complete pairs passed functional checks and failed deadline replay
with one callback above five seconds each. All 17 EOI waits observed
the next matching generation in 1015–37962 µs with zero timeouts.
[Direct A](eoiA460-direct.jsonl) shows why a completion requires a
fresh check. The next suspension still caught kernel mode.
[Forced withholding](cancel460.json) verified 12 resumes with nine
otherwise eligible cuts. This negative trial does not enter replay.

## Console follow-up

[Console RX and TX](../../../../libvmm/src/virtio/console.c) previously
requested an injection on every completed batch. The distributor clears
the pending bit when loading a list register. Checking only that bit
cannot prevent requesting another injection for the same in-flight
interrupt. The [Arm MMIO callback](../../../../libvmm/src/arch/aarch64/virtio_mmio.c)
already reasserts the level when a cause remains after EOI. Use this
existing mechanism and preserve the queue cause. No slot is cleared
by the new code.

[Fixed B with the change](guardFixedB460-file.jsonl) also exhausted
12 attempts. None had IRQ 53, seven had IRQ 27, and all five with
empty lists were in kernel mode. Its console coalesced 159 batches.
The source [released its slot](guardFixedB460-release.json).
[Forced cancellation](guardCancel460.json) separately withheld four
eligible cuts, resumed all 12 times and verified cleanup.

## Build and replay notes

Use the prior [source list](../recovery-time/documented.sha256), then
[timer-load changes](../timer-load/verified.sha256), then one of these
overlays. Hash lists identify the exercised files. Documentation changed
during the runs. Store raw sibling trial directories locally for full
replay. Each child excerpt here concatenates selected worker and supervisor
events whose timestamps have independent origins.

* [Launch](launch.sha256) covers the first EOI A/B and fixed A runs.
  [Source](source.sha256) adds replay mutation tests and covers fixed
  B/C, the first forced cancellation and [first gate](gate.txt).
  [Replay](replay.sha256) also rejects out-of-order wait events.
* [Console](console.sha256) covers the first guarded fixed and EOI
  matrices. The host compiler rejected an [unused local](build-error.txt).
  [Final](final.sha256) removes it and covers both guarded B runs,
  the second forced cancellation and the updated board gate.
  [Checked](checked.sha256) adds the focused host console test.
  [Report](report.sha256) adds source counter validation to deadline
  replay and covers both guarded C runs and ordinary regressions.
* Run cargo test --offline -p xtask, make test-host policy-check and
  make qualification-desktop-write. See [initial](host.txt),
  [ordered replay](replaychecks.txt), [corrected](corrected.txt),
  [console](checked.txt) and [report](report.txt) results.
  Board commands use timeout -k 30 1800 make gate.
* [Original replay](beforeEoi460.json) and [new replay](replayEoi460.json)
  give the same failed deadline. New reports include per-source samples.
  The historical [loaded pair](../timer-load/spreadSeries459.json)
  reproduced byte for byte. Combining versions of the source counters
  [failed](mixed.txt). Capture span and timer wait measurements are
  local monotonic intervals. No synchronized host clocks are assumed.

## Results after console coalescing

| Loaded series | Accepted cuts | Attempts | Capture range µs | Callbacks below 5 s |
|---|---:|---:|---:|---:|
| [Fixed A and C](pairFixed460.json) | 10 | 23 | 106124–2077350 | 3/4 |
| [EOI A and B](pairEoi460.json) | 10 | 25 | 105866–665640 | 4/4 |
| [EOI A, B and C](tripleEoi460.json) | 15 | 33 | 105456–665640 | 6/6 |

The last row includes the preceding pair. Including the incomplete
fixed B run gives 11 admissions in 12 initiated cuts. Its [direct
transfer](guardFixedB460-direct.jsonl) succeeded before the file trial
exhausted its budget. The remaining three cases never started. EOI
admitted all 15 cuts across three launches, including nine deliberate
timer, RAM or frame-map corruptions rejected at the receiver. All 18
timer waits observed completion in 1042–35990 µs. The complete fixed
pair coalesced 1654 console batches and the EOI triple coalesced 2454.
No rejection sample in these loaded runs contained IRQ 53.

Fixed A and C callbacks took 5291637, 4771714, 4446837 and 4124334 µs.
Fixed B took 4370295 µs for direct transfer. EOI callbacks took 4629065,
4893701, 4624768, 4632901, 4434064 and 4290220 µs. Application intervals
include work outside suspension. They cannot establish guest pause time.

Keep EOI opt-in. The observed exhaustion count fell from one to zero
in this comparison. Unequal sample sizes, concurrent activity and rare
failures leave the long-run effect uncertain. Retain the 12-probe bound,
full state checks, source cleanup and separate deadline verdict.

## Ordinary regression

[Two ordinary matrices](baselineSeries460.json) kept native IPC and
removed the extra Linux timer workload. Fixed retry admitted 10/10
cuts in 11 attempts spanning 109870–284505 µs. The four application
intervals were 4179591, 4989771, 4946160 and 4114119 µs. All six
corruption cases passed their rejection checks. The longer callback
had only 10229 µs of margin. The [updated board gate](guardGate.txt)
passed 45 checks across AArch64, x86-64 and RISC-V. These emulator
measurements leave physical timing and long-duration stability open.

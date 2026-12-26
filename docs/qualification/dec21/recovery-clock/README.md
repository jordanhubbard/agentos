# Supervised guest clock and timer load

[Issue 463](https://github.com/jordanhubbard/agentos/issues/463) ·
[Acceptance](../../acceptance.md#guest-monotonic-clock-across-supervised-recovery-463) ·
[Commands](../../volume.md#guest-clock-under-supervised-timer-pressure)

The [Linux test program](../../../../tests/guest/arm_fp.S) uses its
existing sampling loop and a second process requesting 250 µs sleeps.
No kernel, initrd or VMM change is needed. The downloaded program is a
measurement workload. The application sees no request to save or restore
state. Receipt collection and the stop signal remain test instrumentation.

All cases use AArch64 virt-10.2 Cortex-A57 TCG, 512 MiB Buildroot v7,
a retained TCP flow, native IPC pressure, a private NBD provider and
local quorum. No physical machine or other guest OS was qualified.
The [tools](versions.txt) include the source parent. Both first
builds failed on [missing NBD headers](headers.txt). Point C_INCLUDE_PATH
at the extracted NBD development include directory and LIBRARY_PATH
and LD_LIBRARY_PATH at its library directory. Both concurrent trials
then ran with the [launch overlay](launch.sha256). The [checked
overlay](checked.sha256) tightened ordering and gap validation. The
[final overlay](final.sha256) compares console files with events.
The first dropped ACK run used checked on the prior portable lab
workspace, the second used final in a fresh checkout. The [component
checks](checks.txt) used cargo test --offline -p xtask, make test-host
policy-check and make qualification-desktop-write for the ignored SATA
case. Final replay of the [previous timer-only pair](../timer-eoi/pairEoi460.json)
was byte-identical.

## Retained TCP fault

| Trial | Probe attempts | FIN retry µs | Application µs | Samples | Largest gap ns |
|---|---:|---:|---:|---:|---:|
| [Checked](fin.json) | 8 | 602560 | 4772512 | 61963 | 1825818352 |
| [Final](finFinal.json) | 2 | 352932 | 4520028 | 61526 | 795199360 |

Each trial suppressed one acknowledgment and observed the retry on
the original connection. Compare the [first](fin-direct.txt) and
[second](finFinal-direct.txt) clock lines. Both probes retained the
initial timestamp and reported zero regressions. The injected trials
are separate from full deadline replay. The guest samples are local
to each workload. Each JSONL excerpt identifies worker or supervisor
time. Never subtract across those origins.

## Rapid-sampling results

[A](A.json) completed both recoveries and rejected committed timer
corruption. [B](B.json) also rejected committed RAM damage. Neither
finished all five cases. Their intact observations remain useful but
do not establish a deadline replay pass.

| Trial | Application µs | Samples | Maximum interval ns |
|---|---:|---:|---:|
| [A direct](A-direct.txt) | 4019997 | 53146 | 551289600 |
| [A file](A-file.txt) | 4169807 | 65154 | 1913218288 |
| [B direct](B-direct.txt) | 4210866 | 64971 | 539868720 |
| [B file](B-file.txt) | 4612608 | 63445 | 482137104 |

[A RAM](A-commit-damage.jsonl) had 11 kernel-mode captures and one
EL0 capture with an occupied list register and asserted virtual timer.
[B map](B-commit-map.jsonl) had ten kernel-mode captures and two
EL0 captures with asserted timers. In each case the source resumed
12 times, the original workload retained its vectors and monotonic
clock and the requested corruption never ran. Both [A](A-cleanup.jsonl)
and [B](B-cleanup.jsonl) show revoked storage and slot release.
A's release was recorded by the outer supervisor. An exhausted source
can publish a final sample locally. It cannot serve as receiver evidence.

The [first forced cancellation](cancel.json) failed its injection
requirement because no cut was eligible to withhold. The [second](forced.json)
withheld three, resumed all 12 times and [released the slot](forced-cleanup.jsonl).
The [source workload](forced-direct.jsonl) sampled 72425 times without
a backward reading. Repeat with AOS_INTEGRITY_CASE=irq-cancel after
unsetting AOS_RECOVERY_IRQ. The expected failed supervisor is nested
in a successful parent only when the cancellation checks pass.

[Rapid repeat](repeat.json) on the final overlay completed all five
functional cases. Direct took 4855630 µs and file took 5011982 µs.
The second exceeded the application limit by 11982 µs. Keep its
both_callbacks_under_limit=false. Combining this run and a prior
timer-only matrix failed the profile check. The two incomplete rapid
runs cannot count as another complete matrix.

## Pacing experiment

The [paced overlay](paced.sha256) changes the optional Linux workload
to perform 65536 loop iterations between reads. The original profile
retains 8192. This explores whether spending more time in EL0 makes
a safe capture easier. A wider sampling interval reduces sensitivity
to short clock changes. The sleep worker, v7 admission policy, 12-probe
limit, storage and network checks and application deadline are unchanged.
The [verified overlay](verified.sha256) adds a test for discrimination
of the pacing label. [Checks](verified.txt) use the commands above.
The previous timer-only pair still replays byte for byte.

[Paced B](pacedB.json) and [paced C](pacedC.json) passed all five
functional cases each. [Final replay](replay.json) checked ten
different cuts, 28 suspension attempts, both schedules of guest work
and all four application intervals. Each intact probe kept its clock
origin, advanced and recorded zero backward readings. All six corrupted
imports stopped before a destination clock completion.

| Trial | Application µs | Samples | Maximum interval ns |
|---|---:|---:|---:|
| [B direct](pacedB-direct.txt) | 4733589 | 15132 | 583579520 |
| [B file](pacedB-file.txt) | 4517544 | 19045 | 689313184 |
| [C direct](pacedC-direct.txt) | 4213061 | 14816 | 1429335984 |
| [C file](pacedC-file.txt) | 4552741 | 17172 | 350182192 |

For negative replay copy the two parent result files and the named
sibling result, events, worker events and clock console files into
private scratch retaining the directory structure. The unmodified copy
replayed identically. On B direct change the first hex digit of the
clock-finish record to f, restore the file, then separately remove
worker/clock-start.console. Both failed. Pair B with the rapid repeat
for the mixed-pacing check. See [refusals](refusals.txt).

The pacing experiment did not exhaust in these two launches. This
small shared-host comparison cannot establish a reliable admission
rate or a maximum guest pause. The two profiles are opt-in and the
original deadline remains unchanged.

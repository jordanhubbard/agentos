# Retained-flow source interrupt trials

[Acceptance](../../acceptance.md#source-irq-retries-458) ·
[Reproduction](../../volume.md#source-interrupt-retries) ·
[Previous callback misses](../recovery-time/README.md)

The trusted harness samples the four GICv2 list shadows in
[guest_export.h](../../../../kernel/agentos-root-task/include/contracts/guest_export.h)
after the VMM publishes an admitted or retry state. IRQ 27 denotes
the virtual timer in libvmm/src/arch/aarch64/virq.c. Success needs
a fresh empty list and the ordinary FP, timer, device and RAM checks.
A repeated number might represent a different interrupt occurrence.

Use the same x86-64 Linux host, QEMU Arm virt-10.2 Cortex-A57 TCG,
Buildroot v7, retained TCP, NBD and loopback quorum as the preceding
runs. The pairs overlapped other tests and each other on a shared
host. This small sample cannot establish a worst-case latency,
a change in reliability, or a causal effect on callback time. The
policy acts before ownership transfer and before the timed loss.

## Exhaustion

A [stale header](stale.txt) stopped one isolated build before boot.
The corrected [withhold run](cancel458.json) intentionally failed the
ordinary matrix after [12 attempts](cancel458-direct.jsonl). The
[new negative case](proof458.json) separately verified **12 eligible
cuts withheld and 12 resumes**. Its [worker trace](proof458-direct.jsonl)
shows cancellation without sealing, source progress with a matching
FP witness, revocation including retained reads, writes, flushes and
reconnects, and release of slot 3. The [child](proof458-direct.json)
failed before the barrier with no remaining children. Neither attempt
is a successful migration or a timing sample.

## Source and checks

Apply each three-file hash list over the previous
[manifest](../recovery-time/documented.sha256). The two spread
runs used [launch](launch.sha256). The first fixed run used
[fixed](fixed.sha256) with the admission mutation test added.
[Final](source.sha256) adds the standalone cancellation checker
and release-event collection. The source capture code is identical
across the three lists. The second fixed run and cancellation proof
use this final source. [Initial](checks.txt) and [final](finalchecks.txt)
checks used cargo test --offline -p xtask, make test-host policy-check
and make qualification-desktop-write for the ignored SATA case.

## Recovery replay

The [spread replay](spread458.json) passed across ten distinct cuts.
The [previous pair](old458.json) still failed with three misses and
produced byte-identical JSON to the earlier deadline checker. The new
checker also rejected [mixed policies](mixed.txt), [a duplicated
matrix](repeat458.txt) and [the standalone cancellation](reject458.txt).
For deadline replay use the raw local evidence and its sibling child
directories. The committed results and selected worker events are
summaries. Regenerate the raw inputs with the runbook commands.

| Matrix | Direct callback µs | File callback µs |
|---|---:|---:|
| [Spread A](a458.json) | 4294866 | 4166162 |
| [Spread B](b458.json) | 4014843 | 4331183 |
| [Fixed A](fixed458.json) | 4124843 | 4133498 |
| [Fixed B](fixedB458.json) | 4212488 | 4436246 |

[Fixed replay](control458.json) passed too. Both schedules admitted
10 of 10 sources. Fixed took 102973–186853 µs from request to final
suspension. Spread took 100618–314263 µs. Only [spread B direct](b458-direct.jsonl)
needed a second attempt. IRQ 27 occupied one slot on attempt one and
the next sample was empty. Retain the fixed default. There is too little
contention here to show reduced exhaustion under repeated interrupts.

Across the eight intact paths the journal checks covered 171 acknowledged
records with no HTTP retry. All four matrices rejected timer, RAM and
frame-map corruption after commit. The callback target was met in these
two pairs of runs. Earlier misses preclude a general latency guarantee.
These runs establish neither a physical migration nor a guest pause bound.

# Guest timer pressure and retained-flow FIN loss

[Runbook](../../volume.md#guest-timer-pressure-and-fin-loss) ·
[Acceptance](../../acceptance.md#guest-timer-pressure-458) ·
[Unloaded comparison](../irq-retries/README.md)

These experiments use the preceding Linux x86-64 lab with concurrent
QEMU Arm virt-10.2 Cortex-A57 TCG runs, 512 MiB v7 Buildroot guests,
retained TCP, NBD, native IPC and loopback quorum. The kernel and VMM
are unchanged. Each guest runs a downloaded test program. No hardware,
cross-ISA transfer or real-time bound is established.

## Failures retained

The first four direct attempts observed renewed timer activity but
failed to verify the worker exit. See [fixed A](fixed459-direct.json),
[spread A](spread459-direct.json), [fixed B](fixedB459-direct.json)
and [spread B](spreadB459-direct.json). The [console](fixed459-stop.txt)
already reported the background job done before a separate wait.
Collecting both exit statuses in the signalling command resolved this
failure. Each attempt has a sibling JSONL excerpt.

[Fixed C](fixedC459-direct.json) verified both processes but lacked
a [unique download tail](relay.json). Two client FINs were observed.
No sequence numbers were persisted and the original rejection stands.
The subsequent relay change requires live in-memory proof of a matching
retry and acknowledgment. The earlier failed capture cannot supply it.

## Deterministic network fault

[Direct](fin459.json) dropped one FIN acknowledgment, observed the
guest retry 177852 µs later and verified the subsequent acknowledgment.
The guest returned its digest after 4550213 µs from controller loss.
The trial checked 21 acknowledged writes and at least 1744 native
IPC rounds. This is recovery on a retained lab flow. It does not
establish a 4.55 s pause or uninterrupted service.

[Combined fault](finTimer459.json) added timer pressure and spread
retries. The original Linux process advanced from 526 to 1263 to
1283 completed sleeps and [exited cleanly](finTimer459-direct.jsonl).
The FIN retry took 265613 µs, with 26 writes and 2272 minimum IPC
rounds. The [ordinary direct regression](normal459.json) passed
without injected loss or timer load. Neither standalone fault case
enters a deadline series.

## Source and replay

Overlay the listed source hashes on the [earlier
manifest](../recovery-time/documented.sha256), excluding documentation.
[Launch](launch.sha256) and [unit tests](tests.sha256) correspond to
the failed A and B runs. [Join](join.sha256) covers the corrected
worker waits in C, D and E. [FIN](fin.sha256) adds matching and fault
injection for the first standalone loss. [Final](verified.sha256)
includes relay tests, the combined fault, ordinary regression and
fixed F and G. The optional loss branch is off for matrix runs.
[Host checks](host.txt), [join checks](checks.txt) and [final
checks](finchecks.txt) used cargo test --offline -p xtask,
make test-host policy-check and make qualification-desktop-write.

The updated checker reproduced the [previous unloaded
report](../irq-retries/spread458.json) byte for byte. Pairing spread C
with unloaded A failed with [mixed pressure](mixed.txt).
Use original sibling evidence directories for raw replay or regenerate
with the runbook. The committed JSONL excerpts concatenate selected
worker then supervisor events. Their local clocks have different origins.

## Loaded matrices

Fixed D [failed in its file case](fixedD459-file.json) with
[two FINs](relayD.json) before the relay change. Its successful
[direct child](fixedD459-direct.jsonl) cannot qualify that matrix.

| Completed run | Direct callback µs | File callback µs |
|---|---:|---:|
| [Spread C](spreadC459.json) | 4863463 | 4996749 |
| [Spread D](spreadD459.json) | 4085671 | 4432641 |
| [Fixed E](fixedE459.json) | 4288338 | 4590729 |
| [Fixed F](fixedF459.json) | 4723252 | 4713769 |
| [Fixed G](fixedG459.json) | 4316892 | 4247467 |

[Spread replay](spreadSeries459.json) verified ten distinct cuts
and four intact callbacks across C and D. [Fixed replay](fixedSeries459.json)
did the same on the final relay across F and G. All five complete
matrices denied altered timers, RAM and frame maps. The slowest of
their ten callbacks finished 3251 µs below the limit. The failed
attempts above are excluded from the two complete pairs. These results
do not establish a general latency guarantee.

Spread admitted ten sources in 30 attempts, including five occupied
samples, with spans of 105003–3020560 µs. The [nine-attempt
trace](spreadD459-commit-timer.jsonl) includes both timer assertion
without a list entry and IRQ 27 in the list. Some kernel-mode samples
had empty lists. Fixed F and G admitted ten sources in 19 attempts
including four occupied samples over 105936–2468739 µs. Fixed E
separately admitted five in six attempts. Both policies had zero
exhaustions here. The relay versions and concurrent load differed.
Keep the existing default. These data show no reduction in exhaustion.

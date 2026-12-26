# Guest scheduling and callback timing

[Issue 465](https://github.com/jordanhubbard/agentos/issues/465) ·
[Acceptance](../../acceptance.md#guest-callback-scheduling-with-page-pressure-465) ·
[Commands](../../volume.md#guest-priority-during-supervised-recovery)

Same shared Linux host, ARM QEMU configuration, Buildroot workload,
retained connection, storage and failure points as the [concurrent
baseline](../live-pages/README.md). The [serial control](serial.json)
ran one matrix at a time with the baseline code. Other host activity
including soak tests continued. In each subsequent pair two independent
checkouts ran concurrently. The FP-only pair used [these source hashes](both.sha256).
The [second overlay](workers.sha256) also allowed lowering the timer
process priority. Hashes cover changes from 2827e882fa.

Times are host microseconds. Dispatch is callback time minus the
guest window recorded by replay. That window includes networking and
host scheduling. Progress counts full 4096-page generations between
the two receiver tick samples. Each link gives the parent evidence.

| Policy | Path | To dispatch | Dispatch to callback | Callback | Progress |
|---|---|---:|---:|---:|---:|
| Serial | direct | 2599081 | 1413405 | 4012486 | 20 |
| Serial | file | 2795533 | 2637247 | 5432780 | 22 |
| [FP A](niceA.json) | direct | 3068701 | 1301804 | 4370505 | 25 |
| FP A | file | 3275170 | 1775849 | 5051019 | 19 |
| [FP B](niceB.json) | direct | 2894166 | 1488601 | 4382767 | 20 |
| FP B | file | 2849546 | 1199957 | 4049503 | 21 |
| [Both A](bothA.json) | direct | 2843822 | 2236197 | 5080019 | 11 |
| Both A | file | 2579170 | 1339089 | 3918259 | 12 |
| [Both B](bothB.json) | direct | 2713701 | 2103716 | 4817417 | 1 |
| Both B | file | 2671985 | 1877145 | 4549130 | 5 |

The serial file miss rules out requiring a second matrix to reproduce
the problem. Lowering the FP process priority yielded shorter guest
windows in these four trials than the corresponding default pair.
The slowest FP file trial also spent 3275170 µs reaching dispatch.
Lowering the timer priority left little writer progress in one case.
These small samples do not isolate a causal effect from host load.
Neither scheduling experiment qualifies the deadline. Both remain
opt-in. Keep the original timing limit, FP integrity, full page
coverage, retention and exclusive storage checks for further work.

[FP-only checks](checks.txt) and [both-worker checks](workers-checks.txt)
cover cargo test --offline -p xtask, make test-host policy-check and
make qualification-desktop-write. The last hash in the first file
covers the byte-identical failed baseline replay.

All five matrices here passed integrity, including 15 expected
refusals before activation. [FP replay](priority.json) and [both
workers replay](workers.json) each rejected one callback out of four
on timing. [Mixed runs](errors.txt) pairing serial with niceA or
niceA with bothA failed on inconsistent workload profiles. The
final verifier also reproduced the unmodified concurrent baseline
report byte for byte.

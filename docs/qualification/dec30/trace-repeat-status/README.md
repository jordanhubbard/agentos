# Adjacent STATUS replies · #492

The [drain experiment](../trace-ready-drain/) left expensive STATUS
intervals. This [private serial server patch](trial.patch.gz) tests
whether the active PL011 thread can reduce work between consecutive
STATUS calls. It retains the last successful reply in private memory.
A hit requires the same badge and slot, a fresh ownership check and
the expected message envelope, opcode and payload size. Unused payload
words are ignored. Other dispatches, including IRQ handling, clear
reuse before processing. The encoder still writes eight reply words.

[Criteria](criteria.txt), [launch order](order), [base](base) and
[toolchain](versions) describe the screen. Each paired boot keeps its
own plain arm. The stock boots provide separate controls. No production
source was changed. CPU affinity restricts placement on a shared host
and does not reserve cores. These samples cannot establish causation.

## Reproduction

Run in a disposable build of the recorded base with the pinned SDK,
vendor revisions and e set to this absolute evidence directory.
For each row of the launch order use v=trial for trial and rx,
v=fault for fault, and an empty v for stock and restored.
Use target=test-serial-rx-pressure for rx and test-trace-paired otherwise.

```sh
if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -; fi
timeout -k 10 580 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300
if test -n "$v"; then gzip -dc "$e/$v.patch.gz" | git apply -R -; fi
git diff --exit-code
sha256sum _build/qemu_virt_aarch64/agentos.img
```

Replay the archived captures on the branch containing this report.

```sh
make GUEST_OS=none qualification-trace-repeat-status-replay
make GUEST_OS=none qualification-trace-repeat-status-screen
```

## Results

[Replay](replay.gz) passed. The [cost screen](screen.gz) exited 2.
Numbers are percent median throughput loss and p99 elapsed growth
relative to each boot's own untraced arm, rounded to two decimals.
Acceptance uses unrounded values strictly below 5 and 10 respectively.

| Boot | Direct loss / growth | Batch loss / growth | Combined loss / growth |
|---|---:|---:|---:|
| stock 1 | 8.32 / −7.56 | 45.84 / 47.59 | 46.12 / 47.61 |
| stock 2 | 8.94 / 0.95 | 46.39 / −28.28 | 45.20 / −28.17 |
| stock 3 | 1.21 / −8.62 | 48.00 / −15.46 | 47.27 / −15.44 |
| trial 1 | 9.80 / 4.23 | 47.30 / 50.50 | 47.22 / 50.44 |
| trial 2 | 4.12 / 0.10 | 14.09 / 85.44 | 8.70 / 85.41 |
| trial 3 | 0.73 / 0.38 | 43.20 / 19.53 | 43.29 / 19.49 |

Two trials met both direct limits. All three missed both batch limits.
No variant passed all scopes even once. The candidate did not advance
to the 30-boot gate. The original workload and limits remain in force.

[RX pressure](paired/rx.log.gz) sent 40 bursts of 1,024 bytes.
The [fault variant](fault.patch.gz) changed baud data only on a hit.
The [parent](paired/fault.log.gz) rejected the idle-slot response and
Make exited 2. Replay rejects a substituted failure reason. The
[restored boot](paired/restored.log.gz) used the original image and
passed the protocol again. This establishes execution of the hit
branch in the fault variant. It gives no hit count for the trial.
Close/reopen, reconfiguration, cross-badge and malformed-frame sequences
would require targeted tests before deployment. No physical timing or
release claim follows.

[Prior replays](prior.gz) ran with
`make GUEST_OS=none qualification-trace-ready-drain-replay qualification-trace-ready-spans-replay qualification-trace-status-words-replay`.
[Host regression](host.gz) used `make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"`.

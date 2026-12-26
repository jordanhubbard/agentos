# Does waiting for the child first improve serial cost?

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) remains open.
Nine single-vCPU Arm virt TCG boots passed the functional checks.
Only one met all three cost limits. Neither change merits promotion.

| Order after exhausting the pool | Direct passes | Batch passes | Combined passes | All three |
|---|---:|---:|---:|---:|
| 0 probe, wait, validate, suspend | 2/3 | 2/3 | 2/3 | 1/3 |
| 1 wait, probe, validate, suspend | 0/3 | 1/3 | 1/3 | 0/3 |
| 2 wait, suspend, probe, validate | 1/3 | 2/3 | 2/3 | 0/3 |

The child signals after publishing a response and can still consume CPU.
All variants retain the exhausted pool until teardown. The table counts
boots, not calls. The sum of 100 waits ranged from 5.58 to 9.39 million
ticks at order 0 and 0.38 to 3.19 million at orders 1 and 2. Shorter
waits did not reliably improve cost. The measurements include scheduling
and extra counter reads. Concurrent jobs shared this host.

[Report](report.json) uses the 62.5 MHz guest counter. Span runs from
after exhaustion until validation and suspension finish, before teardown.
Probe includes the last stalled drain. Other is span minus probe and wait.
The span has no independent deadline. Retain the [original functional and
cost checks](../../trace-batch.md). No lab timing qualifies a release.

## Reproduce

Use the [lab setup](../../runbook.md), release SDK 0.8.0, QEMU 10.2.1.
Start at 026fb718934ed7fa2261eb5c3ceb3ed5c786e588 in a disposable checkout
before the response ownership change. Check the base against [inputs](inputs)
and apply [join.patch](join.patch) once. Set JOIN_ORDER in the patched
parent to the second digit of each run. Execute 10 11 12 21 22 20 32 30 31
sequentially. Record combined output, exit code and image SHA-256 per run.

```sh
taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
sha256sum _build/qemu_virt_aarch64/agentos.img
```

On the evidence branch replay the captured logs with
`cargo test --offline --locked -p xtask --lib child_completion_intervals`.
The test checks image stability within each variant, distinct timing vectors,
counter containment, receipts, missing and malformed rows and exact report
serialization. The ordinary reader rejects lab rows even without the label.

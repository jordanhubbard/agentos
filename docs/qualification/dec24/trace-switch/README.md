# Static serial dispatch under paired pressure

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Private patch](dispatch.patch) ·
[Offline replay](../../../../xtask/src/qualification/trace_calls.rs)

The [previous IPC bounds](../trace-tcg/README.md) put all three
direct p99 misses above the limit before post-return work. The
[serial PD](../../../../services/serial-mux/serial_pd.c) registers
the same six handlers every time. Test a switch in place of that
table and its indirect calls, passing the endpoint directly to the
receive loop. Keep the full request and reply, header checks, owner
and open validation, handler bodies, UART interrupt path, 4% budgets,
workload and clock. A post-measurement marker excludes this build
from the ordinary gate.

|Serial ELF|Text bytes|Data bytes|BSS bytes|
|---|---:|---:|---:|
|[Original](control-size.txt)|31108|32|7176|
|[Switch](switch-size.txt)|29316|32|6152|

The [original](control.asm.gz) and [experimental](switch.asm.gz)
linked code differ beyond the dispatch site. A smaller ELF does
not demonstrate fewer elapsed guest ticks.

All three paired boots passed the protocol gate. Each used the
same image, alternated 100 pairs, verified rejection of foreign and
malformed requests, retained pool pressure, checked ordered decisions,
loss and recovery and met the one-second deadline. The separate
[RX image](rx.log.gz) passed both IRQ payloads, overflow, recovery,
transfer-page isolation and malformed-header checks. The extended
[host tests](../../../../tests/platform/test_serial_stall.c) passed
on [both](control-host.log.gz) [implementations](switch-host.log.gz).
After close and reassignment the previous badge got the same bad-slot
reply as for two out-of-range slots on all five indexed operations.
Unused reply bytes were zero and the client table stayed unchanged.
This tests the dispatcher with a host register page. It cannot establish
kernel badge provenance or physical UART behavior.

|Run|Direct|Batch|Combined|
|---|---:|---:|---:|
|1|1.58 / −20.38|0.15 / 96.31|0.36 / 93.11|
|2|5.48 / −97.01|−2.07 / −33.17|−2.05 / −42.66|
|3|3.23 / −21.75|5.35 / −33.33|9.64 / −33.31|

[Median rate loss / p99 latency increase](data.jsonl) in percent
must be strictly below 5 / 10 in every column per boot. All three
missed. Do not promote the switch or start a 30-boot qualification.

## Reproduction

Use the [paired setup](../trace-paired/README.md#procedures) with
QEMU 10.2.1 and [source IDs](base.gz) at 04c8e40364. For the
additional slot checks include the test file from this evidence
revision. Set PROOF to this directory in a disposable checkout.

```bash
set -eu
git apply "$PROOF/dispatch.patch"
make test-log-ring-host
for id in switch-1 switch-2 switch-3 rx; do
    goal=test-trace-paired
    if test "$id" = rx; then goal=test-serial-rx; fi
    timeout -k 15 540 taskset -c 4-7 make -j4 "$goal" QEMU_TEST_TIMEOUT=300 >"$id.log" 2>&1
    sha256sum _build/qemu_virt_aarch64/agentos.img >"$id.sha256"
done
git apply -R "$PROOF/dispatch.patch"
make test-log-ring-host
```

On the evidence revision use
`cargo test --offline --locked -p xtask static_serial_dispatch_pilots`.

[make test-host](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 514 tests with ten ignored on the [host sources](host.gz).

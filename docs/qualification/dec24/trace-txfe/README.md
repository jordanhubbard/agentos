# PL011 transmit polling and serial trace cost

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Lab patch](txfe.patch) ·
[Replay](../../../../xtask/src/qualification/trace_calls.rs)

The collector sends trace lines through the serial PD that also answers
the measured status requests. The ordinary driver polls the full bit
before each byte. The trial samples the empty bit as well. Only an
empty, non-full observation permits a group of up to 16 payload bytes.
A nonempty observation permits one byte. Each RPC starts with no space
assumed and keeps the original shared blocked-poll limit. The partial
write injection forces another check. Banners remain on the ordinary
path. No change to IRQ ownership, mappings, service protocol, schedule,
guest clock, private pool pressure or workload.

[QEMU 10.2.1 PL011](https://github.com/qemu/qemu/blob/v10.2.1/hw/char/pl011.c#L211-L229)
writes each byte synchronously to the character backend. Fewer flag
reads do not remove those writes. This experiment assumes one writer
and models space only within a single request. It gives no physical
FIFO capacity or timing assurance. Do not apply it to hardware.

## Results

All three 100-generation paired boots on the same image passed the
protocol and deadline checks. Signed [median rate loss and p99
increase](data.jsonl) in percent must be below 5 and 10 respectively
in each column.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|1|1.20 / 2919.56|−4.77 / −9.44|−4.17 / −9.45|
|2|0.00 / −96.59|1.68 / −0.08|0.78 / −0.18|
|3|−0.58 / 15847.85|−0.94 / 30.73|−0.75 / 31.18|

Only boot 2 met all limits. In boots 1 and 3 the traced direct p99
samples spent 2477559 of 2477727 and 2953276 of 2953701 ticks in
IPC, respectively. The plain p99 was 82056 and 18521 ticks. Each
mode has its own p99 generation. Changes to scheduling or a particular
collector transfer cannot be inferred from these numbers. Retain
the ordinary driver and do not advance this variant to 30 boots.

The [host regression](../../../../tests/platform/test_serial_stall.c)
checked lengths 0 through 257 and UINT32_MAX against both the
[ordinary](control.log.gz) and [experimental](experimental.log.gz)
dispatchers. It compares the final data register, receipt, cumulative
counter, stalled bit and the following full FIFO denial. The patch
also tests the window directly with a register page. QEMU separately
verified [partial write and recovery](rings.log.gz), [three isolation
probes](isolation.log.gz), [collector fault and 32 retained drops](fault.log.gz)
and [IRQ payloads, overflow and recovery](rx.log.gz). The isolation
Make target runs three boots. Its digest covers only the final image.

## Reproduce

Use the [paired environment](../trace-paired/README.md#procedures)
at 2f21c9a97a with [these input IDs](base.gz). Include the additional
test_serial_stall.c assertions from the evidence revision to repeat
the expanded host checks. Set PROOF to this directory and use a
private local checkout with trace overrides cleared.

```bash
set -eu
make test-log-ring-host
git apply "$PROOF/txfe.patch"
make test-log-ring-host
for goal in test-trace-paired test-trace-paired test-trace-paired \
            test-log-isolation test-log-collector-fault test-serial-rx test-log-rings; do
    timeout -k 15 540 taskset -c 4-7 make -j4 "$goal" QEMU_TEST_TIMEOUT=300
done
git apply -R "$PROOF/txfe.patch"
```

On the evidence revision use
`cargo test --offline --locked -p xtask txfe_serial_pilots`.

[make test-host](host.log.gz) passed. The [xtask suite](xtask.log.gz)
passed 515 tests with 10 ignored on the [host sources](host.gz).

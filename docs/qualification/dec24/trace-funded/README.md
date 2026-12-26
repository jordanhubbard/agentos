# Caller-funded serial requests under pressure · #492

On f535169050486f4738aa61a09280beb97e84da3e, combine the
[register experiment](../trace-register/README.md) with the
[budget experiment](../trace-donate/README.md) and retain pool pressure.
The lab patch uses a versioned single-word status request and three
reply words, with the serial scheduling context attached to its IRQ
notification. See [MCS scheduling contexts](https://docs.sel4.systems/Tutorials/mcs.html)
and [kernel endpoint handling](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/endpoint.c#L146-L159).
The observed messages establish setup and behavior. These runs did
not measure kernel fast path selection or attribute every tick to a caller.

Use a disposable tree of the revision above with the patches from this
directory. Apply funded.patch via git apply, run
`taskset -c 28-31 make test-trace-paired QEMU_TEST_TIMEOUT=300` three
times, apply ../trace-icount/short.patch and repeat. Apply rx.patch,
run `taskset -c 28-31 make test-serial-rx QEMU_TEST_TIMEOUT=300`,
reverse only short.patch and repeat RX. Timeout 540 seconds per Make
invocation. base.gz records source object IDs before patches. Each run
has its compressed log, exit status and board image digest. These are
Arm QEMU diagnostics, outside release eligibility.

Each 100-pair test passed functional checks. Values from data.jsonl
are median rate loss / p99 latency change in percent. Both must be
strictly below 5 / 10 for each mode. Drain is the maximum in rounded ms.

|Run|Direct|Batch|Combined|Drain|
|---|---:|---:|---:|---:|
|normal-1|22.69 / 188.85|1.60 / 52.13|1.65 / 52.19|151|
|normal-2|8.07 / 3.95|1.10 / 2.91|1.57 / 2.89|596|
|normal-3|14.42 / −0.05|2.25 / −0.97|4.27 / −0.96|596|
|short-1|9.67 / 0.21|1.17 / 19.56|2.57 / 3.72|660|
|short-2|4.65 / −80.60|4.03 / 22.02|4.08 / 22.01|404|
|short-3|16.79 / −80.58|1.82 / 1.62|1.86 / 1.62|201|

Both RX boots passed IRQ payload, parity, unauthorized slot, wrong
operation, closed slot and quota recovery assertions. Only short-2
met the direct limit and both other modes missed p99 there. No boot
passed all costs. Keep production scheduling and ABI unchanged. A
change in budget attribution would additionally require starvation
and interference analysis under independent client budgets.

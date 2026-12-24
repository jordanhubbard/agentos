# ARM serial pressure qualification (#490)

The [prior comparison](../serial/README.md) found a 1008.47 ms plain
request in the default 10/1000 ms profile. The new **test-only** image
halves both values for the parent and serial service. Both still get
1% each, with unchanged scheduling context sizes, priorities, refill
slots, log drain, endpoints, mappings and IRQ ownership. There is no
change to normal images, the original child test or the 4% batch image.

## Run

Use the [lab toolchain](../../runbook.md) and the December 23
guest-disk qualification lockfile. On Linux with four available logical
CPUs (here 24–27), reserve space for eight concurrent 2 GiB boards.
Leave AOS_TRACE_BATCH unset. Use an isolated checkout per build.
The pressure target builds once. ChildGuard reaps each QEMU and the
private CC sockets disappear when the wave ends.

```sh
sha256sum -c docs/qualification/dec24/peer-pressure/sources.sha256
taskset -c 24-27 make test-peer-pressure QEMU_TEST_TIMEOUT=300
make test-trace-batch
cargo test --locked --offline -p xtask
make test-host policy-check
make gate
```

The [runner](../../../../xtask/src/cmd_test.rs) retains separate serial
and stderr logs in the printed directory under _build/evidence, plus a
JSON report after each wave. A passing report requires all 24 boards.
Loader and image hashes must still match after each wave. Root counts
successful scheduling calls and reports them at the terminal fault
handler installation through the existing serial service. Each board
must complete 100 pool revocations, prove no stale capability, verify
all 100 trace outcomes and paired timing rows, detect 32 incomplete
writes, recover collector progress, reject invalid access, and fault
on the withheld page. These checks cover the exercised participants.
They cannot prove fairness for unrelated tasks.

## Results

[24/24 finished](report.json) in three waves of eight on QEMU 10.2.1
TCG AArch64 virt. See [marker excerpts](markers.txt). The longest
board wait was 57.841 s. The largest observed plain and traced samples
were 496.661 and 497.340 ms respectively across 2,400 pairs. This
is an observed bound under this load. The 1 s limit remains strict.
All 24 missed the direct tracing cost target and the separate
[batch](batch.txt) passed the protocol but missed the p99 target.
See [#492](https://github.com/jordanhubbard/agentos/issues/492).

* On an [earlier build](terminated.sha256) SIGTERM to the first private
  QEMU during generation processing caused a [failed wave](terminated.json)
  despite its zero exit status. Seven peers completed.
* The [first root reporting attempt](uart.sha256) used direct UART
  output after root had transferred its mapping. [Eight failures](uart.json)
  preserved the missing parent evidence. The final version uses IPC.
* On [final sources](sources.sha256), setting QEMU_TEST_TIMEOUT=1
  [failed all eight waits](timeout.json) and stopped before wave two.
  All child PIDs were gone after each invocation. The CLI also rejected
  --no-build, --keep-running and AOS_TRACE_BATCH=1 with --peer-pressure.

[Default regression](gate.txt) on the same sources over 47d0b3d41a
passed 25 AArch64, 10 generic x86 and 10 RISC-V checks. The original
profile still reached 991.812 ms traced in that run. xtask passed
389 main tests with one ignored. Host tests and policy checks passed.

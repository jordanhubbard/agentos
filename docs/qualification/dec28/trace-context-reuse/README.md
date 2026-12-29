# One scheduling context across 100 child lifetimes

[Issue #492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Base commit and tools](versions) ·
[Boot order](order.txt) · [Captures](paired/)

The [fresh context trial](../trace-child-budget/) measured 7.21% charged
across repeated child creation. This separate Arm QEMU profile tests
whether a single MCS context can survive teardown while preserving a
shared CPU budget. It keeps the ordinary 10 ms per second setting.

## Protocol

[Root](../../../../kernel/agentos-root-task/src/main.c) configures the
context once outside the child's untyped pool. It moves the cap to the
parent and withholds SchedControl. The [helper](../../../../libs/pd-support/child_spawn.c)
binds that context with no fallback allocation. The
[parent](../../../../tests/child-spawn/parent_pd.c) checks slot 48 for
absence every generation, exercises serial IPC with 60 chunks allocated,
checks the gift and completion, suspends the child, unbinds it, requires
IllegalOperation on a second unbind, revokes the pool and checks TCB
absence. Two Consumed reads must succeed with zero on the second.
The pinned [seL4 scheduling context implementation](https://github.com/seL4/seL4/blob/e60776acc31097ca063806c257f07a3ec05eacf8/src/object/schedcontext.c)
separates clearing consumption from configuring refills. The existing
failed endowment and subsequent withheld-frame fault tests still apply.

The [checker](../../../../xtask/src/trace_retained.rs) starts elapsed
time immediately before generation one and samples after accounting
at each teardown. At 62.5 MHz the cumulative allowance in microseconds
is 10000 + floor(elapsed ticks / 6250). Peak excess below means charge
above the rate alone. All 100 prefixes per boot passed. Each boot
charged more than one initial budget in total.

| Boot | Guest seconds | Charged µs | Share | Peak excess µs |
|---|---:|---:|---:|---:|
| 1 | 48.873 | 275301 | 0.5633% | 7097 |
| 2 | 66.229 | 351715 | 0.5311% | 9506 |
| 3 | 56.388 | 304048 | 0.5392% | 4920 |

This covers a single trusted parent and sequential replacements.
Elapsed time includes stalls and other threads. Charge excludes work
on other contexts. No sliding-window guarantee, hostile parent,
cross-tenant reuse, latency improvement, hardware result or formal
assurance follows. Ordinary scheduling policy stays unchanged.

## Reproduction

Use the SDK and tool versions in [versions](versions) and set SEL4_SDK
and MICROKIT_SDK to the same SDK directory. Run from the checkout root.

```sh
for n in 1 2 3; do
    timeout -k 15 500 taskset -c 8,10,12,14 make -j4 test-child-budget-reuse QEMU_TEST_TIMEOUT=300 || exit 1
    sha256sum _build/qemu_virt_aarch64/agentos.img
done
make test-trace-paired QEMU_TEST_TIMEOUT=300
make test-child-spawn QEMU_TEST_TIMEOUT=300
make test-host
make GUEST_OS=none policy-check
cargo fmt -p xtask -- --check
cargo test --offline -p xtask
```

Adapt CPU affinity to the host. Fresh timings vary. With cached Cargo
dependencies, replay the archived series without the SDK and repeat
the 55 earlier checks with the following commands.

```sh
unset MICROKIT_SDK SEL4_SDK SCHED_WORK
make GUEST_OS=none qualification-trace-context-reuse-replay
make -k GUEST_OS=none $(cat docs/qualification/dec28/trace-context-reuse/targets.txt)
```

## Evidence and exceptions

* [Exploratory boot](first.log.gz) exited successfully but lacked
  visible root confirmation. The final profile delays that report
  until the serial service is available. Replay requires rejection
  of the exploratory log and three distinct complete captures with
  matching pinned image identities. [Initial replay](replay.gz)
  failed on the missing .log filename component. [Corrected replay](replay2.gz)
  passed after renaming the archive. [Deletion tests](negative.gz)
  removed the last charge or root report in separate copies of boot 3.
  Both were rejected.
* [Ordinary paired boot](stock.gz) passed its functional assertions.
  The subsequent comparison with the prior stock image failed (exit 1,
  cd9abf10 versus a541c591). Recompiling the three edited C units
  with the ordinary paired compile flags against the base and current
  sources produced [matching objects after llvm-objcopy --strip-debug](compare.gz).
  Unstripped hashes differed. Full image equivalence remains unverified.
  Keep the historical hash pins.
* [Default spawn](spawn.gz), [host and policy](host-final.gz),
  [Rust tests](rust-final.gz) and [prior replays](history.gz) record
  separate checks. The Rust library reported 639 passes and 88 ignored.
  No full OS gate or physical qualification ran.

# Serial priority and requester yields · #492

The static [Arm descriptor](../../../../kernel/agentos-root-task/src/system_desc_aarch64.c)
sets requester 150, serial 225 and collector 235. The generated
child-spawn TOML on 57c46e9a21 recorded 150, 100 and 160. As documented
in [agentos.toml](../../../../kernel/agentos-root-task/agentos.toml),
those are metadata. The root task uses the descriptor for SetSchedParams.

## Failed initial assumption

I initially used the metadata to predict an inversion in the default
image. The low and high patches override serial to 100 and 155 respectively.
Both incorrectly expect collector 160. All six initial tests failed.
The first three and high-1 hit drain deadlines in generations 24, 34,
32 and 22. No complete yield report exists for them. The remaining
two reached the end but lacked the binding receipt. Neither is valid
timing evidence. Keep those logs and patches for reproduction.

## Corrected experiment

Use separate private trees of 57c46e9a21d3bf973a7faaf839a5c353899f961e
on Linux, QEMU 10.2.1 Arm virt TCG, Microkit SDK 0.8.0 release, Rust 1.98.
Apply one patch at a time with git apply. The source manifest before
patching is base.gz. For low and high use CPUs 28-31. For p100, p155
and p225 use 12-15. Run three times per patch.

```
timeout -k 20 540 taskset -c 12-15 make test-trace-paired QEMU_TEST_TIMEOUT=300
# Also after the last p155 boot
timeout -k 20 540 taskset -c 12-15 make test-serial-rx QEMU_TEST_TIMEOUT=300
```

The corrected patches require all three priorities at the successful
scheduling bindings. The requester increments a counter at each Yield
inside the paired wait and prints 100 ordered rows after the measurements.
The counter adds work. This is a diagnostic on a shared Linux host.
The three p225 boots explicitly request the original serial priority.
No production scheduling or capability changes follow from this experiment.

|Serial priority|Boots with binding and protocol|Drains without yield|Drains with yield|Total yields|All cost limits|
|---|---:|---:|---:|---:|---:|
|100|3/3|0|300|394|1/3|
|155|3/3|298|2|2|1/3|
|225|3/3|299|1|2|0/3|

[Timing rows](data.jsonl) preserve direct, batch and combined values.
Only p100-3 and p155-2 met all costs. RX, denial and quota recovery
passed at 155. The 225 results reject repeated requester yields during
drain as a necessary cause of misses. p225-1 and p225-3 never yielded
in that loop, but missed direct and combined p99 respectively. The
other scheduling points inside each 64-call batch remain relevant.

The [follow-up](../trace-cutoff/README.md) records priorities after
successful binding in the ordinary pressure build and brings both
metadata entries into agreement. The new series reader rejects the
lab priority and yield markers. Original diagnostics above use the
earlier launcher.

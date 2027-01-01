# Readiness timing on one virtual CPU

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Setup](../cm5-six-vmm/)

Four mixed Arm and x86 QEMU TCG runs at 34072b40 with the new
diagnostics. Slot 2 had a single-vCPU Arm Ubuntu guest behind an
agentOS VMM. The other five workers and coordinator booted Linux
directly. These are Mesa software Vulkan tests on a shared host.
The previous [mixed trial](../cm5-six-vmm/six-legacyg/sel4-vulkan-late/2.log.gz)
expired readiness at 15,375 ms. Here are slot 2 guest milliseconds.
Setup spans the end of the CPU reference to device creation, including
loader and device enumeration. Reap is the supervisor measurement.
The last column measures a separate deliberately delayed tile.

| Log | Setup | Reap | Expired tile |
| --- | ---: | ---: | ---: |
| [Default 1](default1/2.log.gz) | 9638 | 13622 | 15048 |
| [Passive 1](passive1/2.log.gz) | 9843 | 14070 | 15049 |
| [Passive 2](passive2/2.log.gz) | 9506 | 13399 | 15111 |
| [Default 2](default2/2.log.gz) | 9736 | 13866 | 15050 |

The two passive trials span both default measurements. Keep the
original OpenMP policy. Setup accounted for most elapsed time in
all four runs. Logging, cold startup and variable host load limit
interpretation. These measurements give no readiness guarantee.

The original dispatch checker accepted all four records. The stricter
checker went live in the fourth run and [failed](default2/build.log.gz).
It correctly rejected a stray begin emitted on the deliberately rejected
CPU-only connection in [slot 0](default2/0.log.gz). All four captures
have this defect. Preserve their original verdicts. Replay requires both
successful credit validation and rejection of the incomplete timings.

After restricting begin to shader probes the [new live run](corrected/result.json)
passed. [Slot 2](corrected/2.log.gz) took 13,856 ms through cleanup,
including 9,843 ms from reference completion to device creation. Its
intentionally late tile expired at 15,043 ms. The [coordinator](corrected/6.log.gz)
accepted 24 credits from 25 dispatches. [Replay](replay.log.gz) also
rejected eight edits to the corrected timings, including a missing
stage, duplicate stage, wrong order, clock regression, overflow,
absent cleanup, signed duration and all markers missing.
[Host tests](host.log.gz) passed.

## Reproduce

Use the toolchain, private sysroot and pinned x86 kernel in the
[mixed setup](../../../../tools/cm5-pool/README.md). Use a fresh
CM5_LAB per run. Host CPU numbers are specific to this i9-14900KF.

    masks="0,1,16-17 2,3,18-19 10,11 6,7,20-21 4,5,22-23 8,9,24-25 12-15"
    timeout -k 10 1800 taskset -c 0-31 make -j6 test-cm5-arm \
        CM5_ARM_CASE=sel4-vulkan-late CM5_QEMU_CPUS="$masks" \
        CM5_ARM_SYSROOT="$SYSROOT" CM5_X86_KERNEL="$XKERNEL" CM5_LAB="$(mktemp -d)"
    make qualification-cm5-six-replay qualification-cm5-probe-replay qualification-cm5-dispatch-replay GUEST_OS=none
    taskset -c 16-23 make test-host

For the experimental policy only, apply [the passive patch](passive.patch.gz)
with gzip -dc and git apply. To reproduce the stray marker replace
`page->probe && page->stage == CPU_THEN_COMPUTE` with `page->probe`
in the begin call. The first three launches used the original dispatch
checker without the timed argument. Run the current checker with timed
to reproduce the rejection. Never reuse guest credential material.

## Six-board regression

Using [the six-board masks](../cm5-six-vmm/) and
`make -j6 test-cm5-arm CM5_ARM_CASE=six-vulkan-cut` the
[live run](six-vulkan-cut/build.log.gz) passed with seven shader
checks across six guests. Initial probes through cleanup ranged
from 7,529 to 7,653 ms. The [coordinator](six-vulkan-cut/6.log.gz)
discarded 16,404 bytes after a [board kill](six-vulkan-cut/cut.json)
and retried once. All 196,608 output pixels matched. The timing
replay also checks this launch in Arm mode. These results do not
qualify physical GPUs, DMA protection or upper bounds on latency.

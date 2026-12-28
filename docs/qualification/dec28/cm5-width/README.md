# CM5 pool admission at short Vulkan tile lengths

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions and base revision](versions) ·
[Worker](../../../../tools/cm5-pool/compute.c) ·
[Fault fixture](../../../../tools/cm5-pool/bad-width.patch)

A 24-word map across six workers can use four words per tile. At 25
words the first tile has five. The old admission dispatch checked only
65,535 words. The fixture adds three to every result only when the
descriptor's runtime array length equals the selected short length.

In [the baseline](before-logs.tar.gz), the new four-word fixture ran
against the original worker. The coordinator logged "joined 0 after
map 0" before timing out waiting for peers. Make exited 2 as expected.
The final worker probes both prefixes with fresh input before the full
vector. It waits on a fence between dispatches and reuses one pipeline.
Normal jobs continue to dispatch once per tile.

| Run | Observed result |
| --- | --- |
| [Full loopback](final.gz) | 34 scenarios passed. Both short faults failed at their respective widths before membership. The injected final-word fault failed the full comparison. The later bad pixel still failed during real work. |
| [Membership](members.gz) | 14 scenarios including both width failures passed in the CI target. |
| [Timeouts](timeouts.gz) | Late and unresponsive worker scenarios passed. |
| [Valid fleet](valid.gz) | Six distinct Linux boots. CPU and Vulkan results verified, 24 credited GPU dispatches and no retries. Supervisor elapsed time including cleanup was 1,314–1,356 ms on Arm and 41–48 ms on x86. |
| [Missing ICD](no-icd.gz) | Two missing Vulkan drivers, zero maps. |
| [Shader binding](shader.gz) | Four wrong shaders, two joined, zero maps. |
| [Worker loss](cut.gz) | One retry, 25 dispatches and 24 credits, both results verified. Reboot produced no new coordinator contact or record change. |
| [Host](host.gz) | Host tests and policy check passed. |

The fleet runs use three AArch64 TCG and three x86-64 KVM guests,
software Vulkan, authenticated workers and an etcd quorum. See the
[worker loss procedure](../cm5-fleet-cut/) for the alternate slot layout.
These tests cover hosted Linux workers. They establish no physical
VideoCore performance, DMA containment, seL4 isolation or VM migration
guarantee. Admission samples three lengths with trusted application
callbacks. Other lengths and inputs still require result checks.

## Reproduce

Use the [fleet prerequisites and environment](../cm5-fleet-vulkan/#run)
and SPIRV-Tools. Run from the repository root with fresh private labs.

```sh
set -eu
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for target in test-cm5-members qualification-cm5-network test-cm5-timeouts
do
    timeout -k 10 300 make GUEST_OS=none CM5_LAB="$(mktemp -d)" "$target"
done
for test in vulkan no-icd shader cut
do
    timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none \
        CM5_LAB="$(mktemp -d)" "qualification-cm5-fleet-$test"
done
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
```

To reproduce the old admission in a disposable checkout of this change,
restore only tools/cm5-pool/compute.c from the base in versions and run
test-cm5-members. The exact assertion text changed after the baseline.
Inspect bad-four-root.log for the join.

Each .rc holds the Make exit status and .gz holds the command output.
The earlier after and fleet runs preceded the CI and loop cleanup.
The logs and serial archives contain selected logs only. Keep private
keys, guest images and enrollment state in the private labs.

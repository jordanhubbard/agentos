# Arm child response ownership

[Issue 500](https://github.com/jordanhubbard/agentos/issues/500) ·
[Criteria](../../acceptance.md#child-response-ownership-500) ·
[Trust assumptions](../../../TCB.md#arm-child-spawn-test-response-boundary)

The old parent checked a volatile response while the writer still had
a writable mapping. A child could change fields between reads. The
[parent](../../../../tests/child-spawn/parent_pd.c) now checks the
notification badge, unmaps through the mapping cap, deletes child slot
11 and requires FailedLookup when copying from it. It then maps the
original frame and checks the response. The child has no other mapping
or VSpace cap. The protocol does not authenticate data, freeze it at
signal time or handle multiple writers.

## Reproduction and evidence

Use the [lab setup](../../runbook.md), release SDK 0.8.0, Arm virt
QEMU 10.2.1 TCG, one vCPU, no guest OS. Run in sequence. Each positive
test had a 540 s outer timeout and a 300 s launcher timeout.

```sh
export QEMU_TEST_TIMEOUT=300
taskset -c 24-27 make -j4 test-child-spawn
taskset -c 24-27 make -j4 test-child-late-write
taskset -c 24-27 make -j4 test-child-spawn
taskset -c 24-27 make -j4 test-trace-paired
cargo test --offline --locked -p xtask
timeout -k 30 3600 taskset -c 12-19 make gate QEMU_TEST_TIMEOUT=300
```

The ordinary image must fault on a withheld read. In mode 7 the last
[child](../../../../tests/child-spawn/child_pd.c) stores just beyond the
five reply words after signaling. Root must receive a kernel data write
fault for that exact address and badge. The first store may already fault.
No pre-withdrawal store count is assumed. Both images require 100 cycles
of reclamation, absent stale capabilities and clean pages, plus initial
endowment accounting and the failed spawn probe. A separate paired run
checks the pressure protocol. Success here makes no serial cost claim.

The first four boots are at directory top level with [source hashes](inputs).
The [second sequence](final/) includes strict duplicate and conflicting
fault rejection and explicit object dependencies on the configuration
stamp. The gate also runs the new test. [Source manifest](files.gz)
lists Git blob IDs and paths for 1,884 source and build inputs in
the gate checkout. The files with suffix rc record actual exits.

## Negative tests

* [Image reuse](reuse.log) rejected the addition of `--no-build` to the
  launcher printed in that log. [Batch selection](batch.log) rejected
  `make test-child-late-write AOS_TRACE_BATCH=2` before boot.
* In a disposable checkout apply each patch independently using
  `git apply` and run
  `taskset -c 20-23 make -j4 test-child-late-write QEMU_TEST_TIMEOUT=105`.
  [Skipping deletion](slot.patch) produced [unexpected capability](slot.log)
  before response validation.
* [Skipping unmap](mapping.patch) left the parent success line intact
  in the [live serial capture](mapping-live.log). The [launcher](mapping.log)
  correctly rejected the image after 105 seconds. The only missing
  evidence was the kernel write fault. The parent line alone cannot
  establish isolation.

Earlier failures remain for review. [First compile](first.log) had a
malformed Rust macro call. [Formatting](format.log) failed policy.
[Float replay](float.log) and [gate replay](gate-float.log) compared
reparsed fractional JSON values. The corrected reader compares canonical
serialized bytes. [First mapping injection](failed-injection.log) used
a constant self-comparison rejected by the compiler and gave no runtime
evidence.

## Results on December 24

Both four-boot sequences exited successfully. In each one the
ordinary and restored hashes matched and the late image differed.
The [final paired boot](final/paired.log) missed all three cost targets.
Direct median rate loss was 6.38% and p99 grew from 95,674 to
2,879,399 ticks. Batch and combined p99 each increased about 60%.
This single functional regression run cannot establish a rate across
boots. [Issue 492](https://github.com/jordanhubbard/agentos/issues/492)
remains separate. [Host tests](host.log) and [xtask tests](xtask.log)
exited zero. See individual test summaries for ignored cases.

[OS gate](gate.log.gz) exited zero with 46 board passes including both
fault modes and two-guest VNET reconciliation. The optional RemoteOS SDL
check skipped for lack of its binary. This run covers neither physical
hardware nor 24-hour endurance. Use `gzip -dc gate.log.gz` to inspect it.

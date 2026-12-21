# Direct retry trials, 21 December

[Acceptance](../../acceptance.md#direct-v7-retry-counts-by-refusal-reason)
and [commands](../../receiver.md#direct-clock-retries-by-refusal-reason).
Each attempt used two private Cortex-A57 QEMU virt-10.2 machines,
a 512 MiB Buildroot guest on seL4 and local quorum and storage services.
The two ordinary groups ran concurrently on four independent build trees,
two trials per tree. The three controlled releases used three other
trees concurrently. Trials overlapped with a separate soak and host
checks. No CPU placement, physical cluster or latency guarantee follows.

The first two lines of versions.txt identify the source parent and
private build base. current.sha256 gives the final host overlay. Earlier
runs use substitutions relative to that list. For base and split apply
inputs.sha256 and omit xtask/src/qualification/fp_cancel.rs. For the
permanent cancellation apply inputs.sha256 followed by checker.sha256,
also omitting that file. For release apply held.sha256. Final replay,
host checks and cancellation mutations used the current set.

The reduced result and event records preserve the timing and authority
inputs, with command lines, local paths and raw relay and receiver
captures omitted. timing.jsonl includes failures. The checks rely on
trusted local logs. Never treat them as independent attestation.

Replay the cancellation changes in private copies. Remove resume seven,
request 411 ms after the last refusal, change transaction eight to
SUCCESS, insert commit after release, delete transaction nine or change
the held-write PID. Each change must fail separately. Series controls
combine policies, add one ms to the first split trial's retry delays or
delete context_split from its receipt. See checks.txt. An invalid
combination of stream and stop-read also failed before voter launch.

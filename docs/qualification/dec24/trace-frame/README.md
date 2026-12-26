# Eight-word status requests on Arm (#492)

[Acceptance](../../acceptance.md#full-frame-arm-requester-492) ·
[Lab patch](frame.patch) · [Ordinary campaign replay](../trace-rerun/README.md#full-ordinary-series-replay)

The [thread measurements](../trace-preempt/README.md) found requester
replenishment in every long direct window. We tried reducing the
requester's work on each call. The lab client puts the first four
words directly into the syscall registers using seL4_CallWithMRs,
clears all four remaining IPC buffer words and checks the response
tag, cap fields and length. The request remains eight words on the
same badged endpoint. No server or scheduling changes. After sampling
the requester compared both an allowed and a denied reply with the
legacy client, including all 48 payload bytes.

All three boots on [one image](images) passed functional checks,
including 100 ordered generations, malformed requests, stall recovery,
loss and one-second deadlines. Values below are median rate loss
and p99 latency change in percent. Negative values indicate improvement.

|Boot|Direct|Batch|Combined|
|---|---:|---:|---:|
|[1](1.log)|2.89 / 5.85|1.00 / 38.62|0.97 / 38.56|
|[2](2.log)|5.55 / 16.34|3.21 / −15.94|3.68 / −15.89|
|[3](3.log)|6.76 / −94.22|0.49 / −18.02|0.21 / −0.69|

None met all thresholds. Keep the standard transport. The three
samples cannot establish a causal change in the scheduler. The
new replay checks the three guest series against their launcher
metrics and rejects the lab marker in ordinary qualification.

Use the [paired environment](../trace-paired/README.md#procedures)
in a disposable copy of 7140989945 with release SDK 0.8.0, Arm virt
TCG QEMU 10.2.1 and one vCPU. The baseline mixed soak was concurrent.

```sh
set -eu
unset AOS_TRACE_BATCH AOS_TRACE_PAIRED AOS_SCHED_PROBE AOS_SCHED_OUT
git apply "$PROOF/frame.patch"
sha256sum -c "$PROOF/inputs"
for i in 1 2 3
do
  rc=0
  timeout -k 15 420 taskset -c 20-23 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$i.log" 2>&1 || rc=$?
  echo "$rc" >"$i.rc"
  sha256sum _build/qemu_virt_aarch64/agentos.img
done
```

PROOF points to this directory. The inputs include the ignored local
Cargo.lock. Replay from an unpatched checkout containing these tests.

```sh
cargo test --offline --locked -p xtask full_frame_pilot_costs_match_serial_and_stay_out_of_gate
```

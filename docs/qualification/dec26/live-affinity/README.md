# Per-vCPU affinity during live handoff

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Acquisition versions](versions.txt) ·
[Host topology](topology.txt) · [Control](control/series.json) ·
[Candidate](candidate/series.json)

**Two of three pinned callbacks met the deadline. Keep placement
opt-in.** No control met the deadline. All six trials passed functional
replay, final stop and total transfer limits. Both campaigns returned
Make status 2 on the application deadline.

One shared i9-14900KF ran seven KVM management VMs and two AArch64
Cortex-A57 virt-10.2 boards under TCG. Each board had one vCPU and
2 GiB. The live 512 MiB Buildroot workload kept its pressure, held
journal write, TCP download, checksum and callback. The two campaigns
used the same live runner and management input hashes. The controls
ran first. Host regression used CPUs 16–23 during the first setup.

[Placement](../../../../xtask/src/qualification/handoff/checkpoint/scheduling.rs)
queries QMP after connecting, checks that the sole vCPU is a distinct
thread in the launched process and reads its Linux CPU list. The
control inherits 0–15. The candidate narrows only the source and
receiver vCPU masks to CPUs 8 and 10 respectively. These are different
physical cores on this host. Both modes recheck QMP identity and the
mask. They leave seL4 reservations, QEMU I/O threads and management
affinity unchanged. No core is reserved. The experiment assumes a
trusted host and QEMU with stable thread identities. The samples
cannot establish continuous affinity, exclusive access or performance
on physical boards. Without the new environment variable the launcher
skips placement and the reader still accepts old unmarked pairs.

## Measurements

Times in µs, except the final column in seconds. Application time
starts at cut-loop entry and includes the held write and retries.
Activation is inside cut to submit. Final stop is an upper bound
through dispatch. The [earlier budget breakdown](../live-budget/)
explains the separate application and stop clocks.

|Placement and first withdrawal|Cut to submit|Activation|Final stop|Application|Margin|Total s|
|---|---:|---:|---:|---:|---:|---:|
|Inherited storage 1|4141695|22300|2840603|5967673|−967673|28.264|
|Inherited network|4495622|32306|3220887|6025792|−1025792|29.036|
|Inherited storage 2|4288772|111805|2912542|6112745|−1112745|26.471|
|Pinned storage 1|3624632|31352|2545192|4968610|31390|23.051|
|Pinned network|4107872|511581|2948385|5243442|−243442|25.768|
|Pinned storage 2|3726268|19177|2310037|4987459|12541|26.000|

The pinned network trial spent 518119 µs from standby link to
dispatch, including 511581 µs from the controller's activation request
through the stopped running-state check. [Linux samples](activation.jsonl)
bracket that inner interval by 30 µs before and 2001 µs after.
The vCPU accumulated 6814533 ns of execution and 3729715 ns of
run-queue wait across 68 timeslices. To reconstruct each row, use
guest/result.json evidence.final_stop.activation_us and activated_us,
select the last receiver-cpu.json sample ending by the first timestamp
and the first starting at or after the second, then subtract counters
in array order. This includes QMP and scheduling delays. It does not
identify which service or timer held up activation. A trace of the
VMM's execute request, TCB resume and publication of IMPORT_RUNNING
would distinguish those waits. One network sample per mode and
uncontrolled background work preclude attributing the difference
to withdrawal order or pinning alone.

No finishing clock sample went backwards. The largest observed
disk gap was 6.269 s. Both orders checked revocation, duplicate
denial, disk integrity and TCP continuity. All twelve guest and
resource guardians recorded zero children remaining and removed
scratch. This is single-host qualification of host tooling. No
new OS gate, hardware test or physical isolation claim is included.

## Reproduce

Use the [lab prerequisites](../live-budget/#reproduce) on the stated
topology. Run each campaign separately in a disposable checkout.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_VCPU_PAIR=inherit timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_LIVE_VCPU_PAIR=8,10 timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Each archived series replayed byte for byte including the deadline
misses. Outer command events were omitted. To repeat from the root
run each mode with the expected nonzero status.

```sh
for mode in control candidate
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec26/live-affinity/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

[Control acquisition](control/acquired.log.gz) · [Control replay](control/offline.log.gz) ·
[Candidate acquisition](candidate/acquired.log.gz) · [Candidate replay](candidate/offline.log.gz).

The [replay test](test.log.gz) uses both archives and rejects mixed,
missing, duplicate or altered placement, including a conflicting
later CPU sample. It was added after acquisition. The
[full suite](all.log.gz) passed 631 with 33 ignored via
`cargo test --locked --offline -p xtask`. [Host tests](host.log.gz)
passed via `make test-host` with the [pinned SDL](../cm5-join/remoteos-sdl.digest).
Formatting and [policy](policy.log.gz) passed.

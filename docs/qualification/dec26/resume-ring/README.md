# Resume telemetry and the live deadline

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Acquisition versions](versions.txt) ·
[Serial](control/series.json) · [Private ring](candidate/series.json)

**Retain the default serial path.** Both modes passed functional
replay. Neither met the five-second application limit in any of these
six transfers. The earlier long wait did not recur in either mode.

## What the clocks show

The network-first [affinity trial](../live-affinity/candidate/receipts.tar.gz)
recorded 511581 µs from the controller's activation request through
the stopped running-state check. In proof/t2/guest/target.serial the
resuming lifecycle snapshot read CNTPCT_EL0 at 0x202dbf88. The first
receiver network state sample in guest/result.json recorded 570562752
ticks. At 62500000 Hz that spans 491099 µs of board time. The
[snapshot](../../../../platform/guest-vmm/guest_vmm.c) precedes
printf, SC binding, device service and TCB resume. The network state
sample follows them. Neither clock isolates serial IPC cost. Board
and host intervals have different endpoints and clock domains.

The optional guest36 receiver switches VMM printf to its existing
private ring after observing IMPORT_EXECUTE and before rebinding the
guest SC. The synchronous control switches after the first network
state sample. Both preserve the timer and interrupt snapshot. No new
shared frame or capability is needed. The ring can lose messages.
The [reader](../../../../xtask/src/qualification/receiver_series.rs)
checks delivery mode against the build event, requires one complete
lifecycle line before the attributed dispatch line, reconstructs
the board interval and compares the parsed fields with the guest
receipt. Existing loss checks still apply. Trusted images, logs and
collector are assumed. The log is diagnostic evidence only.

## One shared host

Seven Linux management VMs under KVM coordinated two AArch64
Cortex-A57 virt-10.2 boards under TCG. Each had a single vCPU and
2 GiB. The 512 MiB Buildroot workload retained page pressure, the
held journal write, long TCP download, checksum and callback.
The two vCPU threads used CPUs 8 and 10 on the
[previous topology](../live-affinity/topology.txt). Other threads
inherited 0–15. No CPU was reserved. The ring campaign ran first,
with host regression on CPUs 16–23 during the first setup. Each
campaign used a single receiver image. All trials shared the same
management input manifest and controller digest.

Times in µs. Board spans the two counter readings above. Activation
uses the controller clock. The last two columns measure cut-loop
entry to submission and to application receipt respectively.

|Mode and first withdrawal|Board|Activation|Submission|Application|
|---|---:|---:|---:|---:|
|Ring storage 1|9978|30458|4059003|5925139|
|Ring network|10068|21022|3629288|5250790|
|Ring storage 2|13553|32521|3868596|5425198|
|Serial storage 1|10008|24575|3848975|5724218|
|Serial network|9794|32190|3757391|5183250|
|Serial storage 2|3029|20367|3656171|5204098|

The smallest miss was 183250 µs. Even the largest entire activation
interval was only 32521 µs. FIN to callback SYN alone ranged from
679451 to 1229559 µs, including checksum work and scheduling.
The maximum upper bound on final stop through dispatch was
2682650 µs. Live transfers took 25.968–27.678 s excluding setup.
All six passed ownership, revocation, duplicate denial, disk, clock,
TCP and retry checks. The largest disk gap was 5.894 s and no
finishing clock sample went backwards. All twelve resource and guest
guardians reported scratch removed and zero children remaining.
These observations provide no physical performance guarantee.

## Repeat

Use the [lab prerequisites](../live-budget/#reproduce) and the same
CPU topology. In a disposable checkout run each campaign separately.
Both Make invocations exited 2 on the deadline.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10
cargo xtask fetch-guest --profile buildroot.toml
AOS_LIVE_RESUME_LOG=ring timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
AOS_LIVE_RESUME_LOG=serial timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series BUILD_TMP_DIR="$(mktemp -d)"
```

Each offline report matched acquisition byte for byte, including the
deadline misses. Outer command events were omitted. Each guest directory
includes the root and VMM compiler lines and raw serial evidence.

```sh
for mode in candidate control
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec26/resume-ring/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

[Ring acquisition](candidate/acquired.log.gz) · [Ring replay](candidate/offline.log.gz) ·
[Serial acquisition](control/acquired.log.gz) · [Serial replay](control/offline.log.gz).

[Replay regression](test.log.gz) was added after acquisition. It
checks both archived series and rejects mixed modes, lost attribution,
missing, duplicate, late or changed snapshots, reported ring loss
and a conflicting build event. [Full Rust tests](all.log.gz) passed
632 with 33 ignored via `cargo test --locked --offline -p xtask`.
[Host tests](host.log.gz) passed via `make test-host` with the
[pinned SDL](../cm5-join/remoteos-sdl.digest). Formatting and
[policy](policy.log.gz) passed.

The [default OS gate](gate.log.gz) exited zero with 27 AArch64,
10 x86-64 and 10 RISC-V board pass markers, including two-guest
VNET routing and durable reconciliation. Run it without the live
experiment variables using the SDK above and pinned SDL client.

```sh
timeout -k 30 2000 taskset -c 16-27 make gate
```

The six live runs exercised the resume modes separately from that gate.

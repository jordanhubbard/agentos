# Primary NBD service failure during a v7 handoff

[Criteria](../../acceptance.md#storage-service-death-before-receiver-retirement) ·
[Launch and replay](../../receiver.md#storage-service-loss) ·
[Trust model](../../../TCB.md)

## Scope and build

One Linux host ran the source, imported primary and reserved spare as
separate AArch64 virt-10.2 Cortex-A57 QEMU processes with 2 GiB per
board. The 512 MiB Buildroot diagnostic guest used the existing v7 EL0
workload. Each destination had a private switch endpoint, memory file
and disk behind its own nbdkit process. The controller, local etcd,
shared host and private volume storage are trusted. The original TCP
peer survives. This test injects death before commitment. It cannot
recover a committed writer or survive physical loss of the host.

The last two lines in versions.txt are the parent checkout and NVMe
scratch base. The final overlay net.sha256 and the existing
[fixtures](../drain-clock/fixtures.sha256) describe the normal runs,
host checks and replay. Each delta gives the substitutions for an
earlier overlay, which also omitted receiver_series/loss.rs. The
storage-first transfer code was fixed across the two serial builds.
The rescue copy code was fixed across the two overlap builds.

* run covers OfvFwC and fPOvsS. tested covers the other serial
  transfers and the broad gate. The first concurrent build failed
  Rust borrow checking (E0596). Declaring the closure mutable allowed
  it to borrow the receiver for the foreground sweep.
* overlap covers the WeW1fi and the corrupt control sbjUTK.
  final covers the two other concurrent recoveries. The checker
  gained explicit negative replay and timing validation afterward.
* The normal control uses the final source and one destination,
  without a spare or injected failure. All profiles use the same
  background FP workload, disk transfer and callback limit.

## Recovery receipts

|Instance|Copy|Overlap lower bound ms|Dispatch ms|Callback ms|Download FIN to callback SYN ms|
|---|---|---:|---:|---:|---:|
|18f35bfc496d5e5f|Serial|—|6054|7682.992|993.068|
|18f35bdf540cbfe6|Serial|—|5237|6529.809|743.225|
|18f35bfc172aa5a9|Serial|—|7048|8546.036|825.136|
|18f35c0e60a5c01c|Concurrent|358.283|5467|6600.127|729.500|
|18f35c09311270df|Concurrent|403.361|5375|6875.643|550.828|
|18f35c0ea03d3d1c|Concurrent|355.907|6775|8460.944|625.088|

The six runs verified all 16 transactions in the interruption window,
replayed ownership, preserved the application exchange and reported
zero backward guest clock samples. None met the strictly less than
5,000,000 us callback requirement. Median dispatch marker to receipt
marker was 1,499.085 ms. The timing report starts at storage revocation,
later than the application timer. It measures adjacent host observations
and includes controller scheduling. Relay times come from host reads.
The live relay checks the download sequence and ACK coverage. Replay
checks aggregate relationships including receipt between request and
reply. It does not recover individual packets from these aggregates.
Guest clock samples, disk journal visibility gaps and host timestamps
measure different quantities. No reduction in application downtime can
be inferred from overlap alone. Concurrent trials, the gate and a soak
shared host resources.

## Negative evidence

The lost run killed the first provider and witnessed EIO while the
imported board remained paused. After primary retirement the spare
also died. The controller verified the owner was still staged and the
guardian reported no remaining children. The loss checker requires
the matching primary QEMU log and verifies both rejected rollbacks.
The damage run flipped the final rescue byte during copy. Independent
reread detected the mismatch. Its run stopped after the frozen RAM pass,
before the source retirement and grant markers. No general controller
restart behavior follows from this rejection.

The two series results retain the deadline failure. Their sorted trial
rows from full private runs and minimized public excerpts compared
identically. A duplicate relay event introduced while preparing the
excerpts was rejected. The final excerpts were regenerated from the
original logs. They omit private launch arguments, CPU bank dumps,
packet samples and raw serial. checks.txt records the host tests and
rejections from altered copies, including missing evidence, wrong
actors, invalid times, inconsistent relay intervals, early dispatch
and a mixed series.

## No-fault controls

|Instance|Dispatch ms|Callback ms|Longest disk visibility gap ms|
|---|---:|---:|---:|
|18f35c6de307be9b|3858|5267.048|5517.304|
|18f35c6e6402a6eb|3630|4876.297|5464.065|
|18f35c6e11abd600|3337|4476.289|5212.768|

The three ordinary compare transfers completed. Both readbacks and
ownership replay passed. Two of three application callbacks met the
limit. The series command therefore returned failure for this group
too. No backward clock sample was reported. A dispatch measurement
alone would have passed all three and missed the slow callback.

## Local checks

```sh
proof=docs/qualification/dec21/provider-loss
sha256sum --strict -c "$proof/net.sha256"
sha256sum --strict -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 250 make test-host policy-check
make qualification-desktop-write
```

The overlays identify build inputs in the tested trees. Fixture checks
require the prepared build environment. The linked launch instructions
include the commands to replay retained evidence without booting QEMU.

The full make gate on the tested overlay passed with 45 board markers
including guest removal, reattachment and spoof rejection. It predates
the concurrent source copy and final replay changes. Those have their
own host, QEMU and replay checks above. The full gate does not enforce
the application callback deadline. Private logs are retained under
_build/evidence/provider-loss-OfvFwC outside Git.

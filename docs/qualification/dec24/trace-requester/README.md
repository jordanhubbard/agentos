# Shorter requester scheduling period

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](../../acceptance.md#requester-scheduling-window-492) ·
[Paired protocol](../trace-paired/README.md#interpreting-the-measurements)

The [requester patch](requester.patch) halves child_spawn_parent's
reservation to 1 ms every 25 ms. Its nominal share stays at 4%.
Serial and collector keep 2 ms every 50 ms. The [root compile](flags.txt)
selects the paired path. All three boots used the same image, passed
ordered decision, loss and one-second checks and reported progress
during the collector stall followed by recovery. The direct costs
passed on each boot. Batch and combined latency exceeded the 10%
limit twice. Retain the default reservations. These three pilots
do not qualify for the 30-boot cost claim.

|Serial|Guest ticks and digests|Direct rate loss|Direct p99 change|Batch p99 change|Combined p99 change|
|---|---|---:|---:|---:|---:|
|[1](1.txt)|[1](1.json)|4.28%|0.43%|−18.83%|−18.84%|
|[2](2.txt)|[2](2.json)|1.82%|−4.92%|19.88%|19.88%|
|[3](3.txt)|[3](3.json)|4.51%|2.67%|45.19%|45.14%|

Follow the [collector experiment](../trace-drain/README.md) in
a fresh checkout at f3a5a5e35e54bd670a9e57ee74b8375d3bb61b82 with
PROOF pointing to this directory, variant=requester and cpus=24-27.
Unset AOS_TRACE_PAIRED and AOS_TRACE_BATCH in the calling shell.
The gate and soak shared this host. The pilots cannot attribute
the observed variability to the requester alone.

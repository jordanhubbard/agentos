# Linux compute readiness after signed policy validation

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base revision](versions.txt) ·
[Protocol](../../../../tools/cm5-pool/network.c) ·
[Live assertions](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Boundary

The [v3 fleet](../cm5-fleet-scope/) previously initialized a local
compute worker before authenticating the live coordinator. In the bound
Linux build, startup still reads the local shader to bind its digest
to the job and epoch. The local readiness probe now runs once inside
the first policy exchange, after the TLS welcome, scope match and
signed revocation checks. The worker rechecks its session and deadline
before acknowledging. The coordinator requires all six acknowledgements.
Replace both Linux executables and refresh per-architecture pins.
No wire or persistent format changes. Spend a fresh start on each retry.

A trusted launcher must still restrict credentials, driver access and
direct process execution. The Linux compute helper can be invoked
outside this protocol. Probe markers are diagnostic output from a
trusted worker. They cannot attest a physical GPU or constrain a
compromised guest. These runs use one Linux host, three etcd voters,
three AArch64 virt TCG and three x86-64 q35 KVM guests, four vCPUs and
1 GiB per guest. Vulkan uses Mesa software rendering. Physical VideoCore,
device isolation, six physical hosts and native admission remain open.

## Reproduction

Follow the [mixed architecture environment setup](../cm5-fleet-vulkan/#run).
Use private labs, no shared credentials, and serialize fixed job IDs.
From the repository root with the documented cross compiler, kernel,
voter tools, SDK and Mesa dependencies available, run the following.

```sh
set -eu
umask 077
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for test in fleet-no-icd fleet-stale fleet-scope fleet-binding worker-fleet fleet-shader fleet-vulkan fleet-cut fleet-cpu-cut
do
    timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none "qualification-cm5-$test" CM5_LAB="$(mktemp -d)"
done
for test in qualification-cm5-fleet-replay qualification-cm5-fleet-cut-replay test-cm5-revoke
do
    timeout -k 10 350 taskset -c 28-31 make GUEST_OS=none "$test" CM5_LAB="$(mktemp -d)"
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
```

## Results

The [first missing-driver run](first-fleet-no-icd.gz) failed the
45-second guest shutdown check. The [consoles](first-fleet-no-icd.tar.gz)
show slot 2 failing instance creation and the coordinator abandoning
map 1. Other workers were still waiting for a request because the
relay could keep TCP open after coordinator exit. The coordinator
now sends one nonblocking TLS close notification to each remaining
peer on an acknowledgement failure. It skips the failed connection.
This is best effort. Workers keep their own receive deadlines. The
first shader and Vulkan runs were development checks. Use the run-
prefixed files for the final series.

Each scenario has a compressed Make log, return code, executable
digests and a tar archive of the coordinator and guest consoles.
Timings below are elapsed Rust integration test times including VM and
quorum setup and shutdown. They are separate from the guest deadline.

|Case|Observed outcome|
|---|---|
|[Missing driver](run-fleet-no-icd.tar.gz)|Six joins and six spent starts. Arm slot 2 failed vkCreateInstance. No map, 14.81 s.|
|[Signed rollback](run-fleet-stale.tar.gz)|Arm slot 2 restored local 17 and received 18. It refused policy 17 before a probe. Five peers could probe. No map, 16.49 s.|
|[Job or epoch mismatch](run-fleet-scope.tar.gz)|Two wrong epochs, two foreign jobs and two valid joins. No probes or maps.|
|[Coordinator binding](run-fleet-binding.tar.gz)|Two TLS denials and two grant denials, four starts spent. No probes or maps.|
|[CPU](run-worker-fleet.tar.gz)|All six workers contributed in each of six verified 24-tile maps without retries.|
|[Wrong shader](run-fleet-shader.tar.gz)|Four profile denials and two valid joins. No probes or maps.|
|[Software Vulkan](run-fleet-vulkan.tar.gz)|CPU then compute, all six contributing to both. 24 shader dispatches matched 24 credits.|
|[Lost compute worker](run-fleet-cut.tar.gz)|Slot 2 lost after 16,404 partial bytes. 25 dispatches, 24 credited, one retry and zero reference errors across 196,608 pixels.|
|[Lost CPU worker](run-fleet-cpu-cut.tar.gz)|Discarded 2,752 bytes, one retry, verified step five, refused step six without slot 2. Reboot denied both in a minority and after quorum restoration.|

The [host suite](host.gz) passed including 693 xtask tests with 91
ignored by default. The live scenarios above invoke selected ignored
tests explicitly. [Revocation checks](check-revoke.gz) passed 89 cases.
The [ordinary](check-fleet-replay.gz) and [interrupted](check-fleet-cut-replay.gz)
dispatch replays passed against historical captures. The host checks
and these QEMU Linux workers do not qualify a seL4 image. No general
OS gate ran for this host-tool change.

After tightening the healthy-peer assertions, the [missing driver](final-fleet-no-icd.tar.gz)
and [stale policy](final-fleet-stale.tar.gz) cases passed again in
17.13 and 16.16 seconds respectively. Every healthy worker logged
exactly one policy acknowledgement and lost its request stream
before processing a map. The earlier times in the table refer to
the first successful runs after the shutdown fix.

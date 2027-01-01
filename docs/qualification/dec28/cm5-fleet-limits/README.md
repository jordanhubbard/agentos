# Finite workload authority for Linux fleet workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions and base revision](versions.txt) ·
[Worker and coordinator](../../../../tools/cm5-pool/network.c) ·
[Live test](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## What a start permits

After [scope and readiness checks](../cm5-fleet-ready/), generic limits
previously permitted a coordinator to keep advancing the policy number
and issuing additional maps. The [application contract](../../../../tools/cm5-pool/pool.h)
now defines the following bounds for the CM5_FLEET_SCOPE build.

|Linked application|Allowed map|Stage|Words per map|Input|
|---|---|---|---:|---|
|[Stencil](../../../../tools/cm5-pool/stencil.c)|1 through 6|CPU|32,771|Three packed bytes per word, top byte zero|
|[Mandelbrot](../../../../tools/cm5-pool/mandelbrot.c)|1|CPU|196,608|None|
|Mandelbrot|2|CPU then compute|196,608|All words equal to one|

The coordinator checks the complete map before distributing policy.
Workers reject out-of-range policy numbers before acknowledgement.
Each worker independently applies [partition](../../../../tools/cm5-pool/queue.h)
to its compiled count, checking the exact offset and length before
reading any payload. It checks the input format before starting a tile.
Strictly increasing policy numbers, matching request numbers, at most
24 disjoint tiles per map and a retry limit still apply. A new worker
can skip restored maps. A single worker cannot repeat a tile in a map.

A malicious coordinator can still assign a permitted tile on multiple
workers or send plausible but incorrect stencil inputs. Local limits
do not establish cluster-wide exactly-once execution, correct scheduling,
a wall-time budget or authenticity of the original data. The local
launcher, provisioned application, shader and credential store are trusted.
Fence old workers and refresh the executable pins on both architectures.
No wire or checkpoint layout changes were made.

## Fault injection

A separate test coordinator consumes a real one-use grant, joins all
six workers over mutual TLS and distributes signed revision 17. It
uses policy 1 for stencil and policies 1 then 2 for Mandelbrot. It
issues no valid work, simulating a skipped first map in the latter
case. Each worker receives one malformed request. The coordinator
requires the connection to close without a reply within its deadline.
The harness also requires the corresponding denial on each guest,
exit 2, exact policy acknowledgements and no Vulkan dispatch.

|Slot|Fault|Expected refusal|
|---:|---|---|
|0|Policy 7 for stencil or 3 for Mandelbrot|Outside the workload|
|1|First tile shifted one word|Range|
|2|First tile shortened by one word on retry|Range|
|3|Required input omitted|Profile|
|4|Wrong compute stage|Profile|
|5|High byte set or offload flag zero in the last word|Input|

Both [CPU](first-fleet-cpu-limits.tar.gz) and
[Vulkan](first-fleet-vulkan-limits.tar.gz) runs rejected all six
requests. The .tar.gz files contain coordinator and guest logs, the
other .gz files contain Make output and the .rc files hold return
codes. Test credentials and guest images stay outside version control.

Hashes for each worker and guest init matched the ordinary run for
its workload on both architectures. Compare the [CPU fault](first-fleet-cpu-limits.sha256)
and [CPU control](run-worker-fleet.sha256), and the
[Vulkan fault](first-fleet-vulkan-limits.sha256) and
[Vulkan control](run-fleet-vulkan.sha256). Only the test build adds
the separate limit-coordinator executable.

## Reproduction

Follow the [mixed fleet setup](../cm5-fleet-vulkan/#run). One host
runs the coordinator, three etcd voters and six Linux guests, each
with four vCPUs and 1 GiB. Three guests use Arm virt TCG and three
use x86 q35 KVM. The two-kernel worker race is a separate x86 test.
Mesa software Vulkan exercises the compute path. This does not
qualify physical CM5s, VideoCore, seL4 device authority or DMA isolation.

```sh
set -eu
umask 077
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for test in fleet-cpu-limits fleet-vulkan-limits worker-fleet fleet-vulkan fleet-cut fleet-cpu-cut fleet-stale worker-race
do
    timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none "qualification-cm5-$test" CM5_LAB="$(mktemp -d)"
done
timeout -k 10 350 taskset -c 28-31 make GUEST_OS=none test-cm5-requests CM5_LAB="$(mktemp -d)"
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-27 cargo test --locked --offline -p xtask
```

## Regressions

The [CPU run](run-worker-fleet.tar.gz) verified six 24-tile maps,
including the uneven partition. The [mixed run](run-fleet-vulkan.tar.gz)
verified the CPU and compute maps with no retries.
The [compute loss test](run-fleet-cut.tar.gz) recovered a partial
tile on another architecture and checked the final pixels.
[Ordinary request checks](check-requests.gz) passed both cases.
[Host checks](host.gz) passed including 693 xtask tests with 93 ignored
in the default run. The Make scenarios select the integration tests
explicitly. No general OS gate was run for this Linux tool change.

The [CPU interruption](run-fleet-cpu-cut.tar.gz) verified step five
after one retry. Step six stopped at the missing worker. The
[stale policy](run-fleet-stale.tar.gz) test again refused revision 17
on a worker holding revision 18 before probing. The older
[two-kernel race](run-worker-race.tar.gz) admitted one guest for the
single start. The other guest never contacted the coordinator.

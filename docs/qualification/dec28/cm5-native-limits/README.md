# Native gateway workload limits

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Workload checks](../../../../tools/cm5-pool/network.c) ·
[Live quorum test](../../../../xtask/src/qualification/quorum/cm5.rs) ·
[Signed capture checks](../../../../tools/cm5-pool/test_native_pool.c)

## Enforcement boundary

The v3 Linux gateway now uses the [compiled workload contract](../cm5-fleet-limits/)
before submitting a tile to the board. A signed policy for a seventh
map is refused before acknowledgement. The worker independently
partitions the 2,303-point stencil into 23 tiles of 96 and one of 95.
It checks CPU stage, required input and exact offset and length before
reading data. The high byte of every packed word must be zero.
The worker checks that condition before sending a board request.
The same finite application profile limits the ordinary coordinator.

These are checks in a trusted host program. A party controlling the
gateway, signing keys or local board sockets could bypass it. The
seL4 receiver retains its existing general range, sequence, overlap
and input checks. Valid-looking but incorrect values and assignments
duplicated across boards remain possible with a compromised coordinator.
No new proof, device grant or board ABI change follows. This campaign
uses a single host running three etcd voters, six TLS gateways and six
single-vCPU QEMU Arm virt boards with the child-spawn test 14 image.
Physical CM5s, DMA containment and VideoCore are outside this result.

## Test design

Only the test coordinator is compiled with CM5_TEST_FLEET_LIMITS.
The launcher pins the ordinary gateway digest for each slot. Each
gateway spends a one-use worker grant, verifies the coordinator,
checks the launch scope and exchanges signed readiness challenges with
its own board before acknowledging the first policy. The test requires
all six starts and the coordinator start, no saved tiles, no result
bytes on the TLS connections and an exact denial for each slot.

|Slot|Invalid request|Expected refusal|
|---:|---|---|
|0|Policy 7|Outside the workload|
|1|First tile shifted by one point|Range|
|2|Short first tile on retry|Range|
|3|Missing packed input|Profile|
|4|Compute stage on CPU workload|Profile|
|5|High byte set in final word|Input|

The replay checks the signed challenges and requires end of capture
immediately after the last readiness refusal. It verifies ordinary
work separately and tests mutations of the launch epoch, policy
slot, denial reason and trailing data. The log checks assume trusted
collection. Offline replay cannot reproduce the online voter transactions.

## Reproduction

Follow the [native lab setup](../cm5-native-bind/). Use fresh private
directories with anonymous temporary file support. Keep voter data,
boot credentials and job directories private. Run fixed job IDs
serially. Adapt affinity to the available host CPUs.

```sh
set -eu
umask 077
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
lab=$(mktemp -d)
for t in native-limits native-quorum native-restart native-auth
do
    timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
        "qualification-cm5-$t" CM5_LAB="$lab/$t"
done
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
    test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_QUORUM=limits \
    CM5_NATIVE_BOARD="$lab/native-quorum/native-auth/image" \
    CM5_LAB="$lab/limits-same-image"
make GUEST_OS=none qualification-cm5-native-limits-replay
make GUEST_OS=none qualification-cm5-native-bind-replay
make GUEST_OS=none test-cm5-link-ranges BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-27 cargo test --locked --offline -p xtask
```

For the Linux regressions use the [mixed fleet environment](../cm5-fleet-limits/#reproduction)
and run the two Make targets qualification-cm5-fleet-cpu-limits and
qualification-cm5-fleet-vulkan-limits with separate private CM5_LAB paths.

## Results and limitations

The [first denial test](first-limits.tar.gz) used a separately built
[image](first-images.sha256). The gateway and loader matched the
[ordinary quorum run](quorum-images.sha256) but the board image hashes
differed. These runs alone do not establish a same-image comparison.

The [quorum control](quorum.tar.gz) completed all 144 tiles and 36 policy
acknowledgements. An initial archive omitted the first signed requests
and failed offline verification. The archive here includes the original
six first-request files and passed from a fresh extraction.
[Restart](run-native-restart.gz) rejected the premature restart and
reaped both gateways and boards before replacement. One tile was saved
in map 1 (mask x000010). The [resumed run](resume.tar.gz) completed
143 fresh native executions. The offline target checks the resumed
wire trace with that mask. It does not replay the coordinator crash.

[Host checks](host.gz) passed, including 693 xtask tests with 94 ignored
by default. The live Make scenarios select their ignored tests explicitly.
[Regression checks](regress.gz) include 216,528 interval cases and
4,560 dirty padding cases. No general OS gate ran for the host-side
gateway and harness changes.

[Standalone diagnostics](run-native-auth.gz) passed ordinary execution,
board loss, gateway loss after execution, malformed headers and
padding. Gateway loss produced 145 native executions for 144 tiles
after a single retry. The system cannot guarantee exactly-once
execution. [CPU](run-fleet-cpu-limits.gz) and [Vulkan](run-fleet-vulkan-limits.gz)
Linux regression runs each denied all six invalid requests.

The [final run](final-native-limits.gz) used the ordinary control's
loader and board image directly. The [final hashes](final-images.sha256)
match the control for both files and the gateway. Only the test
launcher and fault coordinator are specific to the denial scenario.
All six workers refused their requests and the [signed captures](limits.tar.gz)
contained no work transactions. [Replay](final-replay.gz) verified the
ordinary control, resumed workload and refusal captures, rejected all
four mutations and passed again after restoration.

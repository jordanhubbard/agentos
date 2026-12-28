# Exact stencil inputs at the worker boundary

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Contract](../../../../tools/cm5-pool/pool.h) ·
[Implementation](../../../../tools/cm5-pool/stencil.c)

A valid coordinator credential and three packed bytes previously sufficed
to submit unrelated samples. The ordinary Linux fleet supervisor and
native Linux gateway now derive each input from the authorized step,
absolute index and periodic initial values. For step m, the verifier
reconstructs m neighbors on either side and evaluates m−1 updates in
a 140-byte window. It compares the full word before dispatch. Restore
and retry do not depend on another worker's memory. The coordinator
checks its full input separately. The Vulkan profile accepts only unit
words on the second map within its declared extent.

This changes the C callback and binary pins. Rebuild both ends, fence
previous sessions and refresh pins together. The network and seL4 board
ABIs are unchanged. An untrusted gateway can bypass its own checks.
Assignments can still be duplicated across workers. No physical DMA,
VideoCore, speedup, attestation or new kernel assurance follows.

## Reproduction

Use the [fleet prerequisites](../cm5-fleet-limits/#reproduction) and
[native prerequisites](../cm5-native-limits/#reproduction) with their
Arm sysroot, guest kernels, etcd, software Vulkan and Microkit SDK.
Run in separate private labs on one Linux host. Each mixed fleet uses
three x86-64 and three Arm Linux VMs. Native runs use six QEMU Arm virt
boards and a Linux gateway per board. The three etcd voters share the host.

```sh
set -eu
umask 077
lab=$(mktemp -d)
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
make GUEST_OS=none qualification-cm5-exact-replay qualification-cm5-native-limits-replay CM5_LAB="$lab/unit"
for t in fleet-cpu-limits worker-fleet fleet-vulkan-limits fleet-vulkan fleet-cpu-cut native-quorum native-restart native-limits
do
    timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
        "qualification-cm5-$t" CM5_LAB="$lab/$t"
done
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
    test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_QUORUM=limits \
    CM5_NATIVE_BOARD="$lab/native-quorum/native-auth/image" \
    CM5_LAB="$lab/same"
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
```

## Evidence

The [host oracle](unit.log) compared the two full-map implementations
for six steps. It flipped one bit in each of four bytes separately at
each of 210,444 positions across steps and profiles. It also exercised
bad lengths, map replay, wrong offsets and a 129-word tail.
[Host regression](host.gz) passed with 694 xtask tests and 94 ignored.

Both original fleet limits runs returned 2 from Make. All six denials
appeared, but the strict harness expected only denial lines. It now also
requires the exact mutation line before all six denials. Keep the
run-prefixed logs for the initial failure and final-prefixed logs for
the reruns. Each rc file holds the Make exit status. The separate
fixture coordinator validates the complete first tile before changing
one bit of the final word. The ordinary worker receives the altered tile.

The [CPU run](run-worker-fleet.tar.gz) completed six steps. The
[software Vulkan run](run-fleet-vulkan.tar.gz) completed both maps.
The [worker cut](run-fleet-cpu-cut.tar.gz) discarded 2,752 partial
bytes on map five, retried once and verified the map before denying
map six with slot two absent.

The [sanitized test](sanitize.log) also passed. Repeat with
`make GUEST_OS=none test-cm5-stencil-input CC='cc -fsanitize=address,undefined -fno-sanitize-recover=all'`.
The [quorum winner](quorum.tar.gz) completed all 144 tiles with
36 policy acknowledgements. Observer, spent grants and minority
were denied. The [coordinator cut](cut.tar.gz) left one tile saved.
The [restart](resume.tar.gz) rejected premature and reused grants
and executed the remaining 143 tiles under fresh keys. This exercise
uses the restart fixture binary and its own image, not live VM migration.

The [initial limits run](initial-limits.tar.gz) denied six requests
before native execution. Its [board digest](limits-images.sha256)
differed from the [control](quorum-images.sha256), even though the
gateway and loader matched. The [initial replay](initial-replay.log)
passed with those captures. The legacy [high-byte test](legacy.log)
keeps a separate replay mode.

Both corrected [CPU](final-fleet-cpu-limits.tar.gz) and
[Vulkan](final-fleet-vulkan-limits.tar.gz) runs passed with identical
binary manifests to their respective first attempts. The native
[repeat](limits.tar.gz) used the [same gateway, loader and board
image](same-images.sha256) as the successful control. The fixture
flipped bit 16 of word 95. All six invalid requests were denied
with zero native work executions. [Replay](replay.log) verified
the positive control, restart and denials and rejected altered epoch,
policy, reason, packet length and mutation records. The coordinator
log records the injected sample locally. The board never sees a
rejected tile and cannot attest to its contents.

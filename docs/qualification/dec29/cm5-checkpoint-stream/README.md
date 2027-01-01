# Offline transfer of a mixed Linux compute checkpoint

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#move-a-stopped-v3-quorum-job) ·
[Trust assumptions](../../../TCB.md)

## Run

Use the [mixed Vulkan setup](../../dec28/cm5-fleet-vulkan/#run)
and [restart prerequisites](../cm5-fleet-restart/). Require a private
Linux lab on a different filesystem from writable /dev/shm.
Run sequentially because the fixture uses a fixed job ID.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp
make GUEST_OS=none build-cm5-checkpoint
cargo test --locked --offline -p xtask --bin agentos-checkpoint
for test in transfer vulkan damage cpu; do
  timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-fleet-restart-$test" CM5_LAB="$(mktemp -d)"
done
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask --lib
cargo fmt -p xtask -- --check
```

## Evidence

Each compressed command log has a matching exit status. The initial
transfer passed before explicit staging mode and a payload mutation
challenge were added. The final [transfer log](restart-transfer-final.gz)
covers a SIGKILL after saving tile 12 of map 2 before credit. The lab
reaped all six Linux guests (three Arm virt TCG and three x86 q35 KVM),
checked spent grants and exported 1,181,104 bytes on device 66307.
The importer rejected half a stream and a one-byte mutation before
publication. An intact copy reached tmpfs device 26. A second import
at that name failed. The supervisor compared the restored directory
against the [initial hashes](transfer/initial/checkpoint.json) before
reissuing grants through three local etcd voters.

Six new boots consumed only the 12 outstanding software Vulkan tiles
with counts 1, 3, 1, 3, 1, 3. Both 196,608-pixel results verified with
zero errors and no retries. See [coordinator](transfer/resume/coordinator.txt)
and [final hashes](transfer/resume/checkpoint.json). The source stayed
unchanged. One observed interval from crash detection to replacement
coordinator exit was 8,198 ms, including restart and remaining computation.
The archive test checks dispatch and credit consistency offline.

## Format and limits

[agentos-checkpoint](../../../../xtask/src/bin/agentos-checkpoint.rs)
uses eight ASCII bytes CM5Q3V01, a little-endian 64-bit presence mask
with high 16 bits clear, the 288-byte members.quorum.v3 file and one
32,800-byte file per set bit in ascending order. Bit i selects map
1 + floor(i/24) and offset (i modulo 24) × 8192. Maximum size is
1,574,704 bytes. No paths are decoded from the stream. Files and
staging directory are synced before Linux no-replace rename. Parent
sync follows publication. A power loss and durable remote storage
remain untested.

Both CLI processes ran on one host using pipes and a trusted lab
supervisor that computed the pin. No remote authentication, WAN,
physical GPU, seL4 isolation, VM migration or host-loss claim follows.
The test deliberately retains policy, identity and quorum state.
The tmpfs destination is volatile. Credentials, images and job streams
are excluded from this archive.

## Full stream and command resolution

The [full-size CLI check](full.txt) used the completed local Vulkan
restart directory. The first two imports failed with `invalid header`.
The host resolved timeout to a personal wrapper. Passing redirected
input through that wrapper gave wc zero bytes. Direct import succeeded.
With /usr/bin/timeout the same byte count check gave 1,574,704.
The documented commands now specify that binary for stream operations.
A second export compared identical with cmp. Import under umask 022
created a 0700 directory and 0600 roster. Recursive diff against the
original 49 files passed. The streams remained in private lab storage.

All four final Make scenarios passed. Local CPU and Vulkan recovery
completed both maps. The damaged checkpoint provoked exit 2 and zero
GPU dispatches as expected. Host tests and both CLI tests passed.
The library suite passed 653 with 120 ignored, including the updated
archive verifier among the passes. The live cases run separately.

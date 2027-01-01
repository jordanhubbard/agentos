# Signed CPU work admission on the seL4 board

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Link contract](../../../../kernel/agentos-root-task/include/contracts/compute_link.h) ·
[Parent](../../../../tests/child-spawn/tile_link.h) ·
[Gateway](../../../../tools/cm5-pool/gateway.h) ·
[Capture checks](../../../../tools/cm5-pool/test_tile_capture.h)

## Boundary

Previously the [gateway](../cm5-exact/) checked the workload, but the
receiver admitted any properly packed nonoverlapping range within the
map. A gateway holding the signing key could choose different samples.
The private UART bootstrap now selects AOS_LINK_STENCIL for every
working v3 board. Only the launcher selects the workload and completed
prefix. The signed Ethernet packet and 68-byte key record sizes stay
unchanged. Older parents reject the new mode.

After returning the RX buffer and verifying the signature on its
private copy, the parent checks offset alignment and exact length.
For step m it reconstructs the initial interval with m periodic
neighbors on each side, shrinks it m−1 times and compares all three
samples of every packed word. It then applies the existing padding,
map transition, capacity and overlap checks. No invalid tile changes
history, consumes an application sequence or starts a child. A signed
refusal still consumes one transport number and one of four refusals.

The issuer, launcher, private bootstrap, signing keys, host and board
image remain trusted. The gateway can stall a session, consume its
budget or request valid tiles on multiple boards. No distributed
uniqueness, remote attestation, physical DMA containment, GPU
qualification or extension of seL4's formal assurance follows.
The generic diagnostic bootstrap remains available outside v3.

## Signed probes

One Linux host ran three etcd voters, a coordinator and six TLS
gateways, each connected to a separate QEMU Arm virt Cortex-A57
TCG board with one vCPU, 2 GiB and CHILD_SPAWN_TEST=14. The first
authentication probes now carry a canonical tile for each working
board. For new jobs the second signed request uses sequence one
and map one. Each slot tests a different invalid request.

| Slot | Offset | Words | Fault |
| ---: | ---: | ---: | --- |
| 0 | 0 | 96 | Low byte of word 0 changed |
| 1 | 0 | 96 | Middle byte of word 48 changed |
| 2 | 0 | 96 | High sample of word 95 changed |
| 3 | 0 | 95 | Correct samples, truncated partition |
| 4 | 1 | 96 | Correct samples, shifted partition |
| 5 | 2208 | 95 | High sample of the last periodic word changed |

The capture verifier independently builds every whole map, checks
both signature directions, requires generic admission of the six
challenge bodies and matches their signed refusals. Sequence one
must then succeed for the real work. The [host test](../../../../tools/cm5-pool/test_link_ranges.c)
walks all 144 ranges tail first and flips one bit in each byte of
all 13,818 words, checking unchanged history on rejection. It also
covers shifted and short ranges, unused data, repeats and bootstrap
prefixes 0 through 255.

## Reproduction

Use the [native prerequisites](../cm5-native-bind/) with the four-board
SDK, REMOTEOS_SDL_BIN, etcd and etcdctl on PATH, OpenSSL 3, the
aarch64-unknown-none Rust target and a populated Cargo cache. Adjust
host core selection to the lab. Serialize the fixed job ID.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
lab=$(mktemp -d)
for mode in barrier limits quorum; do
    timeout -k 15 610 taskset -c 0-15 make -j6 GUEST_OS=none \
        "qualification-cm5-native-$mode" CM5_LAB="$lab/$mode"
done
CM5_RESTART_MAP=1 CM5_RESTART_AFTER=3 CM5_RESTART_AGAIN=6/23 \
    timeout -k 15 610 taskset -c 0-15 make -j6 GUEST_OS=none \
    qualification-cm5-native-restart CM5_LAB="$lab/parked"
make GUEST_OS=none qualification-cm5-board-scope-replay
make GUEST_OS=none qualification-cm5-native-{bind,quorum,restart,later,sparse,twice,cross,barrier,limits}-replay \
    qualification-cm5-signed-value-replay qualification-cm5-parent-ranges-replay qualification-cm5-padding-replay
for cc in clang gcc; do
    "$cc" -std=c11 -O2 -Wall -Wextra -Werror -fsanitize=address,undefined \
        -fno-sanitize-recover=all -UNDEBUG -idirafter kernel/agentos-root-task/include \
        tools/cm5-pool/test_link_ranges.c -o "$lab/check-$cc"
    timeout -k 2 30 "$lab/check-$cc"
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 28-31 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 28-31 cargo test --locked --offline -p xtask
timeout -k 30 2000 taskset -c 16-27 make gate
```

## Observations

| Live case | Outcome | Records |
| --- | --- | --- |
| Ordinary quorum | Alpha won. Six starts, 36 policy acknowledgements, 144 native executions, all six maps verified. Minority, observer and spent start denied. | [Summary](dispatch.log), [capture](dispatch.tar.gz), [hashes](dispatch.sha256) |
| Invalid coordinator requests | Six gateway refusals after readiness. Zero native tile executions. | [Summary](limits.log), [capture](limits.tar.gz), [hashes](limits.sha256) |
| Signed wrong result | Slot 2 failed at map 5 offset 192. One retry. The missing member blocked map 6. A new epoch restored 120 tiles and ran 24. | [Summary](quorum.log), [cut](cut.tar.gz), [resume](resume.tar.gz), [refusals](refusals.tar.gz), [hashes](images.sha256) |
| Two coordinator kills | Three tiles saved, then 143. Last epoch ran only tile 22 of map 6 with five parked boards. 36 distinct public keys across three epochs. | [Summary](parked.log), [last boot](parked.tar.gz), [hashes](parked.sha256) |

From launch to coordinator exit the ordinary job took 17,215 ms.
The two final recovery launches took 8,314 and 12,389 ms respectively.
These intervals exclude issuer work and prior teardown. Timing includes
emulation on a shared host. Barrier, limits and ordinary runs used the
same gateway hash. The two-kill experiment enables a separate kill hook.

[Initial runs](pilot/) passed with a weaker stale-map challenge.
Its map number changed while its packed words still represented the
expected next map. All four live tests were repeated after correcting
the probe to reconstruct the requested map whenever it exists.
[Final replay](all.gz) rejects both that earlier signed resume and the
pre-scope [diagnostic challenge format](../cm5-native-bind/).
The two expected assertion failures belong to those negative controls.
Replay trusts archived public keys and exercises no live quorum.

[Sanitizer checks and initial replays](replays.gz) passed. The
[host suite](host.gz) passed including 696 xtask tests with 96 ignored.
The [twelve earlier replays](regression.gz) passed after the challenge
correction. The full Make logs are quorum.gz, barrier.gz, limits.gz
and parked.gz with matching exit codes. Base revision in versions.txt
predates the clean-checkout Make fix on #681. The parent and stencil
contract stayed unchanged between the two series.

[Clean export replay](clean.gz) ran against a fresh git checkout-index
export with no untracked Cargo.lock or prior build. The [hosted check
on the base](https://github.com/jordanhubbard/agentos/actions/runs/52361837045/job/161955665111)
passed after the clean-checkout fix.

## Serial cost limitation

The local gate's [Arm serial RX timing](serial.log) covers one pressure
boot with 100 pairs. A passing protocol result does not qualify
[issue 492](https://github.com/jordanhubbard/agentos/issues/492).
Direct median rate loss was 18.32% (limit below 5%). Batch and
combined p99 increased 10.79% and 10.83% (limit below 10%). Maximum
drain was 56,240,820 ticks or 899.85 ms at 62.5 MHz. All pairs
completed within one second. A collector stall produced 32 incomplete
writes followed by recovery. The serial test uses its own image and
does not exercise the board admission path.

## OS gate

[make gate](gate.gz) [exited zero](gate.rc) with 47 QEMU passes
(27 Arm, 10 RISC-V and 10 x86-64). This included Buildroot network
and disk activity, Ubuntu console interaction, image tamper rejection,
capability revocation, the late-write fault and two-guest VNET routing
through detach, reattach and recreation. The gate ran concurrently
with separate native jobs on other cores. The host probe correction
described above occurred during the gate. The v3 board path is
exercised by the separate six-board runs. No physical devices were used.

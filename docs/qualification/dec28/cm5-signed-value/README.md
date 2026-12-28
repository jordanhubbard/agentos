# Rejecting a signed wrong result at the native gateway

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base and tools](versions.txt) ·
[Link contract](../../../../kernel/agentos-root-task/include/contracts/compute_link.h) ·
[Gateway](../../../../tools/cm5-pool/gateway.h) ·
[Verifier](../../../../tools/cm5-pool/test_native_pool.c)

## Failure and correction

In the [original run](before.tar.gz), board 2 computed map five's
96-word tile at offset 192, then flipped the low bit of the final
active output byte before signing. The old gateway marked the tile
complete. The coordinator detected the bad result and stopped after
four verified maps. This preserved integrity but lost progress.
The [old Make invocation](before.gz) exited 2. The saved worker-2
wire replay checks the signed request and reply sequence through the
failure, independently deriving the expected value and the single
wrong bit. It does not infer a successful job from the old logs.

On Ethernet the gateway now checks every active byte against the
private request after signature (on authenticated links), echo and
padding checks. It copies nothing from the tile until all comparisons
pass. A mismatch identifies the worker, map, offset and length and
terminates that session. No result data is printed in the new diagnostic.
The coordinator still verifies the tile independently against its own
reference. This adds one scalar stencil evaluation per point at the
gateway and changes the gateway digest. Refresh deployment pins.

## Live result

The [control](normal.tar.gz) completed 144 tiles in 144 executions.
On the [same fault image](wrong.tar.gz) as the earlier failure, the
new gateway refused the wrong result and the coordinator discarded
zero partial bytes. Slot 0 retried the work on a different board.
The coordinator verified all six maps and credited 144 distinct tiles
from 145 executions. Compare [before](before-images.sha256) and
[after](run-images.sha256) image hashes. [Run log](run.gz).

The [fixture](../../../../tests/child-spawn/tile_net.h) is compiled
only in the authenticated test image with CM5_TEST_WRONG_RESULT=1.
Only the selected slot, map, offset and width trigger the change.
The board serial record captures the computed value. Ethernet capture
checks the independently predicted corrupted value under the fresh
public key. The checker requires one matching final refusal on slot 2,
no later completed tile there, a first retry at that offset elsewhere,
and exact agreement with the per-slot credit ledger. The
[offline checks](first-replay.log) reject a false completion and
a truncated response. Private signing keys are excluded.

## Scope

One Linux host, six single-vCPU Cortex-A57 QEMU Arm virt boards,
seL4 child-spawn test 14, private Ethernet streams, six Linux
gateways and a TLS coordinator. Each run issues fresh Ed25519 keys.
The fault trial uses diagnostic gateways. Only deterministic,
side-effect-free work is retried. A synchronized quorum policy still
requires every slot at the next barrier. This trial establishes no
physical CM5, VideoCore, DMA, enclave, attestation or migration claim.
A compromised gateway remains able to fabricate a response or omit
work. The diagnostic uses the same host to launch and observe every
board. There is no distributed failure-domain guarantee.

## Reproduce

Use the [authenticated lab](../../../../tools/cm5-pool/README.md)
with the four-board Microkit SDK, QEMU Arm, OpenSSL, Rust target
aarch64-unknown-none and etcd tools on PATH. Keep labs private.

```sh
set -eu
umask 077
lab=$(mktemp -d)
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
timeout -k 15 600 taskset -c 16-27 make -j6 GUEST_OS=none \
    qualification-cm5-signed-value CM5_LAB="$lab/clean"
make GUEST_OS=none qualification-cm5-signed-value-replay
make GUEST_OS=none test-cm5-link-ranges BUILD_TMP_DIR="$lab/unit"
for t in regress bound
do
    extra=
    if test "$t" = bound; then extra=CM5_NATIVE_QUORUM=start; fi
    timeout -k 15 620 taskset -c 0-15 make -j6 GUEST_OS=none \
        test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 \
        CM5_NATIVE_BOARD="$lab/clean/control" CM5_LAB="$lab/$t" $extra
done
make GUEST_OS=none qualification-cm5-padding-replay qualification-cm5-exact-replay \
    qualification-cm5-native-restart-replay CM5_LAB="$lab/legacy"
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 18-28 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 18-28 cargo test --locked --offline -p xtask
```

The original failure used the base gateway and launcher with the fault
board supplied as CM5_NATIVE_BOARD to test-cm5-native-pool. Reproduce
in an isolated checkout of the base with the new fault image built
separately. The matched follow-up used test-cm5-native-pool with
CM5_NATIVE_BOARD pointing at control and CM5_WRONG_BOARD at fault.
Both used CM5_AUTH=1, CM5_ETHERNET=1 and GUEST_OS=none. The dedicated
qualification target builds both images in separate directories.

## Independent repeat and regression

The [clean target](clean.gz) rebuilt both images under new build paths.
The [gateway digest](clean-images.sha256) matched the first fixed run.
The board image digests changed, so these are separate trials.
The [clean control](clean-normal.tar.gz) completed without retry. In the
[clean fault run](clean-wrong.tar.gz) slot 5 took the one retry. All
six maps again verified with 145 executions and 144 credits. The
diagnostic's cut-to-exit timer is zero for this fault because the
launcher did not kill a process. Timing fields include shared-host
scheduling and should not be interpreted as a performance comparison.

The [final replay](final.log) checks both pairs. It rejects replacement
of just the board half of slot 2's key file with the corresponding key
from the independent repeat, as well as truncation and false completion.
The [combined CI command](ci.log) passed locally. The [five-mode
regression](regress.gz) passed normal execution, board death, gateway
death after receiving a signed result, invalid requests and padding.
The saved [signed exchanges](regress.tar.gz) also passed
[replay](regress-replay.log) after extraction. Keep the corresponding normal capture alongside each
fault run to check the earlier boot’s replay challenge.

[Host tests](host.gz) passed with 695 xtask tests and 95 ignored.
[Historical replays](legacy.log) covered padding, exact inputs and
restart. The [link test](unit.log) flipped each of the 4,656 active
byte positions over widths 1 through 96 and checked that legal
padding can coexist with an incorrect active value. It passed with
[AddressSanitizer and UndefinedBehaviorSanitizer](sanitize.log) using
`CC='cc -fsanitize=address,undefined -fno-sanitize-recover=all'`.

The [bound quorum control](bound.gz) ran the separately pinned
gateway with three local etcd voters. It verified all 144 tiles,
36 policy acknowledgements and rejection of six spent grants before
board contact. The [winning exchange](bound.tar.gz) passed offline
verification with the bound launcher. The fault runs above used the
diagnostic executable and establish no continuation guarantee after
a synchronized worker loss.

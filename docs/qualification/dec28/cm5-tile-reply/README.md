# Rejecting corrupt native child replies before publication

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance conditions](criteria.txt) · [Baseline commit](base) ·
[Versions](versions.txt) · [Frame contract](../../../../kernel/agentos-root-task/include/contracts/compute_tile.h) ·
[Receiver](../../../../tests/child-spawn/native_tile.h) ·
[Cluster verifier](../../../../tools/cm5-pool/test_native_pool.c)

## Child to parent

The child can modify every byte in its 4 KiB gift frame. On notification
the [parent](../../../../tests/child-spawn/parent_pd.c) withdraws the
mapping, deletes the child's frame slot, checks the slot is absent,
maps the frame itself and invalidates its cache. It still checks the
handshake, generation, status, offset and length. It now compares every
active 32-bit word with the stencil of its own private input and requires
zeroes through word 480 before copying any output. A high byte in the
packed input is invalid. The second read depends on exclusive ownership
between validation and copy. No device or other writer may retain access.

This costs one scalar calculation per sample and a scan of the unused
words. The first [experimental version](silent.patch.gz) stopped the
parent on failure before tearing down the pool. The final parent defers
tile errors until after suspending the child, unmapping the gift,
revoking the generation pool and checking that the TCB, frame and
notification slots are absent. Failed handshakes or teardown can still
stop the session without a response. The launcher disposes of the
failed board. Local reuse after a malformed reply remains unsupported.

## Single-board evidence

Arm virt, Cortex-A57 TCG, one vCPU, 2 GiB, seL4, no guest OS,
CHILD_SPAWN_TEST=12. After four deliberate denials, generation 20 ends
map one with 479 samples. Both patches flip one low bit in the child
before signaling. Indices below are zero-based.

| Injection | Original parent | Revised parent |
| --- | --- | --- |
| [Last active word 478](value.patch) | [Whole-map failure](before-value.serial.gz) | [Tile payload failure](after-value.serial.gz) |
| [Unused word 479](padding.patch) | [Six sums and successful completion](restored-padding.serial.gz) | [Tile payload failure](after-padding.serial.gz) |
| None | — | [Four denials, 96 valid tiles and six correct maps](control.serial.gz) |

The [first padding run](before-padding.gz) reached five maps before an
80-second launcher timeout. The [export](original-padding.gz) lacked
Git metadata and [initializing Git alone](old-padding.gz) left HEAD
unresolved. Restoring the original revision in that disposable export
and using 300 seconds produced the [complete run](restored-padding.gz).
The two revised negative runs exited Make with code 2 at peer 020.
Neither emitted a map sum. The [host sweep](ranges.gz) tests all
480 lengths and 230,400 single-word faults. GCC and Clang runs with
AddressSanitizer and UndefinedBehaviorSanitizer also passed.

The original comparison above used the intermediate validator.
[First automated series](run1.tar.gz) and [final automated series](run2.tar.gz)
contain the three build logs, serial captures, return codes and image
hashes. The latter repeats both failures and the clean control with
deferred failure reporting.

## Signed recovery

Six independent QEMU boards on one Linux host run CHILD_SPAWN_TEST=14.
Each connects over an isolated Ethernet link to a Linux gateway.
The launcher starts the modified [child](child.patch) on slot 2 only
for the fault case. The first packed triple at offset 192 is 0x83887f
on map five. The child writes one bit beyond the 96 active words,
inside the 480-word reply. The trusted parent never copies the tile.

The first run waited for the board socket timeout. The revised
[protocol](../../../../kernel/agentos-root-task/include/contracts/compute_link.h)
adds status 4 (FAILED) to distinguish a dispatched failure from
a refused request. After teardown the parent logs CM5_FAILED_TILE_REVOKED,
echoes the request identity with 96 zero output bytes, signs the frame
and clears its stored signing seed. It parks after reporting the error.
This is terminal. The session cannot accept more work. The packet size,
identity checks and 30-second deadline stay unchanged. An old gateway
rejects the unfamiliar status. On older boards the gateway can still
time out. Update image and gateway pins together.

The [gateway](../../../../tools/cm5-pool/gateway.h) checks signature,
transport number, echo and padding before reporting the failure and
exiting. The coordinator retries the pure tile on another board.
Repeated execution is allowed. The verifier requires exactly one
credit per range, all 144 ranges and all six correct map sums.
The harness measures elapsed wall time from launcher start through
coordinator exit, including QEMU startup. These are individual
observations under shared-host load. No latency guarantee follows.

| Run | Clean (ms) | Child fault (ms) | Retry slot |
| --- | ---: | ---: | ---: |
| [Silent failure](retry1.gz) | 17,267 | 52,346 | 0 |
| [Terminal response](retry2.gz) | 17,554 | 18,695 | 4 |
| [Fresh images](retry3.gz) | 16,948 | 21,460 | 5 |
| [Fixed images 1](retry4.gz) | 39,128 | 39,266 | 4 |
| [Fixed images 2](retry5.gz) | 30,001 | 18,744 | 1 |
| [Fixed images 3](retry6.gz) | 48,090 | 48,363 | 1 |
| [Fresh images and terminal record checks](retry7.gz) | 52,888 | 52,679 | 4 |

The [silent control](silent-normal.tar.gz) and [timeout](silent-child.tar.gz)
use a separate replay mode. For the [new control](normal.tar.gz) and
[failed child](child.tar.gz), the verifier reconstructs each signed
Ethernet packet from the stencil reference, checks both public keys
and transport order, and requires a terminal failure with no success
or END from the failed board. The [additional pairs](repeats.tar.gz)
have their own boot keys. The [bound control](quorum.tar.gz) and
[quorum test](renew.gz) exercise the normal launch separately with three
etcd voters. The coordinator rejected minority, observer and reused
authorizations. The fault pairs use the diagnostic TLS harness. They
do not establish failover of the production coordinator.

## Reproduction

Use a Linux checkout with initialized vendor submodules, the Arm
[lab setup](../cm5-native-bind/), the recorded four-board SDK, etcd
3.5.16, OpenSSL 3 and a populated Cargo cache. The live targets require
Git, GNU tar, GNU timeout and local temporary space. Choose available
cores. Keep SDK and REMOTEOS_SDL_BIN paths absolute. The Make targets
copy tracked working files into a temporary checkout and patch only
its child source. Use a fresh lab and serialize the fixed quorum job.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
lab=$(mktemp -d)
for mode in reply retry; do
    timeout -k 30 2000 taskset -c 8-15 make -j6 GUEST_OS=none \
        "qualification-cm5-tile-$mode" CM5_LAB="$lab/$mode"
done
timeout -k 15 610 taskset -c 0-7 make -j6 GUEST_OS=none \
    qualification-cm5-native-quorum CM5_LAB="$lab/quorum"
make GUEST_OS=none qualification-cm5-tile-retry-replay
```

For the fixed-image pairs, set src to the tile-reply directory printed
by the retry target. Keep the same paths while verifying the hashes.

```sh
for n in 4 5 6; do
    timeout -k 15 540 taskset -c 8-15 make -j6 GUEST_OS=none \
        test-cm5-native-pool CM5_LAB="$lab/retry$n" CM5_AUTH=1 CM5_ETHERNET=1 \
        CM5_NATIVE_BOARD="$src/control" CM5_CHILD_BOARD="$src/fault" \
        cm5_native_modes="normal child"
done
```

For the original single-board results, start with the [base](base)
in a separate disposable checkout. Apply value.patch or padding.patch
to the clean child, one at a time. For the intermediate silent
implementation instead apply silent.patch.gz after decompression,
then the child.patch to a distinct fault build for slot 2. Its logs
record the two image paths. Replay both directly with the current
replay target. Retired silent evidence cannot satisfy the current
protocol.

```sh
timeout -k 10 420 taskset -c 8-15 make -j6 GUEST_OS=none \
    qualification-cm5-native QEMU_TEST_TIMEOUT=300
for mode in signed-value native-pool native-ethernet; do
    timeout -k 20 650 taskset -c 0-7 make -j6 GUEST_OS=none \
        "qualification-cm5-$mode" CM5_LAB="$lab/$mode"
done
taskset -c 28-31 make test-host BUILD_TMP_DIR="$lab/host"
timeout -k 30 2000 taskset -c 16-27 make gate
```

## Validation boundary

The [full replay](complete.gz) and [clean export](clean.gz) both
verified all six signed recovery pairs, the silent baseline and the
bound control. A truncated frame, an extra byte, a missing failure,
a changed failure suffix and a substituted signature were each
rejected. Replaying one failure mode as the other failed in both
directions. The [clean export regression](clean-past.gz) also repeated
the historical checks with the final terminal record verifier.

The [host suite](finalhost.gz), [two sanitizer builds](sanitizers.txt),
[14 earlier replays](past.gz), [signed wrong result](signed-value.gz),
[UART board loss](native-pool.gz) and [Ethernet board loss](native-ethernet.gz)
passed. The independent signed wrong-result case alters a value after
the parent check. Retain both the gateway and coordinator checks.

The [first general gate](gate.gz) ran during cluster experiments. After
24 successful QEMU checks, test-serial-rx reported a [drain expiration](serial-expired.gz)
at generation 80. The guest counter runs at 62,500,000 Hz.
The direct call took 17,866 ticks. The intervening plain batch took
49,817,946 and the traced batch took 15,833,941. The whole interval
was 65,671,095 ticks (1.051 seconds). No yields occurred before the
first post-signal expiration check. The evidence cannot distinguish
service cost from descheduling. This remains a failed deadline under
[issue 492](https://github.com/jordanhubbard/agentos/issues/492).
No change to the trace workload, scheduling profile or deadline is
part of this work.

All boards are emulated on one machine. No physical CM5, DMA,
VideoCore, distributed memory, guest migration or formal assurance
claim follows. A hung child or transport failure can still require
the deadline path. The launcher, signing material and host remain
trusted.

A [second full gate](sologate.gz) used the final source and the same
CPUs with the CM5 launches stopped. It also passed 24 checks before
[expiring](solo-expired.gz), at generation 84. The plain batch used
34,768,326 ticks, the traced batch 34,090,330 and the whole interval
68,864,982. This disproves a requirement for concurrent cluster load
to reproduce the failure. Both expirations followed an intervening
plain batch. The requester had already exceeded the deadline by the
time it returned from signaling the collector. Waiting for the
collector after return cannot account for the excess.

The [host topology](cores.txt) identifies CPUs 16–27 as members of
cpu_atom and CPUs 8,10,12,14 as separate cpu_core cores. For the
[remaining tests](remainder.gz) the launcher was pinned to the latter.
The bounded-pl011 loader and image SHA-256 values match across these
three invocations. The clock, scheduling contracts and deadlines did
not change. This is a host-affinity comparison under uncontrolled load.

The [performance-core serial run](core-rx.gz) completed all 100 pairs
with a maximum drain of 21,770,037 ticks (348.32 ms). It missed all
three cost targets. Direct median rate loss was 18.31% and p99 latency
increased 1,053.44%. Batch loss was 48.75% and p99 increased 62.96%.
Combined loss was 48.64% and p99 increased 62.87%. These are RX test
measurements. The 30-boot paired campaign remains separate.

```sh
timeout -k 30 2400 taskset -c 16-27 make gate
timeout -k 30 2000 taskset -c 8,10,12,14 make -k test-serial-rx \
    test-trust-anchor test-fault-handler test-riscv64 test-vnet-control test-vnet-two-guest
timeout -k 30 2100 taskset -c 8,10,12,14 make -k gate
```

All 23 checks in the continuation passed, ending with two-guest
routing and durable reconciliation. This continuation does not turn
either interrupted gate into a successful run.

The [complete performance-core gate](coregate.gz) exited
[zero](coregate.rc) with 47 successful QEMU checks, including the
two-guest VNET proof. The implementation is [5fbcb702e](https://github.com/jordanhubbard/agentos/commit/5fbcb702e089da0366cfd9260788dfd58a3678ec).
Its commit was recorded during the initial host phase. The source
files were unchanged during the run. All four bounded-pl011 runs used
the same loader and image hashes. Maximum drain in the full passing
gate was 21,854,360 ticks (349.67 ms). Combined median rate loss was
46.76%, outside the target. Gate success certifies neither the serial
cost threshold nor a deadline on all host core types.

The [hosted CM5 job](https://github.com/jordanhubbard/agentos/actions/runs/52376572883/job/162006029159)
also passed the new capture replay at that implementation revision.

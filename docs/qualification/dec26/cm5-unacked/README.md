# Gateway failure after native execution

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Signed captures](receipts.tar.gz) ·
[Live run](native.log.gz) · [Image digests](images.sha256)

Six independent seL4 Arm virt QEMU boards ran the same six-step
periodic heat stencil. The coordinator checked every word of each
returned tile. A separate host verifier reconstructed the inputs and
outputs from the initial state, checked signed Ethernet captures against
the launch public keys and checked the board UART receipts. It now
also requires the exact per-slot credit counts and result sum for
each map, in order.

| Failure injection | Executed | Credited | Retries | Launch to coordinator exit | Cut to coordinator exit |
|---|---:|---:|---:|---:|---:|
| None | 144 | 144 | 0 | 21.695 s | — |
| Board 2 killed before send | 144 | 144 | 1 | 45.332 s | 15.494 s |
| Gateway 2 killed after reply | 145 | 144 | 1 | 51.921 s | 12.508 s |

In the last run, board 2 returned sequence 16 for map 5, offset 192,
length 96. The [gateway](../../../../tools/cm5-pool/gateway.h) verified
the signed reply and stopped before forwarding any result bytes. The
[launcher](../../../../tools/cm5-pool/test_native_pool.c) confirmed
SIGSTOP, killed that gateway and verified SIGKILL. Board 5 executed
attempt 1 at local sequence 20. Both results matched the reference.
The coordinator credited 5, 5, 0, 5, 5 and 4 tiles in map 5, respectively.
All six map sums matched. The credit check establishes accounting in
these observed runs. The duplicate execution shows why this retry
policy requires pure work. It cannot transfer exclusive write authority.

Times include other work and map 6. They are single observations on
a shared host, unsuitable as migration pauses or recovery guarantees.
The unchanged seL4 test images and trust assumptions are documented
in the [original signed fixture](../cm5-auth/). The gateway, host,
UART provisioning and supplied public keys remain trusted. The test
covers Linux process death on a private link. Physical hardware, DMA
and VideoCore qualification remain open.

## Reproduction

    make qualification-cm5-unacked-replay
    make qualification-cm5-unacked-replay \
      CM5_REPLAY_FLAGS='-O1 -g -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'

Both [ordinary](replay.log.gz) and [instrumented](san.log.gz) offline
runs verified all three cases. Both rejected attributing all 24 tiles
to the lost worker and deleting the uncredited execution from a
temporary copy. The [previous verifier](old-credit.txt) accepted the
same credit reassignment on a copy of the preceding loss run. The
[new verifier](new-credit.txt) rejected it. The first sanitizer attempt
using global CC flags [failed during xtask linking](global-cc.log.gz).
The dedicated flag now applies only to the replay executable.

For fresh QEMU images use the SDK and Rust setup from the signed fixture.

    make qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"

Here the host programs were rebuilt and the previously qualified
loader and OS binaries reused. Set board to the directory with both files.

    make test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 GUEST_OS=none \
      CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$board"

The [UART](native-pool.log.gz) and [unsigned Ethernet](native-ethernet.log.gz)
host regressions also passed both normal and pre-send loss. Run the
same command with the corresponding board directory, omitting CM5_AUTH
for Ethernet and both flags for UART. Their [UART](native-pool.tar.gz)
and [Ethernet](native-ethernet.tar.gz) archives include image digests.
The [host regression](host.log.gz) passed with all 32 live SDL checks
using the [external service setup](../cm5-join/README.md#host-regression-with-the-external-display-service).

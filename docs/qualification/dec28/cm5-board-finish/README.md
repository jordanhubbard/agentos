# Revocation between a TLS finish request and a signed board command

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Build inputs](versions) · [Recordings](links.tar.gz)

The [hosted test](../cm5-finish/) checked the worker's decision. Here
six Arm virt QEMU instances boot the same native seL4 stencil image.
Each gateway owns one private Ethernet connection to a board and a
separate mutually authenticated TLS connection to the coordinator.
All six receive signed policy before each map. The test launcher stops
gateway zero immediately before it checks finish. The launcher waits
for coordinator success and that specific stop before resuming it.
Only the negative case replaces slot zero's local list with revision
two revoking the coordinator. Peers retain revision one.

| Run | Slot zero | Other links |
| --- | --- | --- |
| [Guard removed](old-run.gz), revocation | Signed end request and response, CM5_DONE 24 | Five completed |
| [Current policy](pair.gz) | Signed end request and response | Five completed |
| [Revocation](pair.gz) | Gateway exit 2, no end request, no CM5_DONE | Five completed |

The unguarded run failed the expected exit check. Its result remains
marked failed. The [launcher and image hashes](old-run.sha256) match
the [guarded pair](pair.sha256). Only the gateway executable differs.
Each run has fresh credentials and distinct board link keys. All three
coordinators verified six maps of 24 tiles without retry. The coordinator
does not wait for finish acknowledgements. Job success alone cannot
establish teardown.

The [reader](../../../../tools/cm5-pool/test_native_pool.c) verifies
each signed request and reply against the expected stencil computation
and credits, then checks for EOF at the expected boundary. For the
unguarded negative run it checks the full six end exchanges observed
despite revocation. [Replay](replay.gz) checks the public coordinator
certificate against the corresponding signed local list. OpenSSL skips
wall-clock validity only for archived test credentials. Replay also
tries an extra byte on the revoked link, an invented board completion
and a deleted gateway denial. All three were rejected in ordinary and
[Clang ASan and UBSan replay](sanitized.gz).

The [first live trial](trial.gz) used the same gateway and board
[images](trial.sha256) before tightening per-map log checks and saving
public test certificates. The final pair supplies the archived controls.
The [host suite](host.gz), [prior signed Ethernet and UART replays
and policy check](regression.gz) cover the shared reader.

## Reproduce

Use the [authenticated Arm prerequisites](../../../../tools/cm5-pool/README.md)
and private local directories. CPU numbers are lab specific.

```sh
set -eu
umask 077
lab=$(mktemp -d)
timeout -k 15 580 taskset -c 0-11 make -j4 GUEST_OS=none \
    CM5_LAB="$lab" qualification-cm5-board-finish
make GUEST_OS=none qualification-cm5-board-finish-replay
make GUEST_OS=none qualification-cm5-signed-value-replay qualification-cm5-uart-replay policy-check
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

For the archived pair, the [board build](image.gz) used a shared
absolute CM5_NATIVE_BOARD path. In a disposable export remove only
the require_current call for "finish" in tools/cm5-pool/network.c
to repeat the failed comparison. Set image to the original absolute
board directory. Run the following from the export, then repeat with
intact sources, a fresh lab and cm5_native_modes="finish-current finish-denied".

```sh
timeout -k 15 555 taskset -c 12-21 make GUEST_OS=none \
    CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$image" \
    test-cm5-native-pool CM5_ETHERNET=1 CM5_AUTH=1 cm5_native_modes=finish-denied
```

This diagnostic gateway uses disposable keys and a test-only stop.
It bypasses quorum enrollment. The trusted host owns the keys,
captures and supervisor. A denied finish leaves the board unconfirmed.
The launcher reaps QEMU separately. This test provides no evidence of
autonomous board revocation, physical fencing, DMA isolation or GPU work.

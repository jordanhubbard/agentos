# Signed retirement after sparse recovery

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base](versions) ·
[Previous v4 captures](../cm5-quorum-confirm/)

The previous parent refused every request when provisioned as parked.
This kept it from running tiles but left the coordinator unable to
distinguish an idle board from a lost gateway at finish. The v4 gateway
now requests retirement over the original authenticated Ethernet session
after the TLS finish and policy checks. The parked parent still refuses
ordinary work and END. Retirement records no tile or completed map.

## Protocol and authority

The [shared contract](../../../../kernel/agentos-root-task/include/contracts/compute_link.h)
reserves offset 0x49544552 on a zero-map, zero-count request with
application sequence one and 96 zero input words. The enclosing signed
frame binds the slot and next transport counter to the session keys.
Only a privately provisioned parked parent accepts it. A working parent
rejects the reserved offset through its existing END and map checks.

[The parent](../../../../tests/child-spawn/tile_link.h) signs status 5
with the same fields and zero output. It clears its local seed before
enqueueing the reply and returns from the service loop. This is a source
property. The console marker precedes transmission and alone proves
neither receipt nor erasure. [The gateway](../../../../tools/cm5-pool/gateway.h)
requires the signed reply before returning the TLS confirmation.
The restart test also sends one dirty retirement first. Its rejection
uses the fourth allowed denial and preserves application sequence one.

## Live results

Each run used one Linux host, three etcd voters, six AArch64 seL4 QEMU
virt boards and six gateways, followed by six fresh boards and gateways.
The harness killed the coordinator during map six, reaped the original
processes, rejected premature resume and issued new grants. The two
launches used 24 distinct public link keys. Each resumed job verified
144 tiles across six maps. Reuse of a spent grant failed.

| Capture | Saved | New executions | Retired slots | Confirmed mask | Resume launcher to coordinator exit |
| --- | ---: | ---: | --- | ---: | ---: |
| parked.gz | 143 | 1 | 1–5 | 63 | 6,292 ms |
| cached.gz | 144 | 0 | 0–5 | 63 | 7,057 ms |
| legacy.gz (v3) | 143 | 1 | none | unavailable | 6,553 ms |

Both v4 coordinators exited zero. Map six in the first v4 trial
restored mask 0xdfffff, leaving tile 21 to slot zero. The recovered
stencil sum was 283081 over 2303 points. The single-run timings include
new QEMU startup. No running guest or live agent memory moved.
This fixture trusts the launcher, host, gateways, policy files and
board provisioning. Physical fencing, DMA isolation, independent
machines and VideoCore remain outside the result.

## Reproduce

Use the [quorum setup](../cm5-quorum-confirm/#reproduction) with fresh
private scratch directories on a local filesystem and no concurrent
launcher for this job. The second and third trials reuse the first image.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
lab=$(mktemp -d)
timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
    qualification-cm5-quorum-confirm CM5_LAB="$lab" \
    CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24
for profile in confirm restart
do
    timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none \
        test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 \
        CM5_NATIVE_BOARD="$lab/native-auth/image" CM5_NATIVE_QUORUM="$profile" \
        CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=6 CM5_RESTART_AFTER=23
done
make GUEST_OS=none test-cm5-link-ranges
make GUEST_OS=none qualification-cm5-quorum-confirm-replay qualification-cm5-retire-replay
make GUEST_OS=none CC=clang CM5_REPLAY_FLAGS='-fsanitize=address,undefined -fno-sanitize-recover=all' \
    qualification-cm5-quorum-confirm-replay qualification-cm5-retire-replay
make test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo test --locked --offline -p xtask
timeout -k 30 2250 taskset -c 24,26,28,30 make -k gate
```

[Replay data](recovery.tar.gz) contains selected logs, public keys,
first packets, wire captures, hashes and saved tiles. The saved subset
was copied from the final checkpoint using each observed cut mask
after live validation of unchanged records. Replay verifies the signed
exchanges, rejects altered masks, flips the last byte of the slot-five
reply signature, requires the board signature check to fail, restores
the capture and verifies it again. The separate historical verifier
still requires the old signed refusals and missing masks.

Each compressed command log has an exit code in a matching .rc file.
The initial sanitize invocation passed sanitizer switches through CC,
which broke Rust dependency linking. The scoped flags above passed
both archives in both-sanitized.gz.

## Upgrade failure

[Old image run](oldboard.gz) and [selected logs](oldboard.tar.gz)
preserve a deliberate mismatch. Repeat the 23-tile confirm case with
CM5_NATIVE_BOARD pointing at the previous build from the
[original quorum trial](../cm5-quorum-confirm/), matching the loader
and image hashes recorded in images.sha256. Slot zero executed the last
tile. All five parked boards refused work, END and the test-only dirty
request. Each reached the denial limit on the subsequent retirement.
The coordinator reported status zero for the maps, confirmed mask 1
and unconfirmed mask 62. The positive launcher rejected that outcome
and Make returned 2. This exact denial count includes the test probe.

Deploy matching parent and gateway builds. Reap or independently fence
prior participants, refresh pins and credentials and issue fresh grants.
On missing confirmation retain the checkpoint for operator review and
fence before reuse. Never reinterpret a refusal or timeout as retirement.

## Regression evidence

The [host suite](host.gz), [xtask suite](xtask.gz) and formatting check,
[link contracts](ranges.gz), [policy and recovery checks](regressions.gz),
[additional archive regressions](archive-regressions.gz) and
[clean source export replay](clean-replay.gz) passed. The main Rust
test binary ran 630 tests and ignored 79, including live cases invoked
separately. The contract test changes one bit per byte in all 404 request
bytes and in the response fields from sequence through output. It also
rejects retirement for the three working modes.

The [full gate](gate.gz) exited 2 with 46 of 47 board checks passing.
The child-spawn serial RX case runs without the tile link. At generation
70 its paired trace deadline expired at 68,145,783 ticks (1090.33 ms
at 62.5 MHz). The direct publication, intervening control and pre-signal
batch took 22,981, 38,457,201 and 27,815,482 ticks. Their sum already
exceeded one second before notification. The producer recorded zero
wait-loop yields. Reducing only the final wait cannot recover this miss.
The separate default child-spawn test passed its functional checks but
lost 78.87% median throughput with 1.04% higher p99 latency.

Repeat only the failed target on each [CPU set](host-topology) sequentially.
Keep the one-second guest deadline. The Make timeout guards the whole run.

```sh
for cpus in 24,26,28,30 8,10,12,14
do
    timeout -k 15 580 taskset -c "$cpus" make -j4 test-serial-rx QEMU_TEST_TIMEOUT=300
done
```

Each cell shows median rate loss / p99 latency increase in percent.
The limits are strictly below 5 / 10. These individual observations
cannot establish an affinity effect or qualify [#492](https://github.com/jordanhubbard/agentos/issues/492).

| Run | Direct | Batch | Combined | Maximum drain |
| --- | ---: | ---: | ---: | ---: |
| [Same CPU mask](rx-repeat.gz) | 24.36 / −5.28 | 25.17 / 19.33 | 32.30 / 9.94 | 848.71 ms |
| [Prior trace CPU mask](rx-prior.gz) | 16.06 / 2566.81 | 43.77 / −1.07 | 42.55 / −1.07 | 352.12 ms |

The loader and image hashes in all three trace-images-v2 records
matched. Each isolated retry passed the protocol and deadline checks.
Neither met the cost target. The failed gate remains recorded.

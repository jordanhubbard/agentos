# Recovering from a corrupt UART stencil result

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent](base) · [Tools](versions) ·
[Gateway](../../../../tools/cm5-pool/gateway.h) ·
[Launcher and replay](../../../../tools/cm5-pool/test_native_pool.c)

## Failure and correction

The private UART gateway used to decode hexadecimal bytes directly
into the request buffer. It reported completion for any well-formed
reply of the expected length. In the [first run](before.tar.gz) the
coordinator caught the error and stopped at map five. The launcher
[failed its rejection assertion](before.gz). No bad map was accepted.

In a disposable source copy the [fault](uart.patch) flips the last
active byte after the parent has validated the child and revoked its
generation. Only slot 2 boots that image. In map five at offset 192,
the final byte is 8f instead of 8e. The gateway now decodes into a
private response, checks the same stencil equation as Ethernet against
all original inputs, and only then replaces the caller's buffer. A
wrong value terminates the gateway with exit code 2 before TLS delivery.
Malformed hex, extra bytes and hidden suffixes after CR are rejected.
The coordinator sees a lost worker and retries the pure tile elsewhere.

Builds in separate trees produced different image hashes. To isolate
the change, the [matched control](matched.tar.gz) used the same launcher
binary and four loader/image hashes as the passing run, replacing only
the gateway header with the version from the parent commit and rebuilding
the gateway. The old gateway again reported completion. The coordinator
[stopped](matched.gz) with `invalid result slot 2 map 5 offset 192 attempt 0`
after verifying four maps.

## Results

[Build and launch](after.gz) · [Board, gateway and coordinator logs](after.tar.gz)

Six Arm virt boards each ran one Cortex-A57 vCPU under QEMU TCG with
2 GiB RAM, seL4 and CHILD_SPAWN_TEST=13. The private Unix sockets,
TLS gateways, temporary CA and coordinator ran on one Linux host.

| Scenario | Native executions | Retries | Unique credits | Start to coordinator exit |
| --- | ---: | ---: | ---: | ---: |
| Normal | 144 | 0 | 144 | 19,633 ms |
| Kill before dispatch | 144 | 1 | 144 | 21,000 ms |
| Wrong last byte | 145 | 1 | 144 | 19,622 ms |

In the corrupt case slot 1 completed the retry. Every scenario verified
all six maps of 2,303 points. The last sum was 283,081. These single
observations include startup. The control plane may execute work twice.
The private UART has no authentication. QEMU, the launcher and gateways
remain trusted. No claim about physical CM5 throughput, DMA containment,
VideoCore execution or shared memory follows from these tests.

## Repeat

Use Linux with the [recorded tools](versions), initialized submodules,
the Arm SDK in `MICROKIT_SDK`, OpenSSL development headers, Cargo
dependencies and enough space for a private source copy and two builds.
The live Make target prints its output directory and removes the temporary
source tree and test keys. The standalone replay needs a C compiler,
Make and ordinary Unix tools only.

```sh
timeout -k 20 1440 make GUEST_OS=none qualification-cm5-uart-retry
make GUEST_OS=none qualification-cm5-uart-replay
make GUEST_OS=none qualification-cm5-tile-retry-replay qualification-cm5-board-scope-replay
make test-host
make GUEST_OS=none CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all' test-cm5-link-ranges
timeout -k 30 2250 taskset -c 8,10,12,14 make -k gate
```

For the matched failure, use a second source export with only
`tools/cm5-pool/gateway.h` restored from [base](base). Set `out` to the
absolute directory printed by the live run. Keep its original logs intact.

```sh
make GUEST_OS=none test-cm5-native-pool CM5_LAB="$out/matched" \
    CM5_NATIVE_BOARD="$out/control" CM5_WRONG_BOARD="$out/fault" cm5_native_modes=wrong
```

The [fast test](../../../../tools/cm5-pool/test_uart.c) exercises the
gateway over a socket pair. A shared caller buffer exposes partial
writes even after the gateway exits. It [failed on the old gateway](old-test.gz)
and passed lengths 1 through 96 under [Clang sanitizers](san.gz).
The [replay](replay.gz) independently calculates expected results,
checks the ordered UART lines and gateway copies, and rejects four
edits including a corrected byte substituted for the expected fault.
[Clean source replay](clean.gz), [signed Ethernet regressions](host.gz)
and [host suite with the fast test](regress.gz) passed.

The [local OS gate](gate.gz) exited 0 with 47 board passes including
two-guest VNET recovery. It ran alongside the separate live UART tests.
The [hosted parent job](https://github.com/jordanhubbard/agentos/actions/runs/52383978530/job/162032823474)
could not connect to the pinned FreeBSD archive on three attempts.
That independent qualification remains open under #528.

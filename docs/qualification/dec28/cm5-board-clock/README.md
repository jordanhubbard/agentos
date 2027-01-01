# CM5 gateway socket deadlines

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base and tool versions](versions)

The old per-socket timeout restarted with each successful read. A partial
UART line could stall inside fgets beyond the tile deadline. Ethernet
fread had the same per-read semantics. The [gateway](../../../../tools/cm5-pool/gateway.h)
now polls on every stdio refill with the remaining monotonic budget.
Each Linux process has one board and handles one command at a time.
The socket uses nonblocking I/O. Short or blocked writes end the session
because retrying a partial stream frame could corrupt the next request.
Bound startup inherits the policy deadline. Diagnostics start their own
timer. Tile and finish use the original worker command deadline, including
negative probes. Finish receipts also retain the shorter three-second
send limit. Rebuild gateways and workers and refresh executable pins.

## Reproduction

On Linux with the repository's Arm virt Microkit SDK, QEMU, OpenSSL,
etcd and etcdctl 3.5.16 on PATH, use separate private lab directories.
Keep the generated credentials private.

```sh
umask 077
timeout -k 15 590 taskset -c 0-7 make -j6 GUEST_OS=none test-host CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 16-23 make -j6 GUEST_OS=none qualification-cm5-native-pool CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 24-31 make -j6 GUEST_OS=none qualification-cm5-dispatch-policy CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 8-15 make -j6 GUEST_OS=none qualification-cm5-confirm CM5_LAB="$(mktemp -d)"
timeout -k 15 590 taskset -c 0-9 make -j6 GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12 CM5_LAB="$(mktemp -d)"
```

The host allowed CPUs 0–31. The signed run requested 24–35, effectively
24–31. An initial [serial invocation](affinity-error.log) selected CPUs
outside the allowed set and failed before make. The command above uses
the corrected mask.

## Evidence

Apply [probe.patch](probe.patch) to a disposable checkout of the base and
run `make GUEST_OS=none test-cm5-link-ranges` to reproduce the
[old failure](before.log). A Unix socket pair delivers all but the final
word and terminator of a UART response. The old gateway still held the
socket after 901 ms with a 300 ms budget. The [fixed host run](host.log)
observed EOF after 300 ms and checked all 96 shared input words remained
unchanged. It also exercised full send queues and expired tile and finish
requests. The host log contains selected output including ignored tests.

This is a Linux gateway timeout. Expiry does not revoke a request already
accepted by a board. It cannot bound scheduler suspension, filesystem
operations, credential provisioning or logging. The partial-line fault
uses a socket pair. The integration runs use six emulated Arm virt seL4
boards per pool on one host. No physical CM5, VideoCore or DMA claims.

## Six-board results

[Coordinator output](coordinator.log) includes a verified sum for each
completed map. [Quorum recovery](quorum.log) killed the coordinator at
map five and reaped six gateways and six boards. On restart the harness
rejected early start and grant reuse, restored 108 saved tiles and ran
36 remaining tiles. All six finish confirmations arrived. The separate
withdrawal case set only bit zero in the unconfirmed mask. An unavailable
finish confirmation does not undo the verified numerical result.

See [scenario records](results.jsonl) and the suite-specific SHA-256
manifests. Each suite rebuilt its private Linux gateway and Arm image.
These timings include emulator contention and are unsuitable for
throughput comparisons. The intermediate UART and signed runs preceded
the change to bound startup. Only final builds appear in these records.

All seven direct scenarios verified 144 tiles with 144 native executions
each. Board loss, withdrawal before signed dispatch and expiry before
signed dispatch each incurred one retry. Both normal runs and both
finish cases required zero retries. The finish denial was intentional.

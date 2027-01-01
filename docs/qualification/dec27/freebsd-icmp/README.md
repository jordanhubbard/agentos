# FreeBSD 15 gateway delivery under SSH traffic

[Issue 633](https://github.com/jordanhubbard/agentos/issues/633) ·
[Criteria](criteria.txt) · [Build inputs](versions.txt) ·
[DVD staging](../freebsd-kernel/)

The [prior session](../freebsd-kernel/session/terminal.log.gz) reached
the network marker with only two replies. Both new baseline boots reached
that same marker. In [boot one](first/echo.json) SSH received all three.
In [boot two](second/echo.json) the gateway ARP exchange and separate
console ping succeeded. SSH ping reported three transmissions. Sequence
zero never appeared at QEMU net0. Sequences one and two reached the
gateway and returned to the guest. The failure was upstream of the
observed link. Neither guest submission to virtio nor a specific drop
site for that packet can be inferred from the outer capture.

## Change and scope

[libvmm](../../../../libvmm/src/virtio/net.c) previously returned a
zero-length used entry and advanced the TX cursor when the backend
had no space. For agentOS queues, the VMM now keeps that chain pending,
requests notification and checks again before yielding. The
[virtualizer](../../../../platform/net-virt/net_virt.c) signals the
owning VMM after returning buffers, even without incoming traffic.
[Service](../../../../platform/net-virt/vmm_virtio_net.c) retries on
the existing event path. A single diagnostic per device generation
reports cursor progress on retry. It contains no packet data and
does not identify which protocol was deferred.

The [queue test](../../../../tests/platform/test_virtio_net_rx_accounting.c)
exhausts one buffer across a 16-bit wrap and checks ordered payloads,
repeated service and cancellation. The [x86 MMIO test](../../../../tests/platform/test_x86_net.c)
withholds all buffers and exercises the VMM wake handler twice without
a second guest kick. These are host component tests. Invalid descriptors,
driver rejection and downstream loss remain separate failure modes.
There is no physical NIC, migration or general no-loss claim here.

## Reproduce

Use the pinned Arm DVD and SDK above on Linux with a free loopback port.
Each invocation launches a fresh QEMU Arm virt instance and runs the
original console and SSH probes with no added warmup.

    taskset -c 0-15 make qualification-freebsd-echo QEMU_TEST_SSH_PORT=15281
    cargo test --locked --offline -p xtask --test freebsd_echo
    make test-x86-net-host
    make test-host
    make policy-check
    taskset -c 0-15 make gate

The first two attempts ran the inner e2e-freebsd15 and ignored recorder
commands separately. Each rc file records the inner profile exit status.
The [recorder](../../../../xtask/tests/freebsd_echo.rs) additionally
requires three attributed guest replies. It writes the report before
failing on partial delivery. The offline tests replay filtered Ethernet
captures and distinguish missing requests, replies and terminal receipts.
QEMU timestamps are host microseconds. Do not subtract them from
guest-reported round trips. Keep raw captures and transcripts private.

## Cold boot results

| Attempt | Guest receipts | Sequence zero guest RTT | TX retry diagnostic |
|---|---:|---:|---|
| [First baseline](first/) | 3/3 | 1066.381 ms | unavailable |
| [Second baseline](second/) | 2/3 | missing | unavailable |
| [Retry enabled](third/) | 3/3 | 2172.524 ms | unavailable |
| [Retry and logging](fourth/) | 3/3 | 1232.059 ms | seen |
| [Repeat with logging](fifth/) | 3/3 | 1476.248 ms | seen |

Both instrumented launches show the retry mechanism ran. Across all
three corrected trials the first guest RTT exceeded one second, even
though the gateway replied within two host microseconds of seeing each
first request. These five boots cannot establish a loss rate or assign
the original missing packet to a particular queue. The prior failure
is preserved in [the strict check](second/check.txt). Each directory
contains the QEMU launch excerpt, filtered pcap, guest ping output,
correlated JSON and profile exit code. Launch paths are relative to
the checkout.

[Regression excerpts](checks.log.gz) cover policy, replay and the full
gate including test-host. The gate exited zero with 27 Arm, 10 x86-64
and 10 RISC-V QEMU passes, including two-guest VNET reconciliation.
The live recorder is selected explicitly by the qualification target
and ignored during offline replay.

# Direct serial latency across a seL4 call

[Issue 492](https://github.com/jordanhubbard/agentos/issues/492) ·
[Criteria](criteria.txt) · [Versions](versions) · [Launch order](order.txt) ·
[Captures](paired/) · [Guest tick results](results.jsonl) · [Replay](nine.gz)

## Finding

In the [previous trial](../trace-both-ends/) two direct rate misses
were already present when IPC returned. Three groups of three QEMU
boots now localize elapsed time within that round trip. Each boot has
100 generations under resource pressure, two direct calls and two
64-call batches per generation. Counts below include both plain and
traced direct requests. A long interval means at least 1,562,500 ticks
(25 ms on this 62.5 MHz guest clock). Counts are intervals, not boots.

| Group | Requests | Prepare | Delivery | Service | Reply | Decode | Post |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| [clock](clock.patch.gz) | 600 | included in delivery | 15 | 0 | 2 | included in reply | 3 |
| [edges](edges.patch.gz) | 600 | 0 | 17 | 0 | 4 | 0 | 0 |
| [wait](wait.patch.gz) | 600 | 0 | 9 | 0 | 2 | 2 | 1 |

In the wait group the service took its last pre-receive timestamp
after the requester's send timestamp four times. These were both
calls of generation 1 in wait-2 and wait-3. All four delays before
that receive stamp exceeded 25 ms. Five other long deliveries happened
after both parties had taken their pre-syscall stamps. In wait-3,
generation 43 set traced p99 at 3,217,201 ticks. Of these 3,214,442
were delivery and 215 were service. Plain p99 was 228,461 ticks.

This narrows the investigation to the interval around IPC handoff for
those five calls. The stamps cannot prove that the service entered the
kernel or blocked before a particular send. They cannot distinguish
budget exhaustion, a preemption, kernel execution, emulation delays or
host contention. The longest measured service interval across the
three groups was 40,212 ticks (0.64 ms). Optimizing the handler alone
would leave most of the observed long intervals unexplained.

## Measurement contract

The first image adds server timestamps after receiving a message and
before issuing the reply. The requester stores its existing direct start
stamp. The next image brackets seL4_Call after encoding and before
decoding. The last also records the service stamp before the Recv or
ReplyRecv that received this request. ReplyRecv can supply both a
previous exit and the next wait stamp. Delivery ends after the server
receive returns. Reply starts just before the server issues ReplyRecv.
Post includes requester checks and, when enabled, publication.
For wait, before_wait and after_wait partition delivery at the later
of requester send and service pre-receive. Do not add these to delivery.

The test service recognizes the initial foreign slot, the 13,000
well-framed measured calls and the extra call with a stalled collector.
It checks badge consistency, stores only 200 successful direct intervals
privately and prints them through its existing PL011 after the stalled
call. Each service row contains the sequence number, entry and exit
ticks, and for wait the pre-receive stamp last, in hexadecimal. Client
rows use decimal ticks in plain then traced order. Physical order
alternates by generation. The eight-word protocol, capabilities and
shared page layout are unchanged. This diagnostic exposes timing on the
trusted lab console and changes execution. Use it only in private QEMU.
None of these patches is enabled in the shipped OS.

The [reader](../../../../xtask/src/qualification/trace_service_clock.rs)
matches the loader and image, verifies the normal pressure schedule,
authority and serial outcomes, and checks the reported costs. It binds
every service interval to its caller and checks chronological order,
including room for both batches. It challenges swapped and stale stamps,
corrupt framing, overflow, late records and mismatched image profiles.
A regression runs on wait-1 in the regular Rust suite. Image hashes and
diagnostic markers independently exclude these logs from the ordinary
cost verdict. A malicious launcher could falsify both.

For the delivery_plus_reply_vs_full_plain field, replay sums those two
intervals per traced call and ranks the sums against full plain calls.
This optimistic arithmetic comparison retains 7.00% rate loss on edges-1
and 1,287.79% p99 increase on wait-3. It cannot predict how removing
work would affect scheduling. All nine diagnostic boots passed the
protocol and deadline checks. Maximum direct-through-drain time was
31,268,752 ticks (500.30 ms). No cost qualification, hardware result
or 30-boot promotion follows.

## Reproduce

From the stock tree with a populated Cargo cache, run the new replay
and the [22 previous suites](targets.txt). See [their output](archive.gz).
The [full Rust suite](rust-final.gz) includes the new regression.
A [clean index export](clean.gz) without the SDK or Git metadata
passed the regression and reproduced all nine JSON rows byte for byte.
A [formatting failure](host-final.gz) in the host gate was corrected
using rustfmt before the [rerun](host-rerun.gz).

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
proof=docs/qualification/dec28/trace-service-clock
make GUEST_OS=none qualification-trace-service-clock-replay
make GUEST_OS=none $(cat "$proof/targets.txt")
cargo test --locked --offline -p xtask
make test-host
```

For fresh captures, use the [Arm prerequisites](../../runbook.md),
MICROKIT_SDK from versions, a private initialized checkout and the
same build path throughout. Each patch applies separately to stock.
Run on one emulated Cortex-A57 under TCG. The host mask below is local
to this shared machine. Some host checks ran concurrently on other cores.

```sh
set -eu
out=$(mktemp -d)
for group in clock edges wait
do
    gzip -dc "$proof/$group.patch.gz" > "$out/patch"
    git apply "$out/patch"
    for n in 1 2 3
    do
        name="$out/$group-$n"
        rc=0
        timeout -k 15 580 taskset -c 8,10,12,14 make -j4 test-trace-paired \
            QEMU_TEST_TIMEOUT=300 > "$name.log" 2>&1 || rc=$?
        echo "$rc" > "$name.rc"
        gzip -c "$name.log" > "$name.log.gz"
        sha256sum _build/qemu_virt_aarch64/agentos.img > "$name.sha256"
    done
    git apply -R "$out/patch"
done
```

# Matching Buildroot gateway replies before withdrawal

[Issue 603](https://github.com/jordanhubbard/agentos/issues/603) ·
[Criteria](criteria.txt) · [Run inputs](run-inputs.txt) ·
[Trust model](../../../TCB.md#remote-resources-during-arm-migration)

## Loss boundary

Two prior guest boots lost all three gateway pings. In the
[ordinary run](../../dec27/live-pair-settlement/ordinary-first/guest/)
and [peer interruption run](../../dec27/live-peer-contact/peer-network-first/guest/)
the VMM consumed TX, net_virt reported driver acceptance and net_pd
reported host TX completion. Neither serial log showed host RX or
delivery by net_virt. Both publication relays received a zero frame
length, which refuses forwarding. These observations bound the
failure to the publication path. They cannot identify a particular
packet at every queue or the exact instant of authority expiry.
[Post-election admission](../../dec27/live-election-contact/) now
requires current authority before starting a guest. The old controls
also passed, so no improvement in failure rate has been established.

## Change

The [relay](../../../../xtask/src/qualification/handoff/lanes.rs)
used to count the first echo in each direction independently. An
unrelated reply from the gateway could supply the inbound diagnostic.
The relay now keeps three request slots under the existing publication
lock on the source stream. Only unchanged service replies for the
fixed IPv4 endpoints, direction and ICMP type qualify. The parser
rejects fragments and truncated datagrams. A reply must match an
observed identifier and sequence. Only successful writes generate
markers. Packet forwarding remains subject to the existing service
decision even when a frame is irrelevant to the probe.

The [controller](../../../../xtask/src/qualification/quorum/remote/resources/live.rs)
requires a single console probe for agentos-net-roundtrip, completion
and both relay markers before requesting withdrawal. The Buildroot
probe still sends three pings and uses the exit status of ping. One
matched reply is sufficient for the relay check. This does not measure
all three deliveries. Neither the relay nor this test verifies ICMP
checksums, authenticates echo contents or exports packet payloads.
The Linux host, console and transcript files remain trusted.

[Initial compilation](compile-failure.gz) failed at a redundant mutable
borrow. After correction the [focused tests](initial-tests.gz) passed
before the fresh runs. Earlier direction-only records retain their old
meaning. They cannot establish matching.

## Three new transfers

One Linux host ran two emulated Arm boards, one active Buildroot
workload, seven management VMs and separate loopback quorums using
the [block reservation experiment](../receiver-block2/). Each trial
used a fresh deployment. All six controller and guest runner digests
matched. The relay matched a reply and the guest reached the original
console verdict in each boot. Both source contacts retained epoch one.
All six guardians reported scratch removed and no remaining children.

| Withdrawal order | Console proof ms | Stop through dispatch upper bound s | Application gap s | Transfer s |
|---|---:|---:|---:|---:|
| Storage first | 2947 | 2.516377 | 4.960500 | 22.967672 |
| Network first | 3979 | 2.739664 | 4.803363 | 21.941108 |
| Storage first | 2948 | 2.737315 | 4.462697 | 23.821997 |

[Replay](replay.gz) passed functional checks, callback timing and retry
coverage. The [three results](series.json) include atomic disk readback,
clock and network evidence. The smallest margin below five seconds was
39.5 ms. These are lab measurements with a supported reservation
profile. They give no production latency guarantee, hardware isolation
result or cross-architecture migration claim.

## Reproduction

Use the [dependencies](../../dec27/source-block50/#reproduce),
four-board SDK and topology from the block experiment. For relocated
nbdkit headers use C_INCLUDE_PATH pointing to the unpacked usr/include
and set NBD_FILE_PLUGIN and NBD_DELAY_FILTER to the packaged shared
objects. Use private local scratch, no unrelated AOS overrides, and
run trials sequentially. Guest inputs were already cached here.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_RECEIVER_CPU=1 AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
export AOS_FP_SOURCE_PERIOD=live-100-share45 AOS_LIVE_PERIOD=seven-net20-guest56-blk2
cargo xtask fetch-guest --profile buildroot.toml
for first in storage network storage
do
    AOS_FENCE_FIRST="$first" timeout -k 25 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
```

The final tree adds offline checks for the original denials and the
relay transcript after the three trials. The running controller and
relay logic are unchanged since those trials. The [archive](receipts.tar.gz)
retains the gateway lines of transfer.log, scheduler, IPC and resume
excerpts, network diagnostics and hashes of the original serial files.
It omits commands and process status rows from the outer event logs.
The remaining data supports replay under the trusted recording
assumption. These excerpts cannot independently establish completeness.

```sh
d=$(mktemp -d)
tar xzf docs/qualification/dec28/relay-match/receipts.tar.gz -C "$d"
p="$d/proof"
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
```

[Fresh extraction](from-archive.gz) reproduced series.json after jq
formatting. On independent copies of t2, remove transfer.log, remove
the matched suffix, duplicate the inbound line, replace proof_ms with
NaN, append the publication refusal or change the source-echo matched
field to false. All [six alterations](refusals.txt) failed before a
series report. The previous [candidate](replay-candidate.gz) still
passed and its [control](replay-control.gz) still missed its deadline.
No timing threshold was changed.

[Host tests](host.gz), [Rust](tests.gz) with 682 passes and 69 ignored,
formatting and [policy](policy.gz) passed. Use the pinned SDL consumer
from the [join experiment](../../dec26/cm5-join/).

    cargo fmt -p xtask -- --check
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check

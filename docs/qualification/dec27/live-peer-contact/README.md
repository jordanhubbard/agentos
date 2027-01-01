# Peer contact after live migration

[Issue 563](https://github.com/jordanhubbard/agentos/issues/563) ·
[Criteria](criteria.txt) · [Versions](versions.txt) · [Trust assumptions](../../../TCB.md)

## What changed

[Paired readiness](../live-pair-settlement/) left a window in which the
first service could confirm locally and survive voter loss alone. In
this single-host QEMU lab, the [controller](../../../../xtask/src/qualification/quorum/remote/resources/settlement.rs)
now starts two pinned SSH sessions with their input and output connected
by private pipes after both preparations. No polling by the supervisor
is needed. The [resource helpers](../../../../tools/management/custody.c)
exchange fresh challenges and query their respective daemons after
receiving each challenge. Only matching responses from opposite roles,
bound to the management run and port, with both sides locally settled
at effective epoch two, can refresh peer contact.

Each daemon retains its own carrier and management echo checks.
While voter contact is fresh, loss of peer contact alone does not
revoke an existing owner. Once voter contact expires, continued
service requires a peer exchange begun less than two seconds ago.
The next authority check after both expire latches denial. A late
pulse cannot clear it. A rebooted replacement remains inhibited.
SSH endpoints, the host splicing the streams and both guest root
environments are trusted. The two-second limit uses each VM's
CLOCK_BOOTTIME. Suspension, asymmetric delivery, clock drift and
in-flight operations preclude an instantaneous shared cutoff.
A peer reply provides no independent proof of durable ownership.

## Observations

The controller withheld the second confirmation in both orders.
It killed the arbiter and read back both preparations at revision
16, then killed both remaining etcd voters. With the supervisor
stopped, a separate process waited three seconds and saw the public
port close without data. Both services then reported effective epoch
zero with management echo still fresh. Counters stayed fixed across
late preparation, confirmation and Beta data probes. Both grants
remain unresolved. Restore quorum, inspect both resource histories,
verify disk and publication state and obtain independent fencing
before admitting a replacement.

| Fault | Final storage/network next | Application µs | Final stop upper bound µs |
|---|---|---:|---:|
| [Storage confirmed alone](confirm-storage/events.jsonl) | 635/635 | 4253696 | 2299134 |
| [Network confirmed alone](confirm-network/events.jsonl) | 665/665 | 4967491 | 2708042 |
| [Peer transport cut](peer-network/events.jsonl) | 621/621 | 5285632 | 2519018 |

In the third trial both services confirmed. More than 2.5 seconds
after the last voter was killed, both reported fresh peer contact.
An independent observer saw sequence 607 through 613 while the
supervisor was stopped. The harness then killed just the network
peer SSH process. A second supervisor pause ended with no publication
at the three-second observation. Beta access failed, both services
refused late confirmation and preparation, and the old source was
still running. The guest disk digest, journal seal, exclusive disk
and port checks passed. Equal sampled counters do not establish
atomicity. The three-second observation includes a deliberate delay
and cannot locate the exact instant of inhibition.

The [first peer trial](peer-network-first/guest/result.json) failed
before cut. The [serial log](peer-network-first/guest/source.serial.gz)
shows host transmit completion but no first received frame in net_pd.
The guest lost three gateway pings. The unchanged repeat above passed
the fault assertions and missed the [application target](https://github.com/jordanhubbard/agentos/issues/556).
[Issue 603](https://github.com/jordanhubbard/agentos/issues/603) tracks localization.

## Reproduction

Use [the lab dependencies](../../dec26/grant-retirement/#reproduce)
on an isolated Linux host with private scratch space. Begin without
other live overrides. The recorded trials reused cached guest inputs.
Populate them with `cargo xtask fetch-guest --profile buildroot.toml`
on a new host.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_LIVE_PERIOD=seven-net20-guest36 AOS_RESERVED_EVENTS=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_LIVE_BACKOFF=drain
export AOS_LIVE_HOLD=1 AOS_RECEIVER_CPU=1
for first in storage network
do
  AOS_RESOURCE_INTERRUPT=confirm AOS_FENCE_FIRST="$first" timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
done
AOS_RESOURCE_INTERRUPT=peer AOS_FENCE_FIRST=network timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_RESOURCE_INTERRUPT=settle AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
AOS_FENCE_FIRST=storage timeout -k 20 1050 taskset -c 0-15 make qualification-live-fence BUILD_TMP_DIR="$(mktemp -d)"
```

## Regressions and failures

The [ordinary transfer](ordinary/result.json) failed its deadline.
Dispatch took 5152 ms, the final stop upper bound was 3160564 µs
and the application took 6903527 µs. Functional guest replay passed.
After voter loss and management supervisor suspension the independent
observer recorded 868 through 874. This is a failed timing trial.

The [single-preparation regression](settle-storage/events.jsonl)
passed with both resources inhibited at 635. The application took
4184649 µs. Its [first attempt](settle-storage-first/guest/result.json)
also lost all three pings. Both first-attempt transfer logs show
`publication source: refused or malformed Ethernet frame (0)` during
the console probe. Both network quorum logs show a leader change
and watch expiry. A zero reply is an explicit refusal in
[the publication service](../../../../tools/management/guest_io.h).
The host receive log alone cannot identify the cause. These runs
do not timestamp the exact local authority transition.

All seven attempts shared the same runner and fourteen identical
before and after resource manifests. All fourteen guardians removed
scratch and recorded zero remaining children. Guest and management
instances have separate IDs. Event extracts retain phases, actions,
transactions and principals. Text diagnostics omit trailing whitespace.
The final version hash covers test-only changes after the live runs.
This evidence is limited to the isolated single-host QEMU lab.

[Offline xtask tests](all.log.gz) passed 658 with 59 ignored.
Run `cargo test --locked --offline -p xtask --lib replay_peer_contact`
for both fault orders, the peer cut, the earlier partial preparation
and ordinary migration. Negative cases remove or reorder messages,
change readiness versions and restore authority after expiry.
[make test-host](host.log.gz), [make GUEST_OS=none policy-check](policy.log.gz)
and `cargo fmt -p xtask -- --check` passed.

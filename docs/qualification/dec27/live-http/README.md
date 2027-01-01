# Application receipts during fenced Buildroot transfer

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Versions and controller digests](versions.txt)

All three [fresh transfers](series.json) passed functional replay and
missed the five-second deadline. The [guardian](result.json) removed
scratch and reported zero remaining children. The receiving guest
returned the expected download digest over a second TCP connection
after completing the split download. Both clock sample sets in each
trial recorded zero backward steps. The longest recorded disk gap
was 5.272303803 s. These observations cover one Linux host running
seven KVM management VMs and two Arm virt-10.2 TCG boards. They do
not bound physical downtime or establish a performance improvement.

Times in microseconds. Application and submission start at cut-loop
entry. Final stop is an overlapping upper bound through dispatch.

| First withdrawal | Final stop | Submit | Submit to FIN | FIN to SYN | SYN to request | Application |
|---|---:|---:|---:|---:|---:|---:|
| Storage | 2568027 | 4024782 | 315898 | 575901 | 187104 | 5103685 |
| Network | 2859090 | 4588225 | 376896 | 1022685 | 219195 | 6207001 |
| Storage | 2857054 | 4174736 | 628711 | 915716 | 182900 | 5902063 |

## What the controller checks

The previous receipt check admitted a correct digest followed by an
incomplete HTTP version. The [shared reader](../../../../xtask/src/qualification/handoff/download.rs)
now reads up to 4096 bytes in chunks under one deadline, captures
the arrival time of the final read and validates before answering.
The existing 12-second receipt read timeout remains distinct from the
five-second qualification limit. The initial download, gateway relay,
FP package and recovery fetch use the same parser with their own limits.

This private BusyBox wget protocol accepts a single bodyless GET
with an exact path and HTTP/1.0 or 1.1. Host must match the expected
service when present and is mandatory for 1.1. Body framing, folded
headers and extra requests in the same buffer fail. Later bytes on
the socket do not start another transaction. The stream still depends
on trusted lab forwarding. A digest request alone cannot authenticate
a guest. The independent clock, storage, TCP and ownership checks remain
necessary.

## Reproduction

Use the [live lab setup](../live-release/#reproduction) with the dev
runner only, the same 512 MiB guest, held write, 8 and 10 pins, serial
log and seven-net20-guest36 schedule. [Make](series.log.gz) exited 2.
The Rust suite and archive checks ran during initial setup on this
shared host. The six recorded runner digests match. The [receipts](receipts.tar.gz)
omit resource command and step status rows, retaining guest events and
the initial download request. In a fresh shell from repository root
the [offline replay](offline.gz) also exits 2 after reproducing
series.json byte for byte.

```sh
d=$(mktemp -d)
tar xzf docs/qualification/dec27/live-http/receipts.tar.gz -C "$d"
p="$d/proof"
FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
```

* [Focused socket tests](download.gz) via cargo test --locked --offline -p xtask --lib download
* [Rust tests](rust.gz) via cargo test --locked --offline -p xtask
* [Host tests](host.gz) via make test-host
* [Policy](policy.gz) via make GUEST_OS=none policy-check
* [22 previous reports](replays.txt) reproduced using the [archive procedure](../live-bounds/). All retained the deadline failure.

## Separate cold restart

Follow the [retained disk procedure](../../volume.md#produce-generation-one)
with a fresh private root and the writing takeover. The [supervisor](supervisor.json)
passed after controller loss. With its manifest digest as AOS_VOLUME_PIN,
the [new volume process](volume.json) cold booted Buildroot, verified
generation one, fetched a [fresh request](replacement.http.gz) on port
80 and published generation two. Its parent digest and instance match
the supervisor receipt. Both guardians reported no remaining children
and removed scratch. The unencrypted local volume stays outside Git.
This tests a new socket after recovery. It provides no continuity or
five-second guarantee for a crashed system.

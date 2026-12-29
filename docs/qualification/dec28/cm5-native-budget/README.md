# CPU accounting across Ethernet tile replacements

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) remains open.
Six separate AArch64 virt machines in QEMU ran native seL4 child PDs.
The host ran the coordinator and gateways. No physical CM5, GPU, guest OS
or production service was exercised. See [criteria](criteria.txt) and
[tool versions and base commit](versions).

## Why retain a context

A fresh context on each spawn let a trusted parent give each replacement
another initial CPU budget. The authenticated normal workload produced
the correct 144 results even when 72 of 168 cumulative observations
exceeded the intended shared allowance. Root now withholds SchedControl
from the profile 14 parent. The parent serializes children on a single
preconfigured context outside the revoked allocation pool. Completion
calls Yield to avoid burning time before suspension. The limit does not
depend on cooperation.

Each board measures from its first probe. It reads seL4 consumption after
detaching each child, verifies that a second read returns zero and checks
the sum against 10,000 us plus elapsed counter ticks divided by 6,250.
An overrun suppresses success. A failed probe stops startup. A failed
linked tile takes the terminal failure path after cleanup.
The trusted collector checks ordering, positive charges and coverage of
all probes, completions and terminal failures. Counts are in whole us.
This is a prefix check at teardown, with rounding and a 62.5 MHz guest
clock. It cannot establish a sliding-window bound, account for the
parent or services, or preserve history across a board restart.
An operator with serial access can read or alter this evidence.

## Observations

| Run | Teardowns | Sum of child us | Prefixes over allowance | Coordinator exit ms |
|---|---:|---:|---:|---:|
| fresh context with instrumentation | 168 | 1689990 | 72 | 35477 |
| pilot with retained context and park | 168 | 1466861 | 0 | 56895 |
| yield after completion | 168 | 68962 | 0 | 44494 |
| short period with yield | 168 | 144686 | 0 | 55787 |
| final control | 168 | 86715 | 0 | 52335 |
| final stall | 169 | 90533 | 0 | 48418 |

Each row covers six boards, including four probes per board. The short
trial also met 1,000 us plus 1% with a 100 ms period. Its single sample
showed no speed advantage, so the existing 10 ms per second setting
remains. Host contention and differing CPU affinity confound timing.
These are individual observations. The final stall on board 2 reached
125239272 ticks before the reap record. All 144 tiles were credited
after 145 executions and one retry. The unsigned Ethernet board-loss
run also credited 144 with one retry.

The first quorum launch failed with ENOENT before workload execution
(see confirm.gz). With etcd and etcdctl 3.5.16 explicitly on PATH,
the [restart](restart.log) killed the coordinator at map 5, reaped six
boards and workers, rejected early access and reuse, and completed
36 more tiles from 108 saved. This exercises checkpoint recovery of
pure work. It does not transfer a live scheduling context or a VM.

## Reproduction

Use the SDK in versions, TMPDIR=/var/tmp, and the repository's CM5
test prerequisites. Allocate a new lab per invocation. The archived
trial patches each apply independently to the base commit in versions.
Run the normal mode only for those four historical comparisons.

```sh
make GUEST_OS=none qualification-cm5-native-budget-replay
make GUEST_OS=none qualification-cm5-native-auth cm5_native_modes=normal CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-tile-timeout CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-native-ethernet CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12 CM5_LAB="$(mktemp -d)"
```

The replay verifies the original signed job with the historical reader,
renames only the fresh-sc serial prefix in a temporary copy, and requires
a cumulative rejection. It checks the retained trials and both final
captures, then rejects six alterations to board 2. This tests the reader.
The parent overrun branch was not forced on a live board.
The archive contains public keys, captures, logs, results and build
hashes. For each directory in links.tar.gz with board logs, sum the
third field of fresh-sc or tile-sc rows, resetting the running sum per
file, and compare at each row with 10000 plus field four divided by 6250.

## Regression results

All of the following returned zero. The matching .gz files preserve
command output and .rc files preserve exit status. Live CM5 tests used
separate temporary lab directories and GUEST_OS=none.

- host — make test-host, including 642 focused xtask passes and 92 ignored.
- gate — make -k gate, 47 board PASS lines including two-guest VNET.
- auth — qualification-cm5-native-auth, all five scenarios. The lost
  acknowledgment produced 145 executions for 144 credited results.
- responses — qualification-cm5-tile-responses, five control/fault pairs.
  Early completion, address, both patterns and stale generation each
  required one retry. Use make -j1 for sequential pairs.
- history — qualification-cm5-tile-timeout-replay,
  qualification-cm5-tile-retry-replay and qualification-cm5-tile-responses-replay.
- replay, timeout, net and restart — the budget replay, deadline,
  unsigned Ethernet and quorum commands above.

# Binding lab UART connections to QEMU children

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) remains
open. This is a Linux launcher test with six local QEMU Arm virt machines
and authenticated Ethernet. See the [criteria](criteria.txt), [base](base)
and [versions](versions). The seL4 image and on-wire formats are unchanged.

## What failed

After all probes passed, exchanging the Unix socket names for slots 2
and 3 caused the old launcher to send the slot 2 bootstrap to QEMU 3.
The original run failed waiting for board 2. Boards 0, 1 and 3 logged
READY. The public record for slot 2 already existed. No job started.
This was a local fault injection in a disposable lab, not evidence of
access by an external party.

## Changes and limits

The launcher opens all six connections before generating the first
pair of link keys. It checks the Linux SO_PEERCRED PID and UID against
the unreaped child PID for that slot and the launcher's effective UID.
Delivery uses the checked descriptors. The public record now follows
READY and the private seed log check. A failed send clears the local
key structure. Exit cleanup clears the gateway key array and stops
the cohort. Forked children clear their copy before executing another
program. This does not guarantee erasure of every copy in memory.

The launcher trusts the host, lab paths, PID namespace, QEMU processes,
serial evidence and board binaries. The check identifies a local
listener. It does not authenticate a physical UART or protect against
a compromised emulator. Board loss during distribution can leave
already issued keys in the earlier QEMU instances until destruction.
No retry reuses those instances. The test does not change TLS grant
semantics, prove device isolation or qualify physical boards.

## Reproduction

Use the repository's authenticated CM5 lab prerequisites. Choose a fresh
directory. Fault builds deliberately exchange or unlink socket names
inside the launcher's private temporary directory and kill a test child.

```sh
export TMPDIR=/var/tmp
lab=$(mktemp -d)
make -j6 GUEST_OS=none qualification-cm5-uart-identity CM5_LAB="$lab"
make GUEST_OS=none qualification-cm5-uart-identity-replay
make GUEST_OS=none qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-quorum-confirm CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12 CM5_LAB="$(mktemp -d)"
make test-host
```

For a comparison using exactly the same loader and OS image, set IMG
to the absolute path of the control image directory. In a disposable
checkout at the base commit, apply baseline.patch from this directory.
The following baseline command is expected to fail.

```sh
make GUEST_OS=none test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 \
  CM5_NATIVE_BOARD="$IMG" cm5_native_modes=normal CC="cc -DCM5_UART_FAULT=1" CM5_LAB="$(mktemp -d)"
```

On the updated checkout, run the paired cases against the same files.

```sh
make GUEST_OS=none test-cm5-uart-identity CM5_NATIVE_BOARD="$IMG" CM5_LAB="$(mktemp -d)"
```

## Results and evidence

The archived comparison uses the identical loader and image in all
five directories. Each images.sha256 records the file hashes. The
top-level result.json inside a negative case describes the aborted
workload. Its sibling abort.json reports the outcome of the negative
test. Each such case returned an error for the expected reason and
waitpid confirmed reaping all six QEMU children. No coordinator or
workers started, and the six Ethernet captures had no frames.

| Case | Injection | Observation |
|---|---|---|
| baseline | Exchange 2 and 3 before connect | Wrong board reached READY, launch timed out waiting for 2 |
| 1 | Same exchange | Peer PID mismatch before any link provisioning |
| 2 | Unlink listener 2 | Connect failed before provisioning |
| 3 | Kill board 2 after boards 0 and 1 acknowledged delivery | Send failed, only 0 and 1 reached READY |
| 4 | Exchange 2 and 3 after all connections checked | 144 verified tiles in 144 executions, 66232 ms to coordinator exit |

The four public keys in case 3 and twelve in case 4 were all distinct.
Case 4 checks that swapping paths cannot redirect an established
connection. It cannot detect a malicious listener passing its own
descriptor to another process.

- baseline.gz and matched.gz correspond to the archive. The separate
  identity.gz run built a new profile 14 image and exercised all four
  cases. final.gz repeats them on that build with the key comparison.
  normal.gz records the preliminary control.
- replay.gz verifies the archived capture contents, validates the
  signed job, and rejects the baseline, a spurious worker log, extra
  packet data, missing READY and a copied key. Only live runs check
  peer credentials and child reaping.
- recheck.gz records make test-host with 642 focused xtask tests
  passed and 92 ignored. history.gz covers the earlier budget refusal,
  accounting, response, timeout and retry replays. quorum.gz and
  restart.gz cover the etcd 3.5.16 restart with 108 saved and 36
  resumed tiles. The unchanged OS tree has the earlier
  [gate evidence](../cm5-native-budget/gate.gz). This change is
  confined to the host lab and its tests.
- auth.gz records all five authenticated Ethernet cases. Normal,
  loss, unacked, requests and padding each credited 144 tiles.

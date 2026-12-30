# Read back a fenced checkpoint after losing its receipt

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Operator commands](../../../../tools/cm5-pool/README.md#deliver-a-fenced-checkpoint-over-ssh) ·
[Receiver](../../../../xtask/src/bin/agentos-checkpoint.rs) ·
[SSH lab](../../../../xtask/src/qualification/quorum/cm5/ssh.rs)

## Decision and limits

An import can publish the new directory before the caller obtains the
receipt. Blind retransmission encounters the no-replace guard. The
receiver now also accepts exactly `cm5-verify-v1` with immediate EOF.
The same OpenSSH key and pinned server configuration apply. The remote
request cannot choose any argument. The receiver exclusively locks the
directory, reconstructs its canonical export and checks the digest.
Only success emits `cm5-verified-v1 JOB SHA256`. The checker never creates
or repairs the checkpoint. Missing, locked or inconsistent state returns
a generic failure. See the [trust assumptions](../../../TCB.md).

Keep both sides fenced. A successful match establishes current content.
The lock ends after export. The check cannot attest a particular writer,
a completed parent sync, continued immutability or authority to execute.
Independent policy checks and a fresh grant still precede execution.

## Reproduction

Use the [SSH prerequisites](../cm5-ssh/) and mixed Linux and native
toolchains described there. Use private fresh directories. Both live
scenarios use the same fixture job in one Linux network namespace.
Run them sequentially, even across separate checkouts.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
make GUEST_OS=none qualification-cm5-ssh-replay qualification-cm5-native-ssh-replay
cargo test --locked --offline -p xtask --bin agentos-checkpoint
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
timeout -k 10 650 taskset -c 0-7,16-23 make -j6 GUEST_OS=none qualification-cm5-native-ssh \
    CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=6 CM5_RESTART_AFTER=23
timeout -k 10 850 taskset -c 0-7,16-23 make GUEST_OS=none qualification-cm5-fleet-ssh \
    CM5_LAB="$(mktemp -d)"
```

## Evidence

The [loopback SSH lab](ssh.gz) discarded client stdout on a successful
59,788-byte import. The client retained exit status. This tests a missing
receipt at the caller, without claiming a TCP outage. A new connection
verified the checkpoint. Missing destination, nonempty input, extra
command text, extra file and a flipped byte in a same-size tile all
failed without a receipt. The tile stayed corrupted until the lab
restored it. The next query succeeded. Wrong host, key and command,
truncation, bad digest, profile mismatch and overwrite still failed.
Each successful normal transfer now requires a second authenticated
connection and an exact verification receipt. Both previously archived
native round trips were replayed.

The [live native run](native.gz) used six emulated seL4 Arm boards
per epoch, Linux gateways and three local mTLS etcd voters.
[Two transfers](native-quorum.txt) each checked 59,788 bytes on the
way to tmpfs and back. The [replacement](native-resume.txt) restored
23 tiles in map six, dispatched the last tile, verified all 2,303
points with sum 283081 and confirmed all six workers. See the
[image hashes](board.sha256). All hosts and credentials were local.
Physical CM5s, VideoCore and DMA isolation remain unqualified.

The [sequential Linux rerun](sequential.gz) used three q35 x86 KVM
guests and three Arm virt TCG guests per epoch. Each run restored
36 tiles and verified 196,608 pixels per stage on CPU and software
Vulkan. From observed crash to replacement coordinator exit, including
refusals and guest boots, [v3](transfer-quorum.txt) took 9,090 ms and
[v4](confirm-quorum.txt) took 22,706 ms. See the [v3 output](transfer-resume.txt)
and [v4 confirmations](confirm-resume.txt). These single observations
measure stopped job recovery. No VM state moved.

## Failures retained

- The [first clean build](before.gz) required a locally ignored lockfile.
  The checkpoint target now uses the existing lock when present and
  permits Cargo to create one when absent. A [new export](clean.gz)
  passed offline with the same generated lock as the working tree.
- An [intermediate build](baseline.gz) compiled a test that incorrectly
  used a text helper for a binary export. Switching to raw process output
  fixed the [readback test](readback.gz).
- The [first fleet launch](fleet.gz) lacked the Arm kernel. Staging the
  pinned Ubuntu kernel passed the build digest check. The [next run](mixed.gz)
  passed v3. The overlapping v4 run [stopped](conflict-quorum.txt)
  before its crash point with [job already active](conflict.txt).
  The [namespace claim](../../../../tools/cm5-pool/checkpoint.c) remained
  enforced. The sequential rerun used fresh directories.
- [Unit tests](unit.gz) passed all four cases. The [host suite](host.gz)
  passed including 657 xtask tests with 135 ignored. This change covers
  the Linux receiver and test harness. No seL4 image code changed.

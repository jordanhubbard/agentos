# Operator process loss during journal publication

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Parent](base) · [Host and inputs](versions) ·
[Operator instructions](../../runbook.md#ssh-during-installation-and-after-boot)

A named temporary file from an interrupted writer can block discovery
of every job when the operator loses request IDs. The offline reader
deliberately refuses unexpected filenames. Skipping them would hide
other damage. The [writer](../../../../xtask/src/bin/place/journal.rs)
now creates an unnamed inode under the held directory, writes the
unchanged envelope and syncs it. A single linkat through the open file
descriptor publishes the final name without replacement. Directory
sync still precedes return. A process that dies before the link leaves
no entry. A process that dies after it may leave the entire record.

The [baseline](before.gz) ran the new test against the parent writer.
A separate test process limited its file size to 17 bytes and restored
the default SIGXFSZ action. The parent required that signal, then the
inventory failed request-ID validation after the interrupted intent.
The baseline stopped there. The [corrected run](unit.gz) and [separate
mount check](mount.gz) each verified process death during both intent
and completion writes. The complete inventory matched the prior array
after each death. An older PC result stayed readable. The interrupted
completion remained reserved and unconfirmed until the test supplied
the known result. All ten placement tests passed.

The writer now requires Linux O_TMPFILE and linking through procfs on
the same filesystem. Test private scratch on the operator mount first.
Existing records remain readable. Unsupported storage causes an error.
An error after submission still requires reconciliation. Treat an old
stray file as evidence and preserve it. The change does not recover a
previously damaged directory, guarantee power-loss durability or fence
a target.

## Reproduce

Use the [installed pair prerequisites](../manager-inventory/) including
the compact inputs, KVM and isolated loopback SSH. Keep the raw lab
private. These commands use disposable QEMU disks.

```sh
set -eu
umask 077
ulimit -c 0
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
unset AOS_PC99_DISPLAY
out=$(mktemp -d)
mkdir "$out/scratch"
TMPDIR="$out/scratch" make GUEST_OS=none test-management-place
MGMT_RESULT="$out/recovery" timeout -k 15 800 taskset -c 0-7 make GUEST_OS=none qualification-management-history
export MGMT_JOURNAL="$out/recovery/journal"
unset MGMT_POOL MGMT_MANAGER MGMT_REQUEST
make -s GUEST_OS=none management-journal-list >"$out/list.json"
jq -S . "$out/list.json" >"$out/sorted"
jq -S . "$out/recovery/inventory.json" | cmp - "$out/sorted"
make GUEST_OS=none qualification-management-pc-replay
cargo test --locked --offline -p xtask --test management
taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$out/host"
```

## Installed pair

The [live run](live.gz) took 111.54 seconds. The [installation record](recovery/result.json)
identifies PC99 and Arm virt images. Both SSH submissions lost their
stdout to /dev/full and refused duplicates. Both Linux managers were
killed after live reconciliation. After scratch removal the independent
[list command](list.json) matched the [offline inventory](recovery/inventory.json)
after sorting object keys. PC recorded 32 calls and Arm progressed
from 627 to 10530. Both refused submissions remained unconfirmed.
This run exercised normal journal publication under output failure.
The interrupted file writes were separate host tests.

The [replay](replay.gz) checked 14 pairs, including rejection of orphan,
symlink, swapped receipt and damaged digest for the journaled pairs.
The [management suite](management.gz) passed 12 with seven ignored.
The live scenario above was run separately. The [host suite](host.gz)
passed with 713 focused tests and 194 ignored. Only offline replay,
documentation and evidence changed after live launch. No target OS
changes, new OS gate, Pi firmware boot or physical installation.

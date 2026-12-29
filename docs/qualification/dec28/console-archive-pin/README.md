# Keep private console frames in the original directory

[Issue 730](https://github.com/jordanhubbard/agentos/issues/730) ·
[Criteria](criteria.txt) · [Base commit](base) · [Trust model](../../../TCB.md#dedicated-management-guest)

## Reproduce

Use Linux with procfs, KVM, QEMU, offline Cargo dependencies and the
[management dependencies](../../dec21/management/). Set MGMT_DEPS
to those dependencies, MGMT_WRITER to the uncompressed compact install.img
and MGMT_ARM to the directory containing port.raw and port-boot.bin from
the [paired diagnostic build](../media-refresh/). Use only disposable
lab files and loopback SSH. Keep all generated keys and raw captures private.

    umask 077
    work=$(mktemp -d)
    export MGMT_PROFILE=compact TMPDIR=/var/tmp
    cargo test --locked --offline -p xtask --bin agentos-console --test management
    make test-host BUILD_TMP_DIR="$work/tmp-host"
    make GUEST_OS=none policy-check
    MGMT_RESULT="$work/results" timeout -k 10 710 taskset -c 12-15 make GUEST_OS=none qualification-management

Choose available host CPUs for taskset. The live run explicitly runs the
two ignored management tests. For the original failure apply only
`gzip -dc test.patch.gz | git apply` in a separate checkout of the base
using an absolute path to the patch. With the same environment run

    cargo test --locked --offline -p xtask --test management management_reenrollment -- --ignored --exact --nocapture

## Evidence

The [original watcher](baseline.gz) exited successfully after sending
a frame into a replacement symlink target. The regression test failed
with exit 101. With the fix the [live watcher](live.gz) refused both
symlink and direct directory replacement after sample 000. Each time
the original frame remained intact and resuming returned exactly the
outstanding byte. Existing tests also checked loss reporting after
rotation, missing host pins, credential replacement and replay denial.

The [filesystem test](units.gz) renames the directory after staging and
the last prepublication check. The write finishes in the original directory
and the command reports failure. It also checks no overwrite of files
or symlinks, single-component names and private permissions. See
[host tests](host.gz) and [policy](policy.gz). Matching rc files give
exit status. The [release verification](verify.gz) is an independent
check of the existing v0.9.0 assets. That release predates this fix.

## Recovery and limits

Follow the [watch procedure](../../dec27/management-watch/). After a
rename verify ownership and location independently, inspect the original
numbered files even if stdout has no matching row, then use MGMT_PREVIOUS
with the last trusted complete frame and a fresh destination. If identity
is uncertain, start a new capture without a cursor and record the gap.
The check can miss a temporary swap restored between checks. All writes
still use the open directory. The operator must control the path through
initial admission and prevent reads or tampering by other local processes.
No new seL4, physical UART, HP, Pi firmware or persistence claim follows.

## Four-role campaign

The [first run](first.gz) on CPUs 16–23 passed the archive and
reenrollment tests. ARM runtime [progress](first-node.jsonl) increased
from 1,018 to 4,052 with 500 ms between probes. This missed the required
4,096 and stopped the campaign before PC99. See the
[earlier timing issue](../../dec24/remote-fence/). The repeat uses CPUs
12–15 with the same assertions and timing. Host CPU affinity does not
establish a cause or a sustained performance bound.

The [repeat](result.json) passed both live tests in 127.26 s.
[Worker counters](node.jsonl) advanced from 1,871 to 6,543 and
stayed at 8,075 after stop. All [four roles](roles.json) exercised
administrative SSH, refusal of other keys, incorrect host pins,
reverse forwarding and replay, console watch and resume. Identity
strings and ports are omitted. See [tools and inputs](versions).

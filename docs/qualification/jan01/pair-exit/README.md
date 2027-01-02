# Exit records and saved boot publication

[Criteria](criteria.txt) · [Recovery reader](../../../../xtask/tests/management/saved.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

A successful Arm restart cannot coexist with a target.exit record. The
old success check used try_exists, which follows a link and reports false
when its destination is missing. It also followed the restart directory.
This could permit completing a pending publication or authorizing another
boot despite contradictory evidence. The [regression](red.gz) ran on
3330b2fcf with only the new test added and failed at the dangling marker.

Check directory entries without following their final links, including
verified.json and both SSH session flags. Reject a present restart path
unless it is a private directory owned by the caller. Refuse any exit
entry on success before staging, when finishing and when reading history.
Fenced results still need their exact separate receipt. Older archived
successes may omit the restart directory. Formats are unchanged.

The pair directory and host account must be trusted and writers must
cooperate with the pair lock. Separate filesystem lookups cannot exclude
concurrent replacement by the owner. Absent records do not prove process
liveness. There is no new power-loss or physical fencing guarantee.

## Disposable reproduction

Follow the [received kit](../pair-receive/) prerequisites, using the
[approved media](../pair-receive/media.sha256). Keep the lab private on
one filesystem. Never run interruption or link injection on an existing
pair. This Bash example uses the original Linux KVM host CPU allocation.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS QEMU_PAIR_MEDIA
    unset MGMT_ARM PC99_ADMIT_DISK USB_MODULE INSTALLER_PRIVATE_EXPORT
    unset AOS_PC99_DISPLAY MGMT_PUB PAIR_DEBUG_SECONDS AOS_TEST_ADDRESS PC99_BYTES PI5B_BYTES
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    lab=$(mktemp -d /var/tmp/ap.XXXXXXXX)
    export PAIR_STATE="$lab/state"
    pair_make() { taskset -c 0,2,4,6 make GUEST_OS=none "$@"; }
    pair_make install-qemu-pair-media
    pair_make check-qemu-pair
    if pair_make interrupt-qemu-pair >"$lab/interrupted" 2>&1; then exit 1; fi
    grep 'exit status: 86' "$lab/interrupted"
    b="$PAIR_STATE/boot-1"
    r="$b/arm-runtime-restart"
    snapshot_pair() {
        (cd "$PAIR_STATE"; sha256sum journal/* media/* boot-1/{challenges.jsonl,inventory.json,result.json,verified.json})
    }
    snapshot_pair >"$lab/pins"
    ln -s missing "$r/target.exit"
    if pair_make finish-qemu-pair >"$lab/link" 2>&1; then exit 1; fi
    grep 'target.exit conflicts' "$lab/link"
    snapshot_pair | cmp "$lab/pins" -
    test -L "$r/target.exit" && unlink "$r/target.exit"
    mv "$r" "$lab/original"
    ln -s "$lab/original" "$r"
    if pair_make finish-qemu-pair >"$lab/dir" 2>&1; then exit 1; fi
    grep 'private directory required' "$lab/dir"
    snapshot_pair | cmp "$lab/pins" -
    test -L "$r" && unlink "$r"
    mv "$lab/original" "$r"
    cp "$b/verified.json" "$lab/prepared.json"
    pair_make finish-qemu-pair
    cmp "$lab/prepared.json" "$b/result.json"
    test ! -e "$b/verified.json"
    ln -s missing "$r/target.exit"
    if pair_make check-qemu-pair >"$lab/history" 2>&1; then exit 1; fi
    grep 'target.exit conflicts' "$lab/history"
    test -L "$r/target.exit" && unlink "$r/target.exit"
    pair_make check-qemu-pair
    pair_make boot-qemu-pair
    pair_make check-qemu-pair

## Observations

The [host suite](host.gz) passed including 754 xtask library tests with
214 ignored. [Management](management.gz) passed 65 with 87 ignored,
including archived fence recovery, older success snapshots, a regular
exit marker, redirected and dangling restart directories and a dangling
exit entry. Use `make -j4 GUEST_OS=none test-host` and
`cargo test --locked --offline -p xtask --test management`.

[First installation](first/install.json) used CPUs 0,2,4,6. The install
started from the parent revision. Boot 1 used the updated reader and
exited 86 after staging. The two refusal cases left identical snapshots.
Publication then consumed verified.json without replay. On the published
boot with the same dangling marker, a saved pre-fix management test binary
ran `--ignored --exact saved::preflight --nocapture` and [accepted](first/baseline.gz)
the next boot. The [updated command](first/published-link.gz) refused.
Removing just that injected link allowed preflight.

The [next boot failed](first/next.gz) in placement after the PC completed.
Arm counters 661 to 3542 in 500102007 ns did not reach the required
final count of 4096. The [journal](first/unconfirmed.json) has eight
entries including the two original pending reservations, a confirmed
PC job and an unconfirmed Arm submission ac8f135bb34f11295c6cbc9faf41e16a.
The [subsequent check](first/incomplete.gz) refused the incomplete
generation. No verified result existed to finish. The failed state was
preserved and no retry or new job was submitted to this pair.

[Second installation](second/result.json) on CPUs 8,10,12,14 stopped
earlier. The initial Arm job went from 177 to 3063 in 500204623 ns.
The [unconfirmed request](second/unconfirmed.json) remains recorded.
This pair never reached a saved boot. The first two runs have different
starting counts, generations and workload timing. They do not isolate
a CPU placement effect. Both use the unchanged
[FLOOD_MIN](../../../../kernel/agentos-root-task/include/contracts/arm_admission.h)
threshold on the final counter, irrespective of the delta.

[Third run](third/install.json) used CPUs 0,2,4,6,8,10,12,14 on a
new installation. The install and boots 1 and 2 recorded Arm before/after
counts of 428/11693, 449/10190 and 1460/5558. Both injected conflicts
were refused before publication with unchanged snapshots. On the
published record the [original](third/baseline.gz) again accepted a
dangling exit and the [fixed reader](third/published-link.gz) refused.
[Boot 2](third/boot-2.json) used the original disks with six prior journal
records and finished with eight. This demonstrates one full continuation
and leaves both earlier failures intact. Other host work, including
independent harness development on CPUs 16–23, was not controlled.

After boot 2, exercise [the existing fence protocol](../usb-recover/)
in the third lab only. Use the same pair_make function with its CPU list
changed to the third allocation.

    (unset AOS_PAUSE_TRIAL AOS_LATE_TX AOS_LATE_FLAGS AOS_PORT_AUDIT AOS_QUEUE_AUDIT
     pair_make fence-qemu-pair)
    cp "$PAIR_STATE/boot-3/result.json" "$lab/fenced.json"
    jq -e '.passed==false and .injected==true' "$lab/fenced.json"
    if pair_make check-qemu-pair >"$lab/refused" 2>&1; then exit 1; fi
    grep 'terminal fenced boot' "$lab/refused"
    pair_make recover-qemu-pair
    cmp "$lab/fenced.json" "$PAIR_STATE/boot-3/result.json"
    jq -e '.passed==true and .recovery_of==3' "$PAIR_STATE/boot-4/result.json"
    pair_make check-qemu-pair

The injected [boot 3](third/boot-3.json) was fenced after unanswered
STATUS. Ordinary preflight refused. [Recovery](third/boot-4.json)
passed in 44.54 s with recovery_of 3 and twelve journal entries.
The original failed result compared byte for byte with its saved copy
and [preflight](third/recovered.gz) accepted the next generation.
This is cold recovery in QEMU, without continuing the interrupted job.

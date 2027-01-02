# Cold recovery after short Arm progress in a saved QEMU pair

[Criteria](criteria.txt) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468) · [Reader](../../../../xtask/tests/management/saved/progress.rs)

A PC request has already completed when the Arm worker can miss its
4096-count threshold. Repeating either request would obscure its outcome.
On a new saved boot with AOS_LATE_TX enabled, retain all six 39-byte replies,
the submission and read-only lookup failures, live manager and target
identities and four SIGKILL/wait records. Check that the stream does not
change across teardown. Recheck the disk pins, journal prefix and challenges
before publishing a **failed** result. There is no Arm completion record.

Ordinary boot refuses this state. Explicit recovery checks the same evidence
again and cold boots both machines with new managers. It challenges the
retired manager, an actual completed ID and the original pending ID on each
side, plus the short Arm reservation. The completed Arm challenge uses the
installation's receipt. Only fresh IDs can run new work. The original failed
generation stays in history. A later short failure can itself require
recovery. Consecutive short recoveries have not been demonstrated.

The private local account, journal, pair lock and filesystem are trusted.
The exit records describe child processes owned by this harness. They
cannot establish remote fencing or protect against a malicious owner.
Missing wire capture, old incomplete results, partial installation,
unrelated errors or incomplete teardown do not authorize recovery.
No relaxed timing rule, job resumption, power-loss guarantee, physical Pi
execution or hardware isolation claim. The cause of natural short runs
remains open. This exercise deliberately pauses the worker.

## Reproduce on a disposable Linux KVM host

Follow the [media and dependency setup](../pair-receive/). Use a new private
directory and the approved PC99 and Arm virt media. Adjust affinity to the
host. The negative commands must fail for the indicated reasons.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    export MGMT_DEPS QEMU_PAIR_MEDIA
    unset MGMT_ARM PC99_ADMIT_DISK USB_MODULE INSTALLER_PRIVATE_EXPORT
    unset AOS_PC99_DISPLAY MGMT_PUB PAIR_DEBUG_SECONDS AOS_TEST_ADDRESS PC99_BYTES PI5B_BYTES
    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_LATE_FLAGS=1
    export AOS_PORT_AUDIT=1 AOS_QUEUE_AUDIT=1
    lab=$(mktemp -d /var/tmp/sf.XXXXXXXX)
    export PAIR_STATE="$lab/state"
    pair_make() { taskset -c 0,2,4,6,8,10,12,14 make GUEST_OS=none "$@"; }
    pair_make install-qemu-pair-media
    pair_make check-qemu-pair
    if pair_make short-qemu-pair; then exit 1; fi
    b="$PAIR_STATE/boot-1"
    jq -e '.passed==false and .error=="short Arm progress" and .injected' "$b/result.json"
    (cd "$PAIR_STATE"; sha256sum journal/* media/* boot-1/*.{json,jsonl,exit,tx}) >"$lab/before"
    if pair_make boot-qemu-pair; then exit 1; fi
    test ! -e "$PAIR_STATE/boot-2"
    mv "$b/arm-target.exit" "$lab/exit"
    trap 'mv "$lab/exit" "$b/arm-target.exit"' EXIT
    if pair_make recover-qemu-pair; then exit 1; fi
    mv "$lab/exit" "$b/arm-target.exit"
    trap - EXIT
    test ! -e "$PAIR_STATE/boot-2"
    pair_make recover-qemu-pair
    pair_make check-qemu-pair
    jq -e '.passed and .recovery_of==1 and .records==8' "$PAIR_STATE/boot-2/result.json"
    (cd "$PAIR_STATE"; sha256sum -c "$lab/before")

## Measurements

Installation took 113.34 s. The first injection paused Arm for 480222 us
after reply three. Counts were 0, 173, 872, 1393, 1646, 1646. The original
job failed and remained unconfirmed. Ordinary boot and recovery without
arm-target.exit both refused before creating boot-2. After restoration
recovery took 44.47 s. Seven challenges passed. New Arm counts advanced
from 218 to 6558. All 24 prior file hashes matched. The manifest includes
private media hashes for comparison in the original lab. No disks, keys
or interactive consoles are included here.

The initial pre.log build failed on a Rust Value versus borrowed String
comparison. pre2 passed after using string slices. Short, ordinary and
damaged logs record expected nonzero exits. The second cycle follows
extraction of the shared QMP pause helper and replay fixture loader.

Repeat the short, recovery and preflight commands on the same pair.
Boot 3 paused for 480223 us and returned 0, 176, 399, 1334, 1721, 1721.
Boot 4 recovered in 42.62 s with Arm counts 416 to 10029, seven
challenges and 12 journal rows. All 31 hashes in second.sha256 matched.
The repeat directory contains the additional records only. The pair
fixture remains at generation 2 for focused replay.

    cargo test --locked --offline -p xtask --test management
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$lab/scratch"
    mkdir "$lab/admission"
    cp "$PAIR_STATE/media"/port* "$lab/admission/"
    unset AOS_PAUSE_TRIAL AOS_LATE_FLAGS AOS_LATE_TX AOS_PORT_AUDIT AOS_QUEUE_AUDIT
    export MGMT_ARM="$lab/admission" MGMT_RESULT="$lab/full"
    pair_make test-arm-short

Management ran 70 tests with 93 ignored, including separate replay of
the previous STATUS protocol and mutation checks on the new evidence.
The host suite passed including 754 focused xtask tests with 214 ignored.
The original standalone short test passed in 8.59 s. The saved-pair
exercises are separate ignored tests explicitly selected by Make above.
Only host qualification code changed. No OS gate or physical writes ran.

# Keep and reboot a USB-installed QEMU pair

[Criteria](criteria.txt) · [SSH criteria](debug-criteria.txt) ·
[Implementation](../../../../xtask/tests/management/saved.rs) ·
[Physical scope](https://github.com/jordanhubbard/agentos/issues/468)

An operator can exit setup and later boot the same PC99 and Arm virt
disks from another process. Each boot creates two new Linux management
VMs with new SSH identities, starts both targets, checks the last boot
against the operator journal, runs pc99-survivor and arm-progress,
reconciles both receipts and tears down all four VMs. The journal and
installed disks survive. The keys live only in private VM scratch.
These are bounded qualification runs, including deliberate faults.
No daemon remains running after the command returns.

The PC disk runs on q35 TCG with EPYC-Milan-v2. The Arm target uses
Cortex-A57 TCG with external U-Boot. This pair uses the two admission
images. The [diagnostic kit](../usb-inventory/) contains different
media for a PC and Pi 5B. No Pi execution, physical access, persistent
guest RAM, writable root filesystem, unattended failover, migration,
general cluster membership or new seL4 isolation claim follows here.

For an interruption after the last verification and before result publication,
see [finish a verified pair boot](../pair-commit/).

## Commands

For a local keyboard installation without setup SSH use the
[QEMU admission keyboard workflow](../pair-keyboard/). Both setup
paths produce the same saved disk formats.

Use the [USB pair prerequisites](../../dec31/usb-pair/) including KVM,
OVMF, loopback SSH, the offline Cargo dependencies, MGMT_DEPS, USB_MODULE,
PC99_ADMIT_DISK, MGMT_ARM and MGMT_PROFILE=compact. Choose private local
storage on the **same filesystem as TMPDIR** with hard links, O_TMPFILE
and advisory locks. Keep paths short for Unix sockets. Run from the
repository root on a trusted Linux host.

    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    unset INSTALLER_PRIVATE_EXPORT AOS_TEST_ADDRESS AOS_PC99_DISPLAY PAIR_DEBUG_SECONDS
    export PAIR_STATE="$(mktemp -d)/state"
    make GUEST_OS=none install-qemu-pair
    unset MGMT_ARM PC99_ADMIT_DISK USB_MODULE BOOT_DISKS BOOT_RECEIPT
    make GUEST_OS=none check-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    make GUEST_OS=none boot-qemu-pair
    MGMT_JOURNAL="$PAIR_STATE/journal" make -s GUEST_OS=none management-journal-list

In a new terminal, export the same absolute PAIR_STATE and TMPDIR and
restore the toolchain and MGMT_DEPS. The Make boot and preflight paths
remove the five original media variables before running. The preflight
uses private scratch to link both media files, check their identities,
copy and verify firmware and compare the journal and boot evidence.
It never starts a VM. The 900 s installer and 600 s boot limits are
watchdogs, not latency guarantees.

## Inspect the live managers

In the first terminal start a boot with an operator interval after both
jobs have receipts. Use a second terminal with the same PAIR_STATE.
Wait for session.json to appear. Run each shell from a real terminal.

    make GUEST_OS=none debug-qemu-pair PAIR_SECONDS=120

    PAIR_ROLE=arm-runtime make GUEST_OS=none pair-shell
    PAIR_ROLE=pc-runtime make GUEST_OS=none pair-shell

Inside each shell use id, cat /etc/stage, cat /proc/sys/kernel/random/boot_id
and wc -c /run/*.claim. Exit before the interval ends. Both shells have
full root authority on their own manager, including the ability to disrupt
the run. The client checks the host key, manager boot ID and role before
starting the shell. Loopback and fresh keys do not protect against the
trusted host owner. Never publish the private session file or scratch.

The interval is 1–300 seconds, default 120. [Separate per-role keys](../pair-access/)
are granted before discovery. Expiry unlinks the private manifest, then
removes both operator grants and tests new login denial. Existing shells
may remain connected until teardown. Outside debug mode keep
PAIR_DEBUG_SECONDS unset. An abrupt kill can leave state and private
scratch behind. Fence all surviving processes and isolate credentials
before investigating.

## State, failure and recovery

The first verified boot has four journal entries. Two are deliberately
left unconfirmed. Every later boot checks the on-disk journal with
agentos-place, matches all prior inventories and live receipts, verifies
six negative challenges per reboot, acquires fresh identities and adds
two completed jobs. For each role the new manager refuses a stale boot,
a completed request and an unresolved reservation. The old private keys
are gone, so testing a retired key itself remains part of the independent
[same-process regression](../../dec31/usb-restart/). The two current
managers challenge each other's keys and host pins.

An exclusive advisory lock on the state directory serializes cooperating
boot and inspection commands. The runtime uses private hard links to the
saved disk inodes. The PC uses a snapshot overlay and Arm opens its disk
read-only. Digests and identity are checked again at teardown. Only the
two installed files and pinned port-boot.bin belong in media/. Other
state includes evidence, logs and a private journal. Preserve the entire
tree and its permissions. Moving it on the same filesystem passed
[moved preflight](moved-check.gz). Copying it or a device-number change
can invalidate its identity. Owner tampering, a hostile service host,
power loss and filesystem rollback are outside this check. History files
have a 1 MiB individual read bound. This is a small lab, without history
compaction or distributed fencing.

If a session fails, examine result.json, boot-N/result.json, the command
log and arm-runtime-restart/. Keep unresolved jobs fenced. Never edit
identity rows, clear a journal or delete a failed boot to force a retry.
Check for live owned processes and orphaned private scratch. Keep the
failed state offline. For a separate experiment use a new empty PAIR_STATE
path and a fresh installation. Never assume that old tasks can safely be
resubmitted.

## Evidence

| Phase | Seconds | PC survivor calls | Arm counter range | Journal records |
|---|---:|---:|---:|---:|
| [Install](repeated/result.json) | 62.65 | 32 | 427–11039 | 4 |
| [Boot 1](repeated/boot-1/result.json) | 45.44 | 32 | 425–9901 | 6 |
| [Boot 2](repeated/boot-2/result.json) | 44.74 | 32 | 889–9373 | 8 |
| [Boot 3 with 50 s operator interval](debug/result.json) | 106.62 | 32 | 619–10028 | 10 |

Elapsed times include tests, fault injection and teardown. The first
boot preceded the standalone preflight, the second preceded validation
of all older inventory snapshots, and the third exercised both plus live
shells. [History through boot 2](repeated/) is a replay fixture. The
[boot 3 inventory](debug/inventory.json) retains all earlier entries.
The [operator observations](debug/observations.txt) came from actual
interactive PTYs. Two earlier scripted input attempts timed out at the
prompt (early.gz and immediate.gz under debug/). A pipe that closed
without command output provided no evidence. Independent interactive
clients then showed both roles, boot IDs and claim file lengths. Separate
manifest copies with swapped keys, known-host files, boot IDs or roles
refused entry. The helper refused connection after withdrawal. Durations
0 and 301 were rejected before launch.

A concurrent start was refused while boot 1 ran. On disposable copies,
replacement failed the inode comparison. To exercise the separate hash
check only, the lab updated the copied identity rows to the test copies'
inodes and ran preflight successfully. Changing the first byte of port.raw
and then port-boot.bin separately caused hash failures. Restoring each
file in place recovered preflight. An incomplete previous result refused
launch. None of these refused launches created a new boot directory.
See concurrent, replacement, copy-ok, corrupted, firmware, restored and
incomplete gzip logs. No hardware was attached.

## Open Arm timing limitation

Each run deliberately stalls a target after the tasks. Of three independent
installations with abrupt process suspension, one failed during setup
([late read](miss-install/late-read.json)) and another passed setup but
failed during its first new boot ([late read](miss-boot/late-read.json)).
Both delivered 0 of 39 bytes by the reader deadline and the remote process
exited 143. The original timeout and retry guard stayed in force. Both
states failed offline preflight as required. See final-install, native-install,
native-boot, check-dest and check-dest2 logs. The very first compile
attempt (install.gz) failed on a Rust borrow conflict before any VM ran.

A separate [coordinated suspension](../arm-clock/) trial used the same
commands and a fresh state with the following environment.

    export AOS_PAUSE_TRIAL=coordinated AOS_LATE_TX=1 AOS_PORT_AUDIT=1
    export AOS_QUEUE_AUDIT=1 AOS_LATE_FLAGS=1

[Installation](coordinated/pause.json) and [boot](coordinated/boot-1/pause.json)
returned all 39 bytes by the original verdict. Both preflight and journal
checks passed. This separate experiment cannot resolve abrupt suspension.
Keep that risk open.

The independent [same-process test](legacy/result.json) passed in 106.92 s.
The default management binary passed 26 tests with 34 ignored, including
saved::replay_saved_history and its altered inventory, witness, challenge,
pending intent, incomplete result, symlink and FIFO cases. The host suite
passed with 718 xtask library tests and 195 ignored. Commands were

    MGMT_RESULT="$(mktemp -d)/legacy" make GUEST_OS=none test-usb-placement-restart
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Run legacy with original installation inputs and the optional suspension
and debug variables unset. Evidence excludes all media, manager scratch,
session pointers and private keys.

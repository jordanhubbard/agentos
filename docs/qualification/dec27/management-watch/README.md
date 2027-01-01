# Monitor an installer or runtime console over SSH

[Issue 543](https://github.com/jordanhubbard/agentos/issues/543) ·
[Criteria](criteria.txt) · [Trust boundary](../../../TCB.md#dedicated-management-guest)

Start one [dedicated manager](../../dec21/management/#operate-a-single-role)
on the private Linux QEMU host. Use the same SSH identity, loopback port
and verified host key as the [incremental reader](../../dec26/management-resume/).
The account has full administrative authority. Keep the archive parent,
pin file and keys under exclusive operator control.

    umask 077
    archive=$(mktemp -d "$work/watch.XXXXXXXX") || exit 1
    export MGMT_IDENTITY="${MGMT_PUB%.pub}"
    export MGMT_KNOWN_HOSTS="$work/known_hosts"
    export MGMT_SAMPLES=10 MGMT_INTERVAL_SECONDS=2
    unset MGMT_PREVIOUS
    MGMT_ARCHIVE="$archive/a" make -s GUEST_OS=none management-watch || exit 1
    MGMT_PREVIOUS="$archive/a/009" MGMT_ARCHIVE="$archive/b" \
      make -s GUEST_OS=none management-watch

Use absolute paths. Each watch creates a new private directory. It takes
1–256 samples, sleeping 1–60 seconds after each completed read except
the last. The first request starts immediately. Budget up to 2 MiB plus
512 bytes per sample and filesystem overhead. Adjust polling for SSH
latency and the console's two-segment retention window. This does not
guarantee continuous coverage.

The [reader](../../../../xtask/src/bin/agentos-console.rs) opens a new
pinned connection per sample. Files 000 through 255 use the same private
binary format as management-read. Each published file produces one
metadata line on stdout in order. A positive skipped count reports bytes
lost since the last cursor. Zero length means no new console data at
that instant. Treat payloads as sensitive and potentially hostile.
Never print raw console bytes to a terminal.

On failure the command exits nonzero. Check the numbered files even if
stdout failed after publication. Resume with the last complete frame as
MGMT_PREVIOUS and a new directory after checking the manager identity.
If no frame was published, retain the original cursor. After a manager
restart or role change verify the new key, unset MGMT_PREVIOUS and start
a separate history. The manager can alter its own logs. Local publication
does not guarantee directory durability after power loss.

## Validation

Use the [release09 setup](../../dec26/management-resume/#reproduction)
and [pinned EFI writer](../../dec26/efi-management/). Only disposable
QEMU disks are authorized. Restrict credentials and raw consoles to the lab.

    cargo test --locked --offline -p xtask --test management --bin agentos-console --bin agentos-management
    lab=$(mktemp -d)
    MGMT_PROFILE=release09 MGMT_RESULT="$lab/results" make qualification-management
    jq -e '.passed and .scratch_removed and .profile=="release09"' "$lab/results/result.json"
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check
    cargo fmt -p xtask -- --check

The [component run](unit.log.gz) includes count and interval bounds.
The [Make entry point](limit.log) refused 257 samples before creating
an archive. The [first integration run](first.log.gz) tested rotation
and loss of the pinned host entry. The final run adds watches to each
of the four role checks. Require both ignored integration tests to run
and pass in addition to checking result.json.

The [final run](final.log.gz) passed both live tests in 141.14 seconds.
Initial captures for Arm installer, Arm runtime, PC99 installer and PC99
runtime contained 578, 3077, 541 and 10253 bytes respectively. Each
second poll contained zero bytes. A separate binary stream crossed a
rotation with a one-byte increment. A late watch reported 2097152 lost
bytes. Emptying its private copy of known_hosts caused the expected
capture 001 failure. Only 000 remained. Resuming from it with the
correct pin returned zero additional bytes at offset 3145901.

[Role checks](roles.json), [writer and disk hashes](result.json),
[host regression](host-final.log.gz), [policy](policy-final.log.gz)
and formatting passed on the [recorded build](versions.txt). The Arm
runtime uses the virt admission image. Results cover a Linux x86-64
management VM and emulated targets on one host. Physical HP and Pi
connections and deployment remain untested.

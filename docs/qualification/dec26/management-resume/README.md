# Resume a management console over SSH

[Issue 543](https://github.com/jordanhubbard/agentos/issues/543) ·
[Acceptance criteria](criteria.txt) · [Trust model](../../../TCB.md#dedicated-management-guest)

## Operator workflow

Use a manager image built with this change. Follow the
[single-role setup](../../dec21/management/#operate-a-single-role)
for installer, arm-installer, runtime or arm-runtime. Keep the
management VM alive during reads. Use the matching identity and a
private known_hosts file containing only the independently verified
entry for that endpoint. The reader uses system OpenSSH on loopback,
no PTY or agent, a 15 second timeout with a two second kill grace,
and full administrator credentials. No diagnostic disk needs an SSH key.

In a second shell with the same absolute work directory, MGMT_PUB
and MGMT_PORT, run from the repository root on Linux.

    umask 077
    archive=$(mktemp -d "$work/history.XXXXXXXX") || exit 1
    export MGMT_IDENTITY="${MGMT_PUB%.pub}"
    export MGMT_KNOWN_HOSTS="$work/known_hosts"
    unset MGMT_PREVIOUS
    MGMT_ARCHIVE="$archive/000" make -s GUEST_OS=none management-read || exit 1
    MGMT_PREVIOUS="$archive/000" MGMT_ARCHIVE="$archive/001" \
      make -s GUEST_OS=none management-read || exit 1

Repeat the second call with the last successful frame as MGMT_PREVIOUS
and a fresh absolute destination. Poll at a rate that leaves room for
the next burst within the retained history. Each call opens a fresh
connection and reads at most 2 MiB plus a 512-byte header from SSH,
with one extra byte for overflow detection. The manager still reads
the full retained window locally. Keep the known_hosts path absolute
with only ASCII letters, digits, slashes, dots, underscores and hyphens.

Only metadata goes to stdout. Offset is the absolute start of this
payload. Length counts new bytes, next is the exclusive end, and
skipped counts bytes lost since the requested offset (since zero on
the first read). Record a discontinuity whenever skipped is positive.
Zero length means the collector had no additional bytes at that instant.
It says nothing about target health. Each private frame contains one
JSON line followed by binary data. Inspect with a safe byte renderer.

    tail -n +2 "$archive/001" | od -An -tx1

A failed read leaves the previous file usable. Check for an existing
destination before retrying after a local interruption. The reader
syncs a private file before publishing without overwrite. It does
not guarantee directory durability across host power loss. If the
manager rebooted, check its identity again and begin a separate
archive with no previous frame. Never stitch separate manager boots
or roles together. Treat the private files as sensitive and untrusted.
Retain them outside the repository according to operator policy.

## Wire contract

The initial call keeps the [schema 1 format](../management-snapshot/).
Further calls run aos-capture BOOT_ID OFFSET where OFFSET is the prior
exclusive end as canonical unsigned decimal. The manager rejects a
different boot ID, malformed offset or offset past the end before
writing any output. The schema 2 response adds offset and skipped.
Offset equals the greater of the requested position and discarded_bytes.
Skipped equals offset minus the request. The body begins there and
continues through the consistent snapshot. The client checks the boot,
segment arithmetic, gap, payload length and prior cursor before saving.
There is no persistent server cursor. A retry after rotation can
therefore return a different range. This protocol cannot recover bytes
that never reached the management collector.

## Reproduction

Follow the [isolated lab setup](../../dec21/management/) and
[release09 writer enrollment](../efi-management/). Supply MGMT_DEPS,
MGMT_ARM, MGMT_WRITER and the
[pinned RemoteOS client](../cm5-join/remoteos-sdl.digest) as
REMOTEOS_SDL_BIN. Use disposable QEMU targets on a Linux KVM host.
The management guest runs on x86-64. The Arm installer uses QEMU EFI,
and the Arm runtime role uses the separate virt admission image.

    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    cargo fmt --package xtask -- --check
    cargo test --locked --offline -p xtask --test management --bin agentos-management --bin agentos-console
    make GUEST_OS=none policy-check
    taskset -c 16-23 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    lab=$(mktemp -d)
    MGMT_RESULT="$lab/reader" MGMT_PROFILE=release09 make qualification-management
    jq -e '.passed and .scratch_removed and .profile=="release09"' "$lab/reader/result.json"

The result file covers the four roles and disk hashes. Require both
integration tests to pass in the Make output as well. Reenrollment
exercises the binary stream and negative controls separately. Keep
raw console files, identities, enrollment material and images private.

## Results

[Base and versions](versions.txt) include the source hashes. A first
[direct SSH run](full.log.gz) passed in 130.35 seconds. An initial
host reader [compile error](type-error.log.gz) compared usize and
u64 lengths. After correcting the bound, formatting, [four component
tests](reader-unit.log.gz), [policy](policy.log.gz) and
[host regression](host-final.log.gz) passed.

The [reader integration run](reader.log.gz) passed both live tests in
133.76 seconds. The [disk hashes and cleanup](result.json) matched
the prior run. All [four roles](roles.json) passed the identity,
forwarding, revocation and replay controls. The reader saved 578,
3,077, 541 and 10,253 bytes respectively for Arm installer, Arm
runtime, PC99 installer and PC99 runtime. Each next read returned
zero bytes at the expected end. Midpoint requests matched the suffix.

The reconnect test compared the actual binary stream through byte
3,145,901 across three rotations. A one-byte append required only
one payload byte. A cursor at zero missed 2,097,152 bytes and a
cursor at 17 missed 2,097,135. Eight invalid cursor requests and
six bad collector states produced no payload. The existing destination
error in the log was intentional. The file stayed intact. An empty
known hosts file prevented publication. The CLI also refused a
nonregular previous file with no stdout.

These tests cover the isolated emulator setup. HP USB serial,
Pi firmware, physical installation, remote access to physical
boards and isolation on those machines remain unqualified.

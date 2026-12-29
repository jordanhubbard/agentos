# Check SSH console history before resuming

[Issue 745](https://github.com/jordanhubbard/agentos/issues/745) · [Criteria](criteria.txt) · [Base](base) · [Inputs](versions) · [Operator procedure](../../runbook.md#verify-a-recorded-watch-before-resuming) · [Trust model](../../../TCB.md#dedicated-management-guest)

Each watch metadata row contains a digest through that frame. Use
`make -s GUEST_OS=none management-audit` with the expected count and
separately protected final digest. A successful audit reports the
manager boot ID, start and next offsets, captured and skipped bytes,
last file number and digest, archive digest and pin verification
status. Missing or unwanted directory entries, wrong boot, rotation
or cursor inconsistencies and mismatching pins fail before output.
The operator must stop writes and protect both directory and metadata.
An unpinned audit checks structure only. A prefix with a matching
digest cannot prove that more samples were never taken.

The SHA-256 input starts with ASCII agentos-watch-v1 and a zero byte.
Append the prior frame, or an empty string on first capture, followed
by all numbered frames in order. Each string is preceded by its
eight-byte big-endian length. Hash the complete file bytes including
header, newline and binary payload. The last frame digest uses only
the last file bytes. A pinned resume checks the same in-memory bytes
used to form the SSH request. No new daemon or target credential
is involved.

## Reproduction

Use [the compact management setup](../console-archive-pin/) with Linux
procfs, KVM, private regular-file targets and isolated loopback SSH.
Use a fresh private output directory for every run. Preserve the
metadata separately. The test generates disposable SSH keys. No raw
console capture, enrolled image or private key is included here.

```sh
umask 077
export TMPDIR=/var/tmp MGMT_PROFILE=compact CARGO_NET_OFFLINE=true
export SEL4_SDK="$MICROKIT_SDK"
work=$(mktemp -d)
export CARGO_TARGET_DIR="$work/target" MGMT_RESULT="$work/verified"
timeout -k 10 710 taskset -c 0-11 make GUEST_OS=none qualification-management
cargo test --locked --offline -p xtask --bin agentos-console --test management
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Results

[Six console tests](binary.gz) include a binary fixture with ESC, NUL,
0xff and X. The [Make result](command.json) matched an independent
sha256sum over the domain, fifteen zero bytes, the length byte 140
and the raw fixture. A [wrong pin](denial.log) returned Make status 2
with empty stdout. [Two regular integration tests](unit-final.gz) passed.
The two ignored VM cases are explicitly run by qualification-management.
The [first live run](live.gz) tested rotation and interruptions before
the resume pin and four role-specific checks were added.

The [final VM run](verified.gz) passed both tests in 131.17 s after
compilation. [Role summaries](roles.jsonl) exclude login details.
The audited installer and runtime watches captured 578 and 3,077 bytes
on the Arm side and 541 and 10,253 on PC99. All four had an empty
second sample with no skipped bytes. The rotation case rejected a
one-bit substitution. An interrupted watch rejected the requested
two-sample count, verified one published frame with 2,097,152 skipped
bytes and rejected a wrong resume pin. Resuming with the audit pin
returned no duplicate data. Intentional negative cases include archive
replacement, absent SSH pin, enrollment replay and revoked identities.

[Whole disk checks](result.json), [host tests](host.gz), formatting
and [policy](policy.gz) passed. These observations concern regular-file
diagnostic media and dedicated Linux managers on one QEMU host. The
Arm runtime is the virt companion. The tests do not establish physical
Pi firmware operation, an HP USB console, persistence across power loss,
or an installed cluster.

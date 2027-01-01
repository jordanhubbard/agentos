# Verify the extracted FreeBSD kernel before declaring media ready

[Issue 528](https://github.com/jordanhubbard/agentos/issues/528) ·
[Criteria](criteria.txt) · [Versions and digests](versions.txt)

Using a private copy of the staged kernel and its source stamp, I
changed byte 3 to zero. The DVD still matched its pinned SHA-256.
[Before](before.log.gz), acquisition reported success with a damaged
kernel. [After](after.log.gz), the same request failed on the kernel
digest. This was a staging error. The experiment does not show that
the later build or boot checks accepted the altered image.

The [recipe resolver](../../../../xtask/src/cmd_guest_profile.rs)
binds the ELF output to the kernel cache path and passes the resolved
kernel size bound and digest to the [extractor](../../../../xtask/src/cmd_fetch_guest.rs).
The [profile](../../../../guest-profiles/freebsd.toml), URL and DVD pin
are unchanged. A fresh extraction checks the wrapper size including
its 2 KiB header and hashes the temporary image before publishing.
A matching source stamp requires a regular, bounded kernel file and
a new digest check. These two local files are published separately.
The lab trusts the host and private build directories. This cannot
protect files from subsequent writes by another privileged process.

## Local validation

Use the [four-board setup](../freebsd-cache/) and a cached pinned
FreeBSD 15.0 AArch64 DVD. Leave ISO overrides unset. Run in Bash.

    AGENTOS_MEDIA_STALL_SECONDS=120 make fetch-guest GUEST_OS=freebsd
    make GUEST_OS=none test-freebsd-kernel-stage test-guest-media-stage test-freebsd-dvd-resume
    taskset -c 0-15 make test-block-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-network-isolation QEMU_TEST_TIMEOUT=120
    taskset -c 0-15 make test-virtualizer-authority QEMU_TEST_TIMEOUT=120
    taskset -c 20-27 cargo test --locked --offline -p xtask
    taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check
    cargo fmt -p xtask --check
    actionlint .github/workflows/ci.yml

[Cached staging](stage.gz) and [all three media tests](media.gz)
passed. The real DVD supplied both a fresh wrapper and a cache hit.
A wrong pin and a 4 KiB bound each prevented initial publication.
Both an oversized cached image and a one-byte change with an intact
stamp were rejected. The test used disposable directories and left
the original cache alone. The [workflow](../../../../.github/workflows/ci.yml)
runs this case after the existing probes with a separate timeout.

The [block](test-block-isolation.gz) and [network](test-network-isolation.gz)
sets each verified eight expected VMM faults. Both [authority probes](test-virtualizer-authority.gz)
rejected spoofed attachments and accepted assigned clients. These are
pre-execution QEMU checks. The first Buildroot checks overlapped a test
correction that removed a redundant recipe guard. The FreeBSD probes
ran after the correction.

The [first build](compile.log.gz) assumed Host implemented Default.
The [first contract test](first-contract.gz) expected duplicate keys
to reach acquisition. Existing profile validation already rejects them.
The [corrected test](contract.gz), [Rust suite](rust.gz), [host suite](host.gz),
[policy](policy.gz), formatting and actionlint passed. The pinned
archive timed out on a fresh connection attempt. Local evidence cannot
establish cold acquisition or hosted CI success.

## FreeBSD 15.0 guest session

    timeout -k 25 2100 taskset -c 0-15 make e2e-freebsd15 QEMU_TEST_TIMEOUT=1800 QEMU_TEST_SSH_PORT=15281

The [Arm virt launch](e2e.gz) used one guest vCPU, 512 MiB RAM,
DVD root and temporary writable mounts. The [SSH session](session/)
passed PID 1, boot flags, root console login on ttyu0, file and process
checks, name resolution and cmark installation, use and removal.
The [terminal transcript](session/terminal.log.gz) records two replies
for three pings to 10.0.2.2. Sequences 1 and 2 returned. Sequence 0
was absent. The profile accepts partial replies. This result does
not establish lossless networking, persistence or physical support.

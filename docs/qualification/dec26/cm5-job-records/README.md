# Checkpoint identity across independent TLS jobs

[Acceptance](criteria.txt) · [Code](../../../../tools/cm5-pool/checkpoint.c) ·
[Recovery procedure](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)

Two coordinators ran sequentially with identical code, input and
credentials on one x86-64 Linux boot with six local TLS workers. Swapping
a valid offset-zero tile between jobs [succeeded](before-cross.log)
under the old reader. The answer was correct but its provenance was
wrong. The [original run](before.log.gz) failed the new test.

Each new roster now carries a random 32-byte job ID from OpenSSL. A
coordinator includes the roster in its map digest and the ID in the
revocation revision checksum. V2 refuses mixed policy and legacy records.
Keep whole jobs on the same executable and boot. These checks detect
accidental record substitution. They cannot detect cloning or rolling
back an entire directory or rewriting checksums by a trusted local user.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    taskset -c 8-15 make test-cm5-jobs test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)"
    taskset -c 0-15 make test-cm5-members test-cm5-buffers qualification-cm5-network GUEST_OS=none CM5_LAB="$(mktemp -d)"
    make test-host

[39 identity and revocation cases](final.log.gz) passed with software
Vulkan. The [swapped tile](job-cross-root.log) was checked after five
good tiles. No output escaped. [Restart](job-resume-root.log) restored
all six with the [original ID](job-seed-root.log). The [foreign list
record](crl-cross-root.log) failed before listen. [Host suite](host.log.gz)
passed. No hardware, native seL4 isolation or shared disk fence was tested.

The [membership, buffer and network regressions](net.log.gz) passed all
48 cases, including storage failure, coordinator crash and restart.

# Authorization before restoring compute results

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Coordinator](../../../../tools/cm5-pool/network.c) ·
[Restore path](../../../../tools/cm5-pool/checkpoint.c) ·
[Signed policy](../../../../tools/cm5-pool/revocation.h)

## Failure and acceptance criteria

A fully checkpointed map bypasses dispatch and live result acceptance.
On Linux x86-64 with OpenSSL 3.5.5, six authenticated workers joined a
restarted coordinator over loopback. The harness stopped the coordinator
inside its verifier on the last stored tile of the first map, installed
a new CA-signed list revoking worker zero, then continued the process.
The [previous coordinator](before-restore.log) published nine maps
and reported all nine verified. It refused only the final send.
The [negative test failed](before.log.gz) as expected.

Require denial before any restored map report or success. Reject the
older policy on subsequent restart. Also let an admitted certificate
expire while the verifier is stopped. Check the destination words at
process exit, including those for tiles verified before the stop.
Valid complete and partial restores must still work.

## Change and boundaries

The coordinator retains the latest verified chain for each enrolled
worker, including disconnected workers. A retry can change the producer
of a tile. Checkpoints bind the full roster without naming that producer,
so use the entire roster as the recovery authorization unit.

Stage verified ranges privately. After the last callback, validate a
single signed list against the coordinator and all worker leaves when
revocation is enabled. Check the coordinator leaf and all worker path
dates at a common time. Only then copy present tiles and compact the
pending queue. No files found means no staging allocation. A hit
allocates four bytes per map word, at most 1,572,840 bytes versus
262,140 bytes of prior tile scratch. Existing checksum and wire formats
are unchanged. Rebuild workers and refresh executable pins together.
Use a fresh job directory after upgrading.

This decision protects publication into the application output. The
trusted verifier already has access to the staged bytes. A policy
update after the decision cannot recall results. The experiment assumes
a trusted clock, trusted local storage and timely policy delivery.
It tests neither storage fencing nor physical DMA isolation.

## Evidence and reproduction

- [Valid replay](crl-resume-root.log) restored all nine maps.
- [Signed withdrawal](crl-restore-root.log) blocked the first map.
  [Policy rollback](crl-restore-rollback-root.log) failed before listen.
- [Expiry](restore-expiry-root.log) stopped publication and the exit
  check found all 24 output words unchanged.
- [Revocation suite](test-cm5-revoke.log.gz) passed 19 cases. The
  [initial fix](after.log.gz) also passed. Adding the expiry output
  check initially [failed to compile](compiler.log.gz) due to the
  include order. The corrected [expiry suite](test-cm5-expiry.log.gz)
  passed including the checkpoint seed.
- [Membership](test-cm5-members.log.gz), [buffer layouts](test-cm5-buffers.log.gz)
  and [host suite](host.log.gz) passed. The [sanitized revocation run](san.log.gz)
  used GCC ASan and UBSan with leak checking disabled.

Use the [Linux pool setup](../../../../tools/cm5-pool/README.md).
The harness creates ephemeral keys and certificates. The two new tests
pause only their own coordinator. The expiry test waits on the host
clock without changing it. Use separate working directories per run.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for target in test-cm5-revoke test-cm5-expiry test-cm5-members test-cm5-buffers qualification-cm5-network
    do
        timeout -k 10 235 make "$target" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    ASAN_OPTIONS=detect_leaks=0 make test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)" CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make test-host

To reproduce the failure in a disposable checkout keep the current
test harness and restore network.c, checkpoint.c, checkpoint.h and
revocation.h under tools/cm5-pool from fe1a68fa. Repeat test-cm5-revoke
and inspect crl-restore-root.log in the specified CM5_LAB.

## Other regressions

The [32 network scenarios](network.log.gz) passed including partial
restore, corrupt files and changed inputs. Five [signed board scenarios](native.log.gz)
with the rebuilt Linux coordinator and six QEMU Arm boards each
credited 144 tiles. The [hashes](native.sha256) identify the unchanged
[board image](../cm5-padding/images.sha256). This exercises membership,
loss and signed messaging separately from the Linux restore tests.
Set image to the directory containing that loader.elf and agentos.img.

    timeout -k 10 500 taskset -c 0-15 make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$image" CM5_LAB="$(mktemp -d)"

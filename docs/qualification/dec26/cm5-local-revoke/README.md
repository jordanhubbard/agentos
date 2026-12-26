# Coordinator withdrawal across restarts

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Policy reader](../../../../tools/cm5-pool/revocation.h) ·
[Startup](../../../../tools/cm5-pool/network.c) ·
[Integration tests](../../../../tools/cm5-pool/test_revocation.h)

## Failure

The coordinator recorded a newer signed list only when its own leaf
passed verification. The job could therefore lose the very update that
denied that coordinator access. Two Linux loopback experiments used
six TLS workers, OpenSSL 3.5.5, a disposable job CA, software Vulkan
and local checkpoints.

* During restore the previous coordinator saw revision 0x16 withdraw
  its certificate and stopped. Restarting with 0x12 [opened a listener](before-rollback.log)
  and eventually failed waiting for workers. The [regression](before.log.gz)
  required rejection before listen.
* On a separate startup the previous coordinator [denied 0x16](before-start.log)
  before opening the job directory. Restarting with 0x12 and the same
  workers then [restored all nine maps](before-resume.log) with status
  zero. The [diagnostic run](restart.log.gz) intentionally asserts the
  old behavior. An [earlier build attempt](paths.log.gz) resolved its
  Make includes under the wrong directory. The rerun used a separate
  source tree.

## Decision

Require both denial and durable rollback rejection for an existing,
writable, unlocked job. A bad issuer or expired list with a higher number
must leave the prior valid state usable. Never create a new enrollment
from a denial.

The reader distinguishes an explicit depth-zero certificate withdrawal
from other [OpenSSL verification errors](https://docs.openssl.org/3.5/man3/X509_STORE_CTX_get_error/).
Only for this denial, it separately validates the local leaf's direct
trust path before recording the revision. The second check cannot grant
work. At startup, a revoked coordinator still checks the matching roster,
lock, saved revision and pending record before advancing the existing
job. This path exits before binding a listener.

The [fixed suite](after.log.gz) passed all 26 cases. The
[wrong issuer](crl-local-foreign-root.log) and [expired](crl-local-expired-root.log)
lists, numbered 0x17 and 0x18, both failed. Recovery with 0x12 still
reached the verifier. The [live withdrawal](crl-local-live-root.log)
then blocked publication. [Rollback to 0x12](crl-local-live-rollback-root.log)
failed before listen. In another job [startup withdrawal](crl-local-start-root.log)
blocked admission and [rollback to 0x15](crl-local-start-rollback-root.log)
failed before listen.

This does not provide remote fencing. The operator must still deliver
current full lists and protect the local job directory. Lock contention,
storage failure, an unenrolled job or replacement of the whole directory
can prevent durable continuity. A later valid higher-numbered list is
authoritative. Worker processes have no persistent revision store.
Executable pins change on rebuild. Start a new directory for upgraded
binaries and retain the prior binary set for rollback.

## Reproduction

Use the [hosted pool prerequisites](../../../../tools/cm5-pool/README.md).
Use a fresh CM5_LAB per run. The harness removes disposable keys and
retains process logs. No real deployment credentials are involved.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    timeout -k 10 225 make test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)"
    ASAN_OPTIONS=detect_leaks=0 make test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)" CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make test-host

[Sanitizer run](san.log.gz) and [host suite](host.log.gz) passed.
Leak detection was disabled for the fault-injected process suite.

For the historical failure use a disposable checkout. Keep the new
tests, restore tools/cm5-pool/network.c and revocation.h from ba2eb4d5
and repeat the first test. For the independent historical startup
experiment also apply the [diagnostic patch](restart.patch.gz) with
`gzip -dc restart.patch.gz | git apply` from the repository root using
the appropriate path to the patch. Repeat the test in another fresh lab.

## Other regressions

[Expiry](test-cm5-expiry.log.gz), [membership](test-cm5-members.log.gz)
and [32 network cases](qualification-cm5-network.log.gz) passed. Five
[signed board regressions](native.log.gz) passed with six QEMU Arm
instances, the [same seL4 image](../cm5-padding/images.sha256) and
[rebuilt Linux processes](native.sha256). These cover the existing
board transport. The withdrawal tests above ran on Linux loopback.
Set image to the directory containing the signed loader.elf and agentos.img.

    for target in test-cm5-expiry test-cm5-members qualification-cm5-network
    do
        timeout -k 10 235 make "$target" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    timeout -k 10 500 taskset -c 0-15 make test-cm5-native-pool GUEST_OS=none CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$image" CM5_LAB="$(mktemp -d)"

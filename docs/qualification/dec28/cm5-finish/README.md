# Finish authorization on an established worker connection

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tools](versions) ·
[Worker](../../../../tools/cm5-pool/network.c) ·
[Test](../../../../tools/cm5-pool/test_revocation.h)

A correctly framed finish request could end an authenticated session
without a current credential or policy check. The worker checks tile
execution and TLS writes, but finish performs neither. In the native
gateway it can send an end command to a board. The shared request
reader now calls require_current after validating the frame and before
accepting finish. Denial exits with status 2 before board_finish.
The check samples authority once. It cannot recall a command already
issued or prevent a policy change immediately after the check.

## Reproduction and observations

Six Linux worker processes use mutual TLS, software Vulkan and signed
policy synchronization. Slot zero stops after reading finish. The test
confirms nine verified maps before replacing only that worker's local
file and continuing the process. The five peers must exit successfully.
The coordinator completes in all three cases because finish has no
acknowledgement. Operators must independently confirm board teardown.

The [first regression](before.gz) failed on the exit code
([logs](before-workers.tar.gz)). Adding an explicit acceptance marker
confirmed [the same failure](baseline.gz). In the [baseline logs](baseline-workers.tar.gz),
crl-sync-finish-revoked-0.log records acceptance after map nine.
To repeat in a disposable checkout, remove only the require_current
call for "finish" in network.c and run test-cm5-revoke.

| Slot zero policy at resume | Observed with guard |
| --- | --- |
| Reinstall valid revision 17 | Accepted once, exit 0 |
| Signed list revoking coordinator | Denied, exit 2 |
| Remove local list | Denied, exit 2 |

The [worker logs](after-workers.tar.gz) accompany the [92 passing cases](after.gz).
[Credential expiry tests](expiry.gz), [malformed request tests](requests.gz), [host tests](host.gz) and
[repository policy](policy.gz) also passed.

The [native control](native.gz) used six independent Arm virt QEMU
instances and diagnostic UART gateways. [Logs and image hashes](boards.tar.gz)
cover 144 credited tiles without retry, then another 144 with one retry
after killing board two on map five. [Replay](verify.gz) passed for both. The policy fault ran on Linux workers
only. Board-side denial, physical DMA isolation and VideoCore execution
remain unqualified. This change adds no OS grants.

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md) and
the [Arm build environment](../../runbook.md). Supply fresh private
directories for each run. Adjust CPU affinity for the host.

```sh
set -eu
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for target in test-cm5-revoke test-cm5-requests test-cm5-expiry
do
    timeout -k 10 300 make GUEST_OS=none CM5_LAB="$(mktemp -d)" "$target"
done
timeout -k 15 480 taskset -c 0-7 make -j4 GUEST_OS=none \
    CM5_LAB="$(mktemp -d)" qualification-cm5-native-pool
make test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none policy-check
```

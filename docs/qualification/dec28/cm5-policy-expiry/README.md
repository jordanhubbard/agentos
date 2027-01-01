# Worker expiry during a signed policy check

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Build inputs](versions.txt) ·
[Trust assumptions](../../../TCB.md)

The [network supervisor](../../../../tools/cm5-pool/network.c) used to
check its local certificate and the verified peer chain before consulting
the revocation list. The [list verifier](../../../../tools/cm5-pool/revocation.h)
checks the local leaf, may persist a revision and then checks the peer.
A peer with a valid certificate could pass while the local certificate
had expired during that interval.

## Reproduce the gap

Use Linux with OpenSSL supporting x509 -not_after, the
[pool build prerequisites](../../../../tools/cm5-pool/README.md)
and a private, empty CM5_LAB per target. In a separate checkout at
the revision in versions.txt, apply the decompressed [test patch](probe.patch.gz)
with git apply. Run the expiry target below. Run it again on the
current tree without applying the patch.

```sh
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 350 taskset -c 16-25 make GUEST_OS=none test-cm5-expiry CM5_LAB="$(mktemp -d)"
```

The [harness](../../../../tools/cm5-pool/test_network.c) enrolls six
loopback workers over mutual TLS, using a disposable CA and a real signed
list numbered 17. Worker zero has a seven-second certificate. Only the
test build stops it after its own leaf passes validation inside the first
execution check. The harness requires the stop before expiry and resumes
the worker after expiry. It does not change the system clock.

* Before the fix, [worker zero](before-test-cm5-expiry-0.log) computed
  the tile with status zero, then refused to send it. The
  [coordinator](before-test-cm5-expiry-root.log) retried successfully.
  The [negative test failed](before-test-cm5-expiry.gz) because the
  expired worker had executed the tile.
* After the fix, [worker zero](test-cm5-expiry-0.log) refused execution.
  The [coordinator](test-cm5-expiry-root.log) gave it zero credits,
  retried once and verified nine maps. All [seven expiry cases](test-cm5-expiry.gz)
  passed, including worker, issuer, restore and publication expiry.

The shared TLS session check now samples certificate validity again
after successful signed policy processing. It covers admission, policy
delivery, dispatch, execution, send and result acceptance. A rejected
list still denies the operation. The credential check depends on the
local wall clock. A process can be suspended after the check and
already running work may continue. This does not provide hardware
fencing, continuous authorization or exactly-once execution.
## Regression checks

[Host tests](host.gz), [policy, formatting and reader checks](checks.gz)
and the following pool suites ran on Linux. Each pool target has a
compressed transcript and an exit status beside this file. The quorum
test uses etcd. Adjust CPU affinity and the software Vulkan ICD path for
the host.

```sh
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
cargo test --locked --offline -p xtask --test cm5_six
taskset -c 16-23 make test-host BUILD_TMP_DIR="$(mktemp -d)"
for target in test-cm5-{revoke,members,jobs,requests,same-boot,buffers,deadlines,timeouts} qualification-cm5-{quorum,network}
do
    timeout -k 10 350 taskset -c 26-31 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)" || exit 1
done
```

With the [cross compiler setup](../../dec26/cm5-input/#arm-guest-regression)
and [signed policy test prerequisites](../../dec26/cm5-sync/), run from
the repository root.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export CM5_LAB="$(mktemp -d)"
timeout -k 20 1300 taskset -c 0-15 make -j6 qualification-cm5-six-sync
make GUEST_OS=none qualification-cm5-six-sync-replay CM5_LAB="$(mktemp -d)" \
    CM5_SIX_PROOF="$PWD/docs/qualification/dec28/cm5-policy-expiry"
```

The [live pair](live.gz) and [archived replay](replay.gz) passed.
Each scenario used six QEMU AArch64 seL4 boards with Linux guests
and a separate emulated Linux coordinator on the same host.
[Stale policy](six-stale/result.json) admitted six workers and completed
zero maps when worker 2 rejected revision 17 against its local 18.
[Policy synchronization](six-sync/result.json) verified six stencil
steps over 32,771 points with final sum 4,031,247. The expiry injection
ran on host Linux only. These tests leave physical CM5 networking,
VideoCore execution and native DMA isolation unqualified.

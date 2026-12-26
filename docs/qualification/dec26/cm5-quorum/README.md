# CM5 coordinator admission on Linux, 2026-12-26

[Criteria before implementation](criteria.txt) and
[operator procedure](../../../../tools/cm5-pool/README.md).
Use an empty absolute scratch directory for each trial with etcd and
etcdctl 3.5.16, OpenSSL, Rust, SPIR-V tools and Mesa lavapipe installed.

```sh
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 350 taskset -c 8-15 make qualification-cm5-quorum GUEST_OS=none CM5_LAB="$(mktemp -d)"
```

Adjust affinity and ICD path to the host. The target provisions temporary
keys and three loopback voters. The [first trial](q1.log) passed.
After tightening grant parsing, bounding the child and adding denial
checks, [trial two](q2.log) and [trial three](q3.log) both passed.
All three selected the left contender. The following logs are from trial two.

* Separate mTLS principals and checkpoint directories shared one issuer
  grant. [Left](left.log) verified nine maps with six workers.
  [Right](right.log) exited before listening.
* [Read-only observer](observer.log), [omitted profile](omitted.log),
  [wrong mode](wrong-mode.log), [future](future.log) and
  [stale](stale.log) attempts failed. The test also denies an issuer
  write by a contender.
* After all processes exited, the issuer rotated the grant.
  [Recovery](resume.log) verified all 162 tiles with zero pending.
  [Replay](reuse.log) failed and the original nonce remained unchanged.
  [Losing two voters](minority.log) prevented a third authorized epoch.

The quorum test used one host and software Vulkan. It assumes trusted
contenders and an independent issuer. It covers neither physical CM5
performance nor automatic fencing. The mixed QEMU regressions exercise
the existing CPU profile without quorum admission.

Regression commands and compressed output (GUEST_OS=none, fresh labs)

* [Host checks](host.log.gz) passed with `make test-host`.
* [65 cases](reg.log.gz) passed with `make test-cm5-jobs test-cm5-revoke`.
* [48 cases](net.log.gz) passed with `make test-cm5-members test-cm5-buffers qualification-cm5-network`.
* [Two seven-boot runs](mixed.log.gz) passed with `make qualification-cm5-mixed`
  using GCC 15 and the 7.0.0-14-generic x86 kernel. See the pool
  instructions for the required sysroot and kernel overrides.

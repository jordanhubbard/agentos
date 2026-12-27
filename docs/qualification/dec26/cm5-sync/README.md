# Signed policy delivery across six Arm worker links

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions](versions.txt) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#optional-map-boundary-distribution)
· [Trust boundary](../../../TCB.md)

## Version 3 protocol

The [coordinator](../../../../tools/cm5-pool/network.c) negotiates a
distinct version in the existing mutual TLS hello and welcome. It reads
one full DER list per map and verifies it for the coordinator and six
worker certificates before sending the same snapshot to every slot.
No new listener or file service is exposed. After admission the normal
pool_map call performs this exchange before restore or dispatch,
including maps where cached tiles might satisfy all requests.

The Linux lab uses the existing little-endian 32-bit word convention.
A control frame consists of six words followed by the DER bytes.
The words are zero, 0x43524c33, byte length from 1 through 65536,
nonzero increasing map number, assigned slot and zero. All-zero words
still mean finish. The acknowledgement is 44 bytes containing the tag,
map number and slot followed by the 32-byte SHA-256 digest of the exact
list. The coordinator matches these fields against the TLS connection
and snapshot. It aborts on a missing slot, bad reply, network deadline
or revision change observed during the exchange. There is no retry
or fallback to v2 for failed policy delivery.

The [worker](../../../../tools/cm5-pool/revocation.h) checks the
operator's local file independently of the received snapshot. Both
must authorize the two certificates. Each has its own revision and
digest history. A valid received list older than the local one is
refused, as is an equal number with different contents. Authorization
is repeated at execution and send boundaries. A request for a map
without a matching update cannot start work. The coordinator keeps
its own existing checks at dispatch, receipt and acceptance.

Updates do not overwrite worker files. An already withdrawn worker
may be denied at the coordinator before a list can be delivered to
it. Acknowledgements do not prove a malicious endpoint applied policy.
Unreachable workers, restarts, concurrent operator changes, wall clock
trust and recall of data already issued require separate handling.
This is a fail-closed exchange at each map boundary, with no atomic
cluster-wide update or durable worker rollback protection.

## Reproduction

Use the [six-board lab setup](../cm5-guest-crl/#reproduction) with
the pinned Ubuntu Arm kernel, four-board SDK, cross toolchain, private
build tree and disposable credentials. The relay links use private
Unix sockets. Each worker runs one Linux guest behind a separate QEMU
Arm seL4 VMM with emulated virtio networking. The seventh Arm Linux
machine runs the coordinator. The test coordinator alone stages list
18 for replacement on map 2. The lab hook is excluded from normal
pool builds. Do not publish initramfs files or keys.

```sh
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 20 1050 taskset -c 0-15 make -j6 qualification-cm5-six-sync
make GUEST_OS=none qualification-cm5-six-sync-replay
make GUEST_OS=none qualification-cm5-six-rotate-replay qualification-cm5-six-crl-replay qualification-cm5-six-deny-replay qualification-cm5-six-replay qualification-cm5-six-icd-replay qualification-cm5-six-schedule-replay qualification-cm5-six-integrity-replay policy-check
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for suite in revoke members requests
do
    make GUEST_OS=none "test-cm5-$suite" CM5_LAB="$(mktemp -d)" || exit 1
done
make test-host
```

## Observations

[Launch extracts](launch.txt) retain line numbers from the final Make
run. Both jobs used the same [worker binary](six-sync/binaries.sha256)
and [init](six-stale/binaries.sha256). An earlier development pair
also passed. The later host negative tests changed the ARM build digest,
so only the repeated final pair is used here. It matched a separate
rebuild of the pool executable.

* In [six-stale](six-stale/6.log.gz), all six joined. [Slot 2](six-stale/2.log.gz)
  had list 18 and refused the coordinator's 17. No first map was
  published. The coordinator reported the missing acknowledgement
  from slot 2 and all seven processes exited 2.
* In [six-sync](six-sync/6.log.gz), all workers started with 16,
  applied 17 for the first map and 18 for the five subsequent maps.
  Across 36 worker acknowledgements the six stencil steps verified
  all 144 tiles with zero retries. All seven exited 0.

The [checker](../../../../xtask/tests/cm5_six.rs) required 14 distinct
boots, matched worker logs with the VMM console responses and rejected
altered list, slot, refusal and publication records. It trusts the
coordinator logs for the digest check. The [replay run](reg.log.gz)
passed 20 test invocations across fixtures, including both new cases,
and policy validation. The [standalone test](unit.log.gz) runs two
tests by default and skips the 12 capture tests until fixtures are set.

The [host revocation suite](delivery.log.gz) passed 42 cases, including
13 for v3. [Selected messages](sync-events.txt) include a signed list
revoking worker 0, delivered by an instrumented sender over TLS. The
worker refused that map, as it did for foreign, expired, damaged,
trailing, conflicting and older lists. Missing acknowledgements and
changes to the map, slot or digest blocked dispatch. Mixed v2 and v3
membership failed. The valid host run completed nine maps. The
[membership](members.log.gz), [request](requests.log.gz) and
[host regression](host2.log.gz) suites passed. These observations
cover hosted Linux workers and CPU computation on emulated boards.
They establish no physical CM5, VideoCore, DMA or native admission claim.

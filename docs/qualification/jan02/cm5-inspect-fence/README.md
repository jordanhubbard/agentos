# Reconcile a CM5 fence record after an uncertain submission

[Acceptance criteria](criteria.txt) · [Operator procedure](../../../../tools/cm5-pool/README.md#reconcile-an-uncertain-fence-submission) · [Base](base) · [Toolchain](versions) · [Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

The [conditional write](../cm5-fence/) refuses exact repeats. Failure can
return the expected active ID even if the fence conflicts. Compare the
[conflict](original/read-conflicting-fence.reply) with the
[absent fence](original/read-absent-fence.reply). The operator needs a
positive observation before relying on the recorded assertion.

The new read compares both values in one authenticated etcd transaction
using the existing fencer role. Only the success branch returns the fence.
Both branches use get. The CLI validates the supplied request or handoff
chain before deriving the allocation ID. It checks exact etcdctl 3.5.16
text including both newlines around the empty line and the final newline.
Each read in the fixture compares the entire quiescent cm5/ key and value
listing before and after. This comparison does not establish revision
identity or exclude a concurrent change followed by restoration.

## Reproduction

Use [mixed lab prerequisites](../../dec31/cm5-atomic/#reproduce) with
three TLS etcd voters on one host, RBAC, six four-vCPU Linux workers
(three Arm TCG, three x86 KVM) and software Vulkan. Use disposable labs
and fresh credentials. The CLI and host tests can run without a live fleet.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none test-cm5-reserve
taskset -c 24-31 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
for scenario in confirm-lists restart-eight; do
    /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
        "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
```

The test process saves write stdout for a separate audit and ignores
the verdict during recovery. This exercises uncertainty at the caller,
without injecting a transport outage. Replay verifies the original
write responses independently and compares generated transactions with
the submitted inputs. Only public test requests and selected receipts
are retained. Each fresh run generates different identities.

A trusted operator must establish and maintain independent exclusion.
The observation does not authenticate a saved file, stop a worker,
prove freshness, or grant permission to run. The trusted fencer can
still directly write its one key. Native authority, DMA, physical
fencing and VideoCore remain open.

## Observed results

* [Original](original/quorum.gz) passed in 21.57 s. It rejected a
  conflict and an absent fence, confirmed the original assertion and
  retained seven starts on retirement.
* [Eight handoffs](eight/quorum.gz) passed in 48.46 s. It repeated those
  three checks, refused both a predecessor fence and an inactive original,
  confirmed the last successor and refused the same assertion after
  retirement. The ninth handoff was refused. Retirement retained 14 starts
  and left zero holds. The archived handoff.json is unstarted.json-8.
* Across these tests ten inspections yielded three positive observations.
  Times are Rust test durations, including guest work. They do not measure
  a single quorum read. The final replay matched all ten reads and three
  associated writes. The live fixture used the library transaction builder.
  After seeing that ordinary failure replies exceed the success length,
  the offline CLI check was bounded at 256 bytes to report them as
  unconfirmed. Exact success matching and live transactions stayed unchanged.
  The final test-cm5-reserve run passed one library and 15 CLI tests.
  Both test-host runs passed with 760 focused passes and 217 ignored.

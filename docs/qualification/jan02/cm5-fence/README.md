# Conditional CM5 fence records

[Criteria](criteria.txt) · [Parent](base) · [Tools](versions) · [Operator procedure](../../../../tools/cm5-pool/README.md#record-an-independent-fence) · [Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

The prior operator path used an unconditional put. A delayed request
could overwrite the assertion for a successor, preventing its retirement.
Existing retirement already checks the active ID and fence. We found no
evidence here of two owners running from such a retry.

The new CLI operations generate one etcdctl transaction. Both compare the
exact active job. The original requires an absent fence and each recovery
requires its immediate predecessor's ID. The only possible write is the
current ID to this job's fence. Failure reads the job and can show the
expected active ID even when the fence conflicts. See the [conflicting
reply](original/fence-conflict.reply). Existing job, checkpoint, allocation
ID and grant formats are unchanged.

This is protection against stale submissions through the tool. The
separate trusted fencer can still issue arbitrary writes to that exact key.
It now needs read permission on that fence and the exact job. The issuer
still cannot write the fence. Confirm exclusion of all writers independently
before recording it. A record cannot stop a worker or exclude DMA.

## Reproduce

Follow the [mixed lab setup](../../dec31/cm5-atomic/#reproduce). Use three
local TLS etcd voters with RBAC and six disposable Linux QEMU workers on
one host, three Arm TCG and three x86 KVM. Each run needs fresh private
storage. Never publish the generated keys. Only the disposable test
administrator inserted and removed a conflicting assertion.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
make GUEST_OS=none test-cm5-reserve
taskset -c 24-31 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
for scenario in confirm-lists restart-unstarted restart-partial restart-eight; do
    /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
        "qualification-cm5-fleet-$scenario" CM5_LAB="$(mktemp -d)"
done
```

Compare saved requests to the actual transactions offline. For example

```sh
set -eu
e=docs/qualification/jan02/cm5-fence
tool=_build/cargo/debug/agentos-cm5-reserve
tmp=$(mktemp -d)
"$tool" record-fence <"$e/original/reservation.json" >"$tmp/first"
gzip -dc "$e/original/fence-original.txn.gz" | cmp - "$tmp/first"
"$tool" record-fence-resumed <"$e/chain/unstarted.json" >"$tmp/last"
gzip -dc "$e/chain/fence-resumed.txn.gz" | cmp - "$tmp/last"
```

## Results

The baseline passed 12 CLI tests and refused record-fence. The new build
passed 13 CLI tests and the issuer unit test. Host checks passed including
759 focused xtask tests with 216 ignored. Test logs and return codes are
alongside this report. Each fleet directory retains the actual transactions,
replies and compressed quorum transcript. The fixture checks the complete
cm5/ key and value listing before and after every refused fence while
quiescent. It also checks denial of writes to the job, grant and another
job's fence using the fencing credentials.

| Run | Accepted assertions | Refused assertions | Retained starts after retirement | Observed crash to coordinator exit |
|---|---:|---:|---:|---:|
| [Original](original/) | 1 | 3 | 7 | No coordinator crash |
| [Unstarted replacement](chain/) | 3 | 6 | 14 | 23.416 s |
| [Partial replacement](partial/) | 3 | 6 | 18 | 26.474 s |
| [Eight handoffs](eight/) | 9 | 6 | 14 | 27.764 s |

All four completed with no remaining holds. Original verified two maps
across six distinct boots. Each run rejected a conflicting assertion,
a different active ID with the fence absent, and an exact repeat.
Each recovery also rejected a delayed original transaction after a
successor recorded its fence, a repeated final assertion and a submission
after retirement. Multiple comparisons can fail in those last cases.
The partial run retained a start for the interrupted coordinator and
three of its workers. The longest run refused a ninth handoff.

All 16 successful transaction inputs matched CLI generation from the
retained requests byte for byte. The timing column gives individual
fixture observations including restart work. It cannot predict physical
recovery times. This was software Vulkan. Local seL4 admission, physical
fencing, DMA and VideoCore remain unqualified.

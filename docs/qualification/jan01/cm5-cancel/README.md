# Recover a lost pre-start cancellation reply

[Criteria](criteria.txt) · [Parent](base) · [Versions](versions) ·
[Procedure](../../../../tools/cm5-pool/README.md#lost-cancellation-reply) ·
[Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

The issuer shares terminal reads for retirement and cancellation.
Both require the matching job record and absence of fourteen resource
keys. Retirement requires the exact fence and retains starts.
Cancellation requires no fence and seven absent starts. The issuer
does not modify the original cancel transaction.

## Reproduce

Use the [mixed fleet prerequisites](../../dec31/cm5-atomic/#reproduce)
including the pinned inputs, private scratch, KVM and loopback ports.
Keep lab credentials private. Run serially.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    make GUEST_OS=none test-cm5-reserve
    timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
        qualification-cm5-fleet-confirm-lists CM5_LAB="$(mktemp -d)"
    taskset -c 16-23 make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

## Observations

* The [baseline](base.gz) passed eleven CLI cases and
  [refused the new command](before.gz). The first [CLI](pilot.gz) and
  [fleet](live.gz) builds failed with E0716. Binding the allocation
  ID for the lifetime of the inspection closure fixed both.
* The [mixed run](mixed.gz) used three TLS etcd voters. The fixture
  ignored the [cancel verdict](cancel.log) and submitted a fresh
  [query](inspect-cancelled.txn.gz) against the [race winner](cancelled.json).
  [Success](inspect-cancelled.log) required an exact record.
  The [quorum transcript](quorum.gz) shows refusal while active,
  with a worker start, fence, tenant hold or coordinator grant,
  then success after removing injected conflicts. Each observation
  compared the quiescent keyspace before and after. Only the disposable
  test administrator inserted or removed conflicts.
* A [later reservation](cancel-reused.log) blocked confirmation even
  with the matching cancelled value. Six distinct x86 KVM and Arm TCG
  Linux boots verified two maps with software compute. All six
  confirmed completion. The later job retired with seven retained starts.
* [Host](host.gz) passed including 755 xtask tests with 215 ignored.
  [CLI](cli.gz) and [final fixture replay](final.gz) passed twelve cases
  each. The last run shares one compressed fixture reader across eight
  transaction comparisons and checks a changed epoch and malformed replies.
  The fleet exercises the issuer library directly. CLI dispatch and
  archived reply checks run separately.

This requires trusted fresh output and intact quorum history. It does
not prove a physical fence, native seL4 admission, DMA isolation or
VideoCore operation.

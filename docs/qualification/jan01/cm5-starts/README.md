# Read participant starts before CM5 recovery

[Criteria](criteria.txt) · [Base](base) · [Versions](versions) · [Operator procedure](../../../../tools/cm5-pool/README.md#recover-the-participant-mask) · [Issue 516](https://github.com/jordanhubbard/agentos/issues/516)

The previous recovery harness supplied a fixed worker mask based on the
scenario. The issuer now reads the seven start keys from a single active
transaction and uses the observed mask and coordinator bit in the next
request. The scenario still independently requires the expected participants.
The test compares the quiescent store before and after inspection. These
administrative reads contribute no bits to the result. Fencing, checkpoint
validation, rechecking every start and retiring holds remain separate.

## Reproduce

Use the [mixed fleet prerequisites](../../dec31/cm5-atomic/#reproduce)
on Linux with KVM, private scratch and loopback. Keep the disposable test
credentials private. Run serially because the scenarios share ports.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    for mode in restart-partial restart-repeat restart-eight confirm-lists; do
        lab=$(mktemp -d)
        /usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
            "qualification-cm5-fleet-$mode" CM5_LAB="$lab"
    done
    make GUEST_OS=none test-cm5-reserve
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Each Make run has a compressed transcript and exit status. Quorum logs
contain the live observations from three TLS voters and six QEMU workers
under x86 KVM and Arm TCG. Directories contain selected public request
inputs, compressed transactions and exact replies.

## Evidence

The [old CLI](before.gz) refused inspect-starts. An initial
[pilot](pilot-quorum.gz) failed because the previous single-job checker
rejected the seven range separators in a successful empty observation.
The [format probe](format/) captured empty and full ranges without
decoding them. Only the subsequent runs used the new checker.

* [Partial](partial-quorum.gz) observed the coordinator and slots 0–2
  (mask 7). The third allocation spent all seven grants. Retirement
  retained 18 start keys and released all holds.
* [Repeat](repeat-quorum.gz) observed a coordinator and all slots (63)
  before the second transfer. Retirement retained 21 starts and released all holds.
* [History limit](eight-quorum.gz) checks empty intermediate epochs,
  refuses a ninth handoff and checks the final full allocation.
* [Initial allocation](basic-quorum.gz) exercises empty and full reads
  without handoff. Pausing quota produces a [failed transaction](partial/snapshot-paused.log)
  even while the job ID remains active.

The [CLI tests](cli.gz) replay the partial fixture byte for byte and
exercise all 128 presence combinations synthetically, plus malformed,
oversized and symlink replies. [Host suite](host.gz) passed with 737
xtask library tests and 207 ignored. Observations require a trusted
fresh capture. No physical fence, native seL4 authority, DMA protection,
VideoCore execution or real CM5 installation was tested.

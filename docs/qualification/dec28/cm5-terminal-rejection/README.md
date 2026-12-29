# Retire the TLS worker on terminal compute rejection

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base commit](base) · [Inputs](versions) ·
[Trust boundary](../../../TCB.md)

## Reproduction of the gap

After a successful full Vulkan probe, a worker could report a failed
computation and still consume another assignment from the same TLS
session. The usual coordinator aborted on status 1. The worker depended
on that cooperation to stop.

The [fault build](baseline.patch.gz) uses three Arm virt TCG and three
x86 KVM Linux guests, three etcd voters, per-slot starts, signed policy
and a TLS coordinator on one Linux host. It changes the Vulkan loader
path inside slot 2 for the first compute tile only. No driver files
are modified. After the child exits, the supervisor restores the
original path before reporting failure. The test coordinator deliberately
submits another canonical range with the correct input. The initial
range starts at 16,384 and the next starts at zero. Each spans 8,192
words. The second range does not overlap an earlier range on slot 2.

The [original Arm worker](baseline-arm2.gz) logged the Vulkan instance
failure, restored the path and dispatched the second range. The
[coordinator](baseline-coordinator.gz) received success for that request.
The [baseline harness](baseline.gz) also reached its 45-second exit
deadline. The relay can keep a transport open after coordinator exit.

## Correction

The [worker](../../../../tools/cm5-pool/network.c) sends a refusal
without data, unmaps the page, attempts one TLS close notification,
drops the connection and exits with status 2. The coordinator records
the slot, map, offset and attempt and tries one nonblocking close
notification on each other live TLS session before aborting. A failed
send can obscure the refusal. Lost receipts still follow the existing
retry policy for pure work. Notifications do not prove remote teardown.
A compromised coordinator can continue talking to other workers.

The [first corrected run](fixed.gz) passed. The [stricter repeat](verified.gz)
checked that every guest passed its probe, applied both policies,
used a distinct boot ID and exited with status 2. The
[affected guest](verified-arm2.gz) failed instance creation and
retired without a dispatch. The [coordinator](verified-coordinator.gz)
received no second receipt. It verified all 196,608 CPU pixels and
published no compute result. See also [Arm 0](verified-arm0.gz),
[Arm 4](verified-arm4.gz), [x86 1](verified-x86-1.gz),
[x86 3](verified-x86-3.gz) and [x86 5](verified-x86-5.gz).

The [normal control](normal.gz) passed both maps with 24 credited
Vulkan tiles and zero retries. The [VM-loss control](cut.gz) interrupted
a partial reply, retried once and credited 24 of 25 dispatches. Both
maps verified. The rebooted guest could not reuse its start.
[Host tests](host.gz) and the [xtask
library](lib.gz) passed with 647 library tests and 97 ignored. The
mixed scenarios explicitly run their respective ignored tests.
These are hosted software Vulkan observations. They cannot establish
VideoCore behavior, DMA protection or physical device removal.

## Repeat

Follow the [mixed fleet setup](../cm5-fleet-vulkan/#run). Use a private
directory per run. Keep certificates, keys, initramfs and checkpoints
inside the lab. The Make targets compile the fault paths only in the
test binaries. The recorded guest runs used host CPUs 0–23.

    umask 077
    export TMPDIR=/var/tmp
    for case in device-loss vulkan cut
    do
        timeout -k 10 380 taskset -c 0-23 make GUEST_OS=none "qualification-cm5-fleet-$case" CM5_LAB="$(mktemp -d)" || exit 1
    done
    cargo fmt -p xtask -- --check
    cargo test --locked --offline -p xtask --lib
    make test-host BUILD_TMP_DIR="$(mktemp -d)"
    make GUEST_OS=none policy-check

For the old behavior use a separate checkout at base. Apply the
decompressed baseline.patch.gz with git apply and run the device-loss
case alone. Inspect the coordinator and arm2 transcripts in the lab's
race directory even when the process deadline fails. The patch only
introduces the test. Keep this failure separate from the fixed runs.

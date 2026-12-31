# Arm management command receipts · #468

[Criteria](criteria.txt) · [Base](base) · [Client](../../../../tools/management/node.c) · [Protocol](../../../../kernel/agentos-root-task/include/contracts/arm_port.h)

## Reproduced failure

The helper previously accepted any result matching version, sequence
and XOR. For a request to start worker 1 in epoch 1 it returned
[exit 0](bad-grant.rc) and [reported worker 2 active](bad-grant.log).
The [fixed client](fixed.log) rejects the same frame with exit 1,
no stdout and no retry. The [fixture](wire.txt) is a component test.
It does not claim that seL4 sent this contradictory reply.

To reproduce on Linux, use each source revision and a new private
directory. Change only the lock and control paths in a test copy.
An eight-byte write precedes a 39-byte read. The response contains
version 1, sequence 1, GRANTED, active 2, epoch 1, zeros and XOR 7.

    dir=$(mktemp -d)
    sed -e 's|"/run/node.lock"|"lock"|' -e 's|"/dev/aos-control"|"wire"|' tools/management/node.c >"$dir/helper.c"
    cc -I kernel/agentos-root-task/include/contracts -Wall -Wextra -Werror -O2 "$dir/helper.c" -o "$dir/helper"
    (cd "$dir" && truncate -s 47 wire &&
     printf '\001\001\004\002\001' | dd of=wire bs=1 seek=8 conv=notrunc status=none &&
     printf '\007' | dd of=wire bs=1 seek=46 conv=notrunc status=none &&
     ./helper 1 start 1 1)

## Receipt semantics

The [admission service](../../../../boards/rpi5/admission.c) retires each
of two workers at most once. The epoch starts at one and advances once
per retirement. No retired worker may be active. The [port](../../../../boards/rpi5/port.c)
queries STATUS separately after dispatch. A live START confirmation requires
the requested worker and epoch in that snapshot. A confirmed STOP
requires an idle slot, the requested retirement bit and the next epoch.
A fault between START and STATUS may retire a worker before observation.
An idle snapshot with the requested retirement bit and next epoch
now emits retired_on_start=true and exits 4. The wire result remains
GRANTED for dispatch, but this is not a live worker. Do not restart it.
Other mismatches cannot establish that execution never started.

Use canonical decimal arguments from 1 through 255. Signed and padded
spellings now exit 2 before control I/O. Valid refusals still exit 3.
Frame errors, wrong sequence and final-sequence START refusal require
zero state and counters. On uncertain results stop issuing commands,
retain the transcript and follow the existing fencing and recovery
procedure. Never resend the command or guess the next sequence.

These checks constrain one snapshot. A coherent substituted frame
can still pass. XOR provides no authentication, and SSH authenticates
the management VM. The private control link and management root remain
trusted. Neither counter values nor the target's physical identity are
attested. Arm virt uses a separate pinned runtime image after the Pi
disk rehearsal. It cannot establish a Pi firmware boot or continuity
from that installed disk to a running cluster member.

## Validation

    make GUEST_OS=none test-management-node
    make GUEST_OS=none test-management-node CC='clang -fsanitize=address,undefined -fno-sanitize-recover=all'
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
    MGMT_PROFILE=compact MGMT_RESULT="$(mktemp -d)/result" make GUEST_OS=none qualification-management

Use the [private management prerequisites](../compact-media/).
The [decoder suite](node) and [sanitizers](sanitized) passed, including
all eight reachable snapshots, wire result values, terminal sequence
and error payload mutations. [Host tests](host.gz) passed with 666
focused tests and 152 ignored. These changes affect the management
helper and tests only. No seL4 image change or OS gate claim.

### QEMU regression

The [first management run](full.log.gz) returned Make 2 after [eight
requests plus the replay](first.jsonl). The first validator required
every successful START to show an active worker. It rejected the second
worker's response. That worker [deliberately writes outside its
page](../../../../boards/rpi5/admission.c). The existing
[UART test](../../../../xtask/src/qualification/arm/port.rs) allows
the worker to fault before or after initial observation. The failed
helper printed no decoded frame, so its exact reply was not recovered.

The revised test sends START once, observes the fault marker on the
separate diagnostic stream, then requires idle status at epoch three,
both retirement bits and final counters. It rejects an active worker
other than the requested one, any changing first-worker counters after
the fault, or any post-retirement grant of worker reuse. This test
does not qualify counter truth under a compromised control channel.

[Final host regression](final-host.gz) passed with 666 focused tests
and 152 ignored. In the [SSH requests](node.jsonl), the four malformed
commands were rejected before sequence one. Worker 1 reached 15,378
progress events before STOP. Reusing sequence six returned no state.
Reusing the retired worker at epoch two was refused. The [serial
transcript](arm-runtime.console.gz) shows worker 2 resumed and then
retired on the cross-write fault. Its START returned the newly
distinguished immediate-retirement snapshot. Sequences 10 through 13
retained exactly the four counters [15378, 1, 15382, 3], idle state,
epoch three and retirement mask three. STOP of the retired worker and
a further START at epoch three were both refused.

The [full management rerun](final.log.gz) passed both reenrollment
and the [four-role test](result.json) in 133.81 seconds.

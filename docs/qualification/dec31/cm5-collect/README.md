# Reject superseded CM5 work at collection · #516

[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Launcher](../../../../tools/cm5-pool/launch.c) ·
[Trust boundary](../../../TCB.md)

## Reproduction and fix

A tile could have a valid launch, request snapshot, completion and
output but no current admission. At the local launcher API, leave a
successful child waitable via waitid with WNOWAIT, change the board
reservation or repeat readiness, then call collect_tile. The test
requires a clean child exit, completion word and correct result data
before moving the boundary. The original launcher returned success
for all four [CPU challenges](before-affinity.gz) and a [software
Vulkan tile](before-probe-binding.gz) after identical re-admission.
This is a local API fault injection. No remote trigger or incorrect
arithmetic was established.

The supervisor now advances a private 64-bit generation before every
readiness attempt, including rejected inputs. To prevent wraparound, exhaustion terminates
the supervisor. All hardware-mode and compute
tiles retain their launch generation. A timely, clean, completed
result needs that generation and owner at collection. Hardware-mode
results, including readiness itself, also require the original board
socket cookie and supervisor PID. The private handle survives a
pending poll. Failure returns ordinary rejection (1), so the scheduler
cannot treat stale success as a retryable worker death. Existing
expired, incomplete, changed-request and signal paths keep precedence.

This assumes one trusted supervisor serializing the calls. Software
CPU-only tiles still require no admission. The check cannot detect
temporary changes reversed before observation or recall side effects.
It does not authenticate callbacks or replace application verification.
Rebuild every local consumer of worker.h together and refresh pins.
Shared work pages and remote formats are unchanged.

## Evidence

The [CPU test](../../../../tools/cm5-pool/test_affinity.c) holds an
exec'd worker on a pipe to force a pending poll. After releasing it,
the unchanged control succeeds. A replacement socket at the same
descriptor number, rejected probe, software re-probe and identical
hardware re-probe each invalidate the completed tile. A test-only
linker wrapper calls real waitpid and replaces the socket after a
successful hardware-mode CPU probe exits but before the launcher
returns. Readiness then fails. This test exercises Linux four-CPU
affinity and socket ownership without a physical GPU.

The [compute test](../../../../tools/cm5-pool/test_probe_binding.c)
refuses the first dispatch after readiness is renewed, then accepts a
fresh tile under the new admission. [Final focused run](final-focus.gz)
passed these tests normally and with ASan and UBSan, including the
page-size test under sanitizers. Leak detection was disabled.
[Earlier](after-affinity.gz) [checks](after-probe-binding.gz) preceded
the pending-poll and probe socket injections. [Focused](focused.gz)
and [sanitized](san.gz) runs preceded extra stdin handling in the test.

The [first pool aggregate](pool.gz) failed. The [compute denial
log](pool/compute-deny.log) contained only the cleanup line. The
[rank group exited 2](pool/compute-deny.log.rc) and the [output
hash](pool/hashes) matched zero. Neither proves the intended denial.
The publication fixture now opens the existing append-only rank log
directly for diagnostic output, avoiding dependence on Hydra forwarding
at abort. This test build does not enable the other fault hooks.
The [rerun](aggregate.gz) captured the [required denial at tile
24](aggregate/compute-deny.log), checked the [unchanged output](aggregate/hashes)
and passed all 12 MPI binding cases and 10 scenario checks.
The [TLS network suite](network.gz) passed 38 scenarios including
[five-worker admission refusal](missing-root.log). The [host suite](host.gz)
passed with 669 focused tests and 154 ignored.

## Reproduction

Use the [host dependencies](../../../../tools/cm5-pool/README.md)
and the [private MPICH setup](../../dec29/cm5-claim-owner/) if needed.
Each CM5_LAB must be a fresh private directory. For the negative
control only, restore launch.c and worker.h from the recorded base
in a disposable checkout of this revision. Run test-cm5-affinity
and test-cm5-probe-binding separately. Expect Make exit 2 on stale
success in each. The first control preceded the pending-poll and
probe socket additions. For the corrected tree run

    ulimit -c 0
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    CM5_LAB="$(mktemp -d)" taskset -c 24-31 make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding
    ASAN_OPTIONS=detect_leaks=0 CM5_LAB="$(mktemp -d)" taskset -c 24-31 make GUEST_OS=none test-cm5-affinity test-cm5-probe-binding test-cm5-page-size CM5_NET_CC="gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer"
    CM5_LAB="$(mktemp -d)" taskset -c 0-15 make GUEST_OS=none qualification-cm5-pool
    CM5_LAB="$(mktemp -d)" taskset -c 16-31 make GUEST_OS=none qualification-cm5-network
    CM5_LAB="$(mktemp -d)" taskset -c 16-23 make GUEST_OS=none test-cm5-requests
    taskset -c 24-31 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [requests suite](requests.gz) passed nine cases including
execution and request deadlines. Use the [mixed QEMU commands](../../dec30/cm5-key-prompt/#mixed-linux-regression)
with the two recorded kernel inputs and isolated networking.
These tests make no native seL4, DMA, physical board or GPU claim.

## Mixed Linux deployments

Each deployment used a separate x86-64 coordinator, three x86-64
workers and three Arm workers under QEMU TCG. The [first command](guests.gz)
passed [software Vulkan](guests/mixed-vulkan/6.log.gz) and [worker loss](guests/mixed-vulkan-loss/6.log.gz).
Both checked 196,608 pixels with zero errors. The second discarded
16,404 partial bytes and retried once.

The same command then failed in the [CPU test](guests/mixed/result.json).
[Slot 3](guests/mixed/3.log.gz) recorded only QEMU termination at
timeout. Its kernel and init progress are unknown. The [coordinator](guests/mixed/6.log.gz)
reported SIGALRM at the 90-second link barrier and exit 99 before any
map. Make reported Error 124 inside the 120-second per-VM wrapper.
The command exited 2 before attempting CPU loss. Preserve this as
an unresolved boot or rendezvous failure. Nothing in the capture
establishes the underlying cause.

A [fresh retry](cpu-repeat.gz) ran qualification-cm5-mixed alone with
the same deadlines and CPU masks. The [worker pins](cpu-repeat/mixed/pins)
match the [failed attempt](guests/mixed/pins). Credentials and boot
IDs were fresh. [Normal CPU](cpu-repeat/mixed/6.log.gz) and
[CPU loss](cpu-repeat/mixed-loss/6.log.gz) each verified six steps on
32,771 points and final sum 4,031,247. CPU loss discarded 2,752
partial bytes and retried once at map five. These successful runs
leave the earlier intermittent startup failure unresolved.

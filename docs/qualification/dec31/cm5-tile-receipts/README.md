# Bind ordinary CM5 tile completions to the launch request · #516

[Criteria](criteria.txt) · [Base](base) · [Launcher](../../../../tools/cm5-pool/launch.c) · [Fault injection](../../../../tools/cm5-pool/compute.c)

## Failure and correction

The six-rank [control](published.log) changed the local attempt number
in rank 5's shared page after real software Vulkan work and completion.
The supervisor sent a successful receipt from its original MPI header.
Every answer was numerically correct. The application verified 24 tiles
and published 393,210 words. The [rank group exited 0](published.rc)
and the [new test failed](before.gz) because it expected rejection.
This demonstrates acceptance of inconsistent request metadata. It does
not demonstrate publication of wrong numbers.

The supervisor now saves the original request up to the completion word
and exactly the active shader bytes before fork. A nonblocking pending
poll retains ownership. After a timely clean exit it checks completion,
compares the request using the private length and releases the copy.
A forged shared probe flag cannot select the readiness path. The
[existing probe check](../../dec30/cm5-probe-receipt/) still allows
device identity to be returned by a probe. Late results and signals
retain their earlier policy. No on-wire or shared page layout change.
Rebuild hosted binaries and refresh executable pins together.

The comparison detects differences present at reap. It cannot authenticate
a hostile child, detect restored mutations, or prove GPU execution.
The supervisor, worker executable and OS remain trusted. Result data is
mutable by design and still requires independent application verification.

## Tests

* The [aggregate](aggregate.gz) passed with all 12 MPI binding checks,
  ordinary output and failure cases including signal, stop, late exit and
  exhausted retry. [Earlier separate run](pool.gz) also passed. See
  [tool versions](versions).
* [MPI rank 5](mpi/receipt-attempt.log) and [rank 0](mpi/local-attempt.log)
  returned status 1 at offsets 81920 and 0 respectively. Rank 5 also
  rejected changes to shader contents, byte count, mode, stage, probe
  flag, supervisor and device. Each test compares the entire output
  file with the original zero image after MPI abort. [All receipts](mpi/).
* The [network regression](network.gz) passed all 38 scenarios,
  including a missing worker, paused peer and degraded membership.
* The TLS [CPU worker](receipt-attempt-1.log) refused the changed
  attempt at offset 4 and retired. Its [coordinator](receipt-attempt-root.log)
  aborted map 1 without publishing or retrying. [Request suite](requests.gz)
  passed nine cases including stopped execution and fragmented input.
* [ASan and UBSan](san.gz) passed the MPI, probe and page tests with
  leak checking disabled. The [page test](leaks.gz) also passed with
  leak checking enabled. [Host suite](host-final.gz) passed with 667
  focused tests and 153 ignored.
* [Four Linux QEMU runs](guests.gz) each used three AArch64 workers,
  three x86-64 workers and an x86-64 coordinator. [CPU](mixed/6.log.gz)
  and [loss](mixed-loss/6.log.gz) both finished six steps with sum
  4,031,247. [Software Vulkan](mixed-vulkan/6.log.gz) and its
  [loss case](mixed-vulkan-loss/6.log.gz) verified 196,608 pixels
  with zero errors. The two interrupted transfers discarded 2,752
  and 16,404 bytes respectively before retry. These runs exercise
  normal recovery separately from the host-side corruption injections.
  They cannot establish native seL4, VideoCore, DMA or physical fencing.

## Reproduction

Use the [hosted dependencies](../../../../tools/cm5-pool/README.md)
including MPICH, Vulkan headers, Mesa llvmpipe, OpenMP, OpenSSL and
SPIRV-Tools. Use a new private CM5_LAB per run. For the control retain
both old launcher files together so the MPI caller uses the original
private handle layout. In a disposable copy at this revision run

    base=$(cat docs/qualification/dec31/cm5-tile-receipts/base)
    git restore --source "$base" -- tools/cm5-pool/launch.c tools/cm5-pool/worker.h
    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    ulimit -c 0
    CM5_LAB="$(mktemp -d)" make GUEST_OS=none test-cm5-probe-mpi

Expect Make exit 2 and receipt-attempt.log showing publication in
the lab's binding directory. In a separate unmodified checkout use

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    ulimit -c 0
    CM5_LAB="$(mktemp -d)" taskset -c 0-15 make GUEST_OS=none qualification-cm5-pool
    CM5_LAB="$(mktemp -d)" taskset -c 16-23 make GUEST_OS=none test-cm5-requests
    CM5_LAB="$(mktemp -d)" taskset -c 16-31 make GUEST_OS=none qualification-cm5-network
    make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Use the [mixed guest commands](../../dec30/cm5-key-prompt/#mixed-linux-regression)
with the pinned cross tools, sysroot and kernels. For sanitizer runs
append the flags below to CM5_CFLAGS and use the same flags after
gcc -std=c11 -Wall -Wextra -Werror -fopenmp in CM5_NET_CC. Run
test-cm5-probe-mpi test-cm5-probe-binding test-cm5-page-size with
ASAN_OPTIONS=detect_leaks=0 and repeat the last target alone with 1.

    -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer

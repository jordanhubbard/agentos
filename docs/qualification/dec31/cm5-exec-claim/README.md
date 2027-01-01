# Board ownership across worker exec

[Criteria](criteria.txt) and [source hashes](versions) for #516 on Linux.
The supervisor already checked its own board claim. The disposable worker
accepted any descriptor on which it could set close-on-exec. Replacing
only its copy with an unrelated Unix socket let a probe and two CPU tiles
pass while the supervisor still held the correct socket.

## Failure and correction

* [Before](before.gz) failed to read the tile PID after private standard
  streams removed the test's pipe. [Stop](stop.gz) uses SIGSTOP, verifies
  the stop with waitid and checks nonblocking collection before SIGCONT.
  For supervisor loss only the owner reports the PID through a private
  pipe. The subreaper checks exclusion, kills the owner, observes the
  child's SIGKILL, reaps it and reacquires the claim.
* [Unprotected](unprotected.gz) and [base replay](recheck.gz) deliberately
  fail with Make status 2. Both displaced tiles completed four words.
  [Fixed](fixed.gz) rejects the probe and entry replacement before any
  transform. Replacement inside a callback allows four computed words
  but withholds completion. A fresh intact tile completes four words.
* [Same board](same-final.gz) and [ASan/UBSan](san-final.gz) repeat the
  checks and add a changed cookie after clean exit. Collection rejects it.
  Earlier runs without that final test case remain in same.gz and san.gz.
  [Pool](pool.gz) passed the MPI scenarios and rejected all eight damaged
  software Vulkan probe requests, including the changed cookie.
* [Network](network.gz) passed 38 scenarios. [Mixed Linux](guests.gz)
  passed CPU and software Vulkan, each with and without worker loss. Each
  directory holds seven QEMU consoles, separate x86 kernel logs, startup
  observations and a result. In mixed-vulkan-loss the coordinator
  discarded 16,404 partial bytes, retried once and verified 196,608 pixels
  with zero errors. [Host](host.gz) recorded 691 passed and 181 ignored
  in the Rust library suite. Host and aggregate regressions used the same
  runtime before the final affinity-only test addition.

The private work page now carries the SO_COOKIE value. Rebuild workers
together and refresh executable pins. MPI and TLS messages are unchanged.
These checks detect persistent displacement at the sampled points in a
cooperating runtime. A writable page cannot attest a malicious callback.
Transient substitution, leaked duplicates, other namespaces, native seL4
authority, VideoCore execution, cancellation and DMA remain outside this
test. The hardware profile used CPU-only jobs on Linux.

## Reproduction

Use Linux with at least four allowed CPUs, GNU ld, OpenMP, OpenSSL,
Vulkan with llvmpipe, SPIR-V tools and MPICH. Adapt CPU numbers locally.

    e=$PWD/docs/qualification/dec31/cm5-exec-claim
    export CM5_LAB=$(mktemp -d)
    make GUEST_OS=none build-cm5-local-run
    taskset -c 16-23 "$CM5_LAB/local-run" timeout -k 5 80 make GUEST_OS=none test-cm5-affinity
    ASAN_OPTIONS=detect_leaks=1 taskset -c 28-31 "$CM5_LAB/local-run" timeout -k 5 80 make GUEST_OS=none test-cm5-affinity CM5_NET_CC='gcc -std=c11 -Wall -Wextra -Werror -fopenmp -O1 -g -no-pie -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make GUEST_OS=none test-cm5-same-boot
    make GUEST_OS=none qualification-cm5-pool
    make GUEST_OS=none qualification-cm5-network
    make -j4 test-host

For staged MPICH see the [pool options](../cm5-streams/). Use the
[mixed guest commands](../../dec30/cm5-key-prompt/#mixed-linux-regression)
with three Arm TCG workers, three x86 KVM workers and an x86 KVM coordinator.

For the negative replay remove only the new page-field case from the
fixture in an isolated copy of the old runtime. Expect Make status 2
and the false successes above. Omit the sed command to exercise the
original stream-dependent test.

    control=$(mktemp -d)
    git archive "$(cat "$e/base")" tools/cm5-pool mk Makefile | tar -xC "$control"
    sed '/if (i == 5)/,+1d;s/, "changed cookie"//' tools/cm5-pool/test_affinity.c >"$control/tools/cm5-pool/test_affinity.c"
    taskset -c 16-23 "$CM5_LAB/local-run" timeout -k 5 80 make -C "$control" -f mk/qualification.mk GUEST_OS=none test-cm5-affinity

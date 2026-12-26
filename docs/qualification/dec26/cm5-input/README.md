# Bound CM5 worker replies to one outstanding request

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Parent, tools and source hashes](versions.txt)

## What failed

The coordinator reads exactly one hello, pins the first admitted leaf,
then expects replies only after sending a request. Reading a prefix with
SSL_read can leave more plaintext in OpenSSL even when poll reports
nothing. An authenticated slot could leave an unsolicited byte to be
interpreted as the start of its next response.

With the injection fixture and original coordinator, [slot 0 joined](before.log)
with an extra byte in the hello. The [test failed](before.log.gz) waiting
for rejection. After adding admission checks alone, an overlong successful
tile still [completed map 1](idle-only.log). The worker was dropped only
at the next boundary and five workers finished the job. The
[second negative control](pre-result.log.gz) failed its exit check.

## Protocol and results

The coordinator now checks SSL_pending before welcome and before
accepting a complete result or retry header. A frame may be split.
The last TLS record cannot contain a prefix for another message.
During admission, nonblocking SSL_peek on readable idle slots distinguishes
application data from control messages. WANT_READ keeps the connection.
Other errors or blocked writes drop it. The existing admission deadline
and per-slot pins remain in force.

* [Admission](unsolicited-root.log) rejected the malformed hello before
  pinning. Another worker sent one byte after welcome and lost the slot.
  A different leaf failed to replace it. The original credential rejoined.
  Six workers completed nine verified maps without retries.
* The [success](long-result-root.log) and [retry](long-retry-root.log)
  fixtures each added one byte in the same record. Both coordinators
  exited with status 2 on map 1 before reporting a completed map.

This checks buffered plaintext and data visible at idle checks.
A partial TLS record or bytes arriving after a check can still reach
normal response validation. A malicious member can still abort a job.
The harness tests real loopback TLS with disposable keys and software
Vulkan. Fault injection is compiled only into the test executable.

## Reproduce

Follow the [pool setup](../../../../tools/cm5-pool/README.md).
Run from the repository root with spirv-as and spirv-val on PATH.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    CM5_LAB=$(mktemp -d) timeout -k 10 450 make test-cm5-members test-cm5-requests test-cm5-revoke test-cm5-expiry
    CM5_LAB=$(mktemp -d) timeout -k 10 450 make qualification-cm5-network
    CM5_LAB=$(mktemp -d) timeout -k 10 450 make test-cm5-timeouts test-cm5-deadlines
    make test-host

The [membership, request, revocation and expiry run](final.log.gz)
returned 49 passing scenario records. The [network run](full.log.gz)
returned 32. Suites can repeat scenarios. The [host suite](host-final.log.gz)
and [previous guest replays](old.log.gz) passed. Membership also ran on
[two logical CPUs](two.log.gz) and the [CI shell step](ci.log.gz) passed
locally with GUEST_OS=none, using the same affinity limit. Local execution
does not test the hosted runner's packages.

## Arm guest regression

Follow the [six-board prerequisites](../cm5-six-deny/README.md).
The first [cross build](toolchain.log.gz) failed before boot because
the extracted assembler could not load libopcodes. For the extracted
Ubuntu cross toolchain set CROSS to its prefix containing usr/bin
and CM5_ARM_SYSROOT to the guest sysroot. Use the four-board SDK
identified above and a new private output directory.

    export LD_LIBRARY_PATH="$CROSS/usr/lib/x86_64-linux-gnu"
    export CM5_ARM_CC="$CROSS/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$CM5_ARM_SYSROOT -B$CROSS/usr/bin/aarch64-linux-gnu-"
    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 10 1050 taskset -c 0-15 make -j6 qualification-cm5-six-deny
    make qualification-cm5-six-deny-replay GUEST_OS=none CM5_SIX_PROOF=docs/qualification/dec26/cm5-input

The [five timeout and deadline cases](delays.log.gz) passed, including
stops during send, execution and acceptance. In the live guest pair the
[misissued slot](six-deny/) left five admitted and zero maps started.
With [correct credentials](six/) all six workers contributed to six
verified stencil steps with zero retries. [Program hashes](programs.sha256)
match across runs. [Archived replay](pair.log.gz) passed.

Each run used six independent emulated Arm boards hosting Linux under
agentOS and one direct Linux coordinator on the same host. The framing
injections ran on loopback only. These guest runs check interoperability
and slot denial. Physical CM5, VideoCore, DMA isolation and a hostile
network remain outside this evidence.

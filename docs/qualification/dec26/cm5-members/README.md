# Binding a TLS compute slot to its job credential

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Admission](../../../../tools/cm5-pool/network.c) ·
[Recovery](../../../../tools/cm5-pool/checkpoint.c) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#recovering-a-network-coordinator)

## Why the identity check changed

The earlier coordinator asked whether a certificate named the assigned
slot. A single certificate naming both worker-0 and worker-1
[received a welcome](before/members-root.log.gz). To reproduce the
[failed assertion](before.log.gz) apply [only the initial test](test.patch.gz)
to ea8fbda3 and run the members target below. The job used a disposable
CA on loopback. No external host or production key participated.

The new check requires one DNS SAN on a non-CA leaf and verifies the
expected name, with no wildcard or subject fallback. The coordinator
checks distinct public keys across all seven roles. The client also
checks its key against the server. Only an explicit unequal result is
accepted. The implementation uses OpenSSL 3 for
[extension decoding](https://docs.openssl.org/3.0/man3/X509V3_get_d2i/),
[key comparison](https://docs.openssl.org/3.0/man3/EVP_PKEY_copy_parameters/)
and [peer certificate ownership](https://docs.openssl.org/3.0/man3/SSL_get_peer_certificate/).
Six retained leaf references survive disconnect and are released at exit.
Failed handshakes do not consume permanent slots. No credential bytes
are added to the 112-byte application greeting.

The [first recovery test](first.log.gz) expected a storage-pressure
fixture that had not yet run. It failed on the expected count of
restored maps. Restoring that prerequisite made the [intermediate
suite](members.log.gz) pass. However, [substitution on restart](members/new-worker-root.log.gz)
was first detected at tile verification, after welcome. The
[intermediate change](initial.patch.gz) captures that boundary.

## Final recovery protocol

Before listening, acquire the private directory lock. Enroll only in
an empty directory. On first successful admission retain the leaf for
that slot, including across socket loss. Before the first map, sync
and link members.v1 without replacement and sync the directory. Its
checksum covers the versioned filename including its terminator,
followed by SHA-256 certificate fingerprints for the coordinator and
workers 0 through 5. The tile checksum also includes this ordered roster.
A crash before enrollment commits leaves no dispatched work. A crash
after publication requires the same leaves. A missing roster with
other files, including checkpoints from older versions, fails closed.

The [final suite](durable.log.gz) passed nine scenarios. The
[coordinator](durable/members-root.log.gz) denied multi-role admission,
key reuse before and after worker loss, a reissued leaf for the same key
and a different key for the same slot. The original leaf rejoined.
A [multi-role server](durable/many-server-0.log.gz) also failed.
On restart a [different worker](durable/new-worker-root.log.gz) got
no welcome. A [different coordinator](durable/new-server-root.log.gz),
[damaged roster](durable/damaged-roster-root.log.gz) and
[missing roster](durable/missing-roster-root.log.gz) failed before
the port announcement. With the original credentials
[recovery](durable/resume-root.log.gz) restored maps 1–4 and three
tiles of map 5, then finished all nine verified maps.

The CA controls initial enrollment. A malicious job owner can replace
local files. Possession of a copied credential remains sufficient for
that role. The same-boot [hardware mode refusal](same/same-boot-root.log.gz)
is a separate check using a self-reported boot ID. Neither credential
uniqueness nor that check attests six physical boards or GPU isolation.

## Reproduction

Use Linux with OpenSSL 3, GCC and the
[software Vulkan environment](../cm5-shader-admission/). Run with
private scratch space supporting O_TMPFILE and directory fsync. For
the mixed guest suite prepare the [cross compiler and args](../cm5-mixed/README.md#reproduction).
Use separate, empty CM5_LAB directories per suite. In the following
commands the default compiler is GCC 15.2, the key type is Ed25519
and the cohort uses a private one-day test CA.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for suite in test-cm5-members test-cm5-same-boot qualification-cm5-network; do
        timeout -k 10 230 make "$suite" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    ASAN_OPTIONS=detect_leaks=1:halt_on_error=1 UBSAN_OPTIONS=halt_on_error=1 \
      make test-cm5-members GUEST_OS=none CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC="gcc -std=c11 -O1 -g -Wall -Wextra -Werror -fopenmp -fno-omit-frame-pointer -fsanitize=address,undefined"
    make -j5 qualification-cm5-mixed-vulkan "${args[@]}"
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"

[Sanitizers](san.log.gz) passed all nine scenarios. [TLS regression](net-final.log.gz)
passed 32 cases and [host tests](host.log.gz) passed with 547 main
xtask checks and 20 ignored. The [mixed guest suite](mixed-final/)
passed both scenarios. On loss the coordinator discarded 16,404 partial
bytes. An Arm worker retried offset 8,192 from x86 and both calculation
paths verified 196,608 pixels with zero errors. Earlier [network](network.log.gz)
and [mixed](mixed.log.gz) runs predate persistent enrollment.

## Six emulated Arm boards

The [live run](native.log.gz) used Linux TLS gateways and native seL4
workers in QEMU. Each scenario completed 144 tiles. Normal operation
and invalid request injection each took 144 executions with no retry.
Killing a board required one retry and 144 executions. Killing a gateway
after a signed response required one retry and 145 executions. From
injection to coordinator exit the two runs took 5.509 and 12.755 seconds
respectively. These are job completion intervals, not migration pauses.
Retries are safe here because computing a tile has no external side effects.

[Build hashes](native.sha256) checked locally. The [captures](native.tar.gz)
include public verification keys and logs. [Replay](native-replay.log.gz)
checked all four cases after extraction. Replay checks signed board
traffic and does not authenticate the original TLS session independently.
This change concerns Linux tools. No kernel or device code changed.
The full OS gate was not repeated. No physical isolation or DMA claim follows.

    export PATH=/usr/bin:$PATH
    export CM5_LAB=$(mktemp -d)
    make -j6 qualification-cm5-native-auth
    suite="$CM5_LAB/native-auth"
    archive=$(mktemp -d)
    tar xzf docs/qualification/dec26/cm5-members/native.tar.gz -C "$archive"
    for mode in normal loss unacked requests; do
        (cd "$archive/$mode" && timeout -k 2 15 "$suite/run" --verify "$mode") || exit 1
    done

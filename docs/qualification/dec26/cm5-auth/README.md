# Signed native Ethernet work on six seL4 boards

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Build](build.log.gz) · [Hashes](images.sha256) ·
[Packet captures, public keys and logs](receipts.tar.gz) · [TCB](../../../TCB.md)

## Authority and lifetime

    Linux coordinator
      └─ mutual TLS 1.3 ─ gateway i
                           └─ signed Ethernet ─ net_pd ─ net_virt
                                                     └─ parent i ─ child
    Trusted launcher
      ├─ stdin pipe ─ gateway seed and board public key
      └─ private QEMU UART ─ board seed and gateway public key

This variant of the [Ethernet fixture](../cm5-ethernet/) handles the
lack of an Arm virt entropy device with an explicit bootstrap trust
boundary. For each of six slots the [launcher](../../../../tools/cm5-pool/link_auth.h)
uses OpenSSL RAND_priv_bytes to create separate Ed25519 seeds.
Each direction gets a different key pair on every boot. The parent
accepts one 68-byte configuration over the existing private serial
transfer page. The harness checks that the raw board seed is absent
from the UART log at readiness. The [gateway](../../../../tools/cm5-pool/gateway.h)
checks that the slot from stdin matches its assigned TLS worker slot.
No key supplied by Ethernet participates in trust establishment.
No seL4 capability is serialized. The launcher knows both secrets.

The [wire contract](../../../../kernel/agentos-root-task/include/contracts/compute_link.h)
uses little-endian fixed-size records with a direction and version
identifier, slot, transport number, entire application body including
unused bytes, and a 64-byte signature. The Ethernet header is checked
separately because net_pd rewrites the source address. The
[parent](../../../../tests/child-spawn/tile_net.h) returns the shared RX
buffer before checking the private copy. It admits only the next
authenticated transport number, starting at 1. Failed authentication
cannot advance the counter or spawn a child. The first eight such
failures are logged. An authenticated application denial uses a
transport number but leaves the tile sequence unchanged. The gateway
allows one outstanding request and checks the signed response and
echoed fields. It completes preflight before joining the pool.

The [freestanding library](../../../../tests/child-spawn/auth/src/lib.rs)
uses [ed25519-dalek 2.2.0 strict verification](https://docs.rs/ed25519-dalek/2.2.0/ed25519_dalek/struct.VerifyingKey.html#method.verify_strict)
with default features disabled. Linux uses
[OpenSSL 3.5 Ed25519 EVP](https://docs.openssl.org/3.5/man7/EVP_SIGNATURE-ED25519/).
The separate Cargo lockfile pins the Rust dependencies. See the
[resolved package license inventory](dependencies.tsv) including
build and conditional dependencies. The dalek libraries use BSD-3-Clause.
Host OpenSSL uses Apache-2.0. Keep applicable notices when distributing
binaries and review dependency updates before changing the lockfile.

Key lifetime is one launch and one bounded job. A lost packet can stall
the link until timeout. Recovery needs a new launch with new keys. The
fixture does not implement authenticated enrollment from a shared
network, physical identity, attestation, online revocation or a trusted
clock. Restoring used keys and counters from a VM snapshot is unsupported.
The Ethernet messages and serial receipts contain plaintext synthetic
data. The host can forge evidence. No confidentiality, DMA containment,
denial-of-service resistance or extended seL4 proof is claimed.

## Observations

On one x86-64 Linux host, six one-vCPU Cortex-A57 Arm virt machines
each used 2 GiB RAM and seL4 release MCS under QEMU 10.2.1 TCG.

| Scenario | Tiles | Retries | Authentication drops | Start to coordinator exit |
|---|---:|---:|---:|---:|
| Normal | 144 | 0 | 30 | 18,115 ms |
| Kill board 2 on pass 5 | 144 | 1 | 36 | 19,456 ms |

The loss run finished 5,254 ms after the kill. These single-run
wall times include boot and host scheduling. They do not predict
physical performance. Both cases matched the 13,818 expected bytes.
All 24 public keys were distinct. Each board received four otherwise
admissible requests with a foreign signer, a modified payload, a wrong
slot or the wrong direction. A duplicate signed transport packet was
also rejected. Two malformed Ethernet frames and three application
denials per board are counted separately. Each gateway rejected a
modified local copy of a received reply in a verifier self-check.

On the next boot each gateway injected its previous first accepted tile
immediately before the corresponding new tile. The [capture verifier](../../../../tools/cm5-pool/test_link_auth.h)
checked that the slot, direction, number and body were identical, the
old signature still verified under the old public key, verification
failed under the new key and the new signed request succeeded.
Offline verification rejected [a substituted public key](key-swap.log)
and [a changed response signature](bad-signature.log). The latter test
flipped one bit at offset 3755 in the archived normal link-0.pcap.
The key substitution used public-1.bin in place of public-0.bin.

## Reproduction

Use the [Arm build prerequisites](../cm5-ethernet/) plus Rust
aarch64-unknown-none, Cargo and OpenSSL 3 development headers.
The first build may need registry access. The run used Rust 1.98.0,
Ubuntu Clang 21.1.8, GCC 15.2.0, OpenSSL 3.5.5 and SDK
2.3.1-agentos-e60776ac-cr2-four-board.

    export PATH=/usr/bin:$PATH
    export CM5_LAB=$(mktemp -d)
    make qualification-cm5-native-auth
    suite="$CM5_LAB/native-auth"
    (cd "$suite" && sha256sum -c images.sha256)
    archive=$(mktemp -d)
    tar xzf docs/qualification/dec26/cm5-auth/receipts.tar.gz -C "$archive"
    for tree in "$suite" "$archive"; do
        for mode in normal loss; do
            (cd "$tree/$mode" && "$suite/run" --verify "$mode") || exit 1
        done
    done

The offline verifier trusts the supplied public keys and receipts.
Keep normal and loss together, as the latter references the first
signed request and public keys from normal.

## Regressions

All ten [parent isolation modes](../cm5-parent-faults/) completed
with signing enabled. The [results](parent-faults.jsonl) cover 60
parent faults and 1,440 tiles. All [archived runs](parent-faults.tar.gz)
also passed offline replay. Each mode's normal directory belongs to
its own native-auth directory. Use the corresponding mode's runner.
The [build log](parent-faults.log.gz) includes the hash checks.

The [host suite](test-host.log.gz) passed except for the optional
RemoteOS SDL check skipped due to its missing binary. The
[UART](qualification-cm5-native-pool.log.gz) and
[unsigned Ethernet](qualification-cm5-native-ethernet.log.gz)
pools passed normal and loss. The [sanitizer run](sanitized.log.gz)
repeated both signed cases with host ASan and UBSan and the same
Arm board image. No sanitizer diagnostics appeared.

    make qualification-cm5-parent-faults CM5_AUTH=1 CM5_LAB="$(mktemp -d)"
    make test-host
    make qualification-cm5-native-pool CM5_LAB="$(mktemp -d)"
    make qualification-cm5-native-ethernet CM5_LAB="$(mktemp -d)"
    make test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 GUEST_OS=none \
        CM5_LAB="$(mktemp -d)" CM5_NATIVE_BOARD="$suite/image" \
        CC='gcc -fsanitize=address,undefined -fno-sanitize-recover=all -fno-omit-frame-pointer'
    make gate QEMU_TEST_TIMEOUT=300

The [OS gate](gate.log.gz) passed 27 Arm, ten x86-64 and ten RISC-V
checks. The gate ran in a separate build tree with matching target
code. It started before the host-only prior-boot replay challenge and
does not run the signed fixture. The dedicated signed, sanitizer and
fault campaigns above used the final host challenge code.

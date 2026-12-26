# Credential expiry during a compute job

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Environment](environment.txt) ·
[Linux transport](../../../../tools/cm5-pool/network.c)

## Reproduction and correction

The coordinator previously checked the TLS worker certificate during the
handshake. Apply the [test patch](test.patch.gz) to 96468750 in a disposable
checkout and run the expiry target below. A worker joined with a seven-second
certificate. The harness held the other five until after its expiry.
The [baseline](before.log.gz) failed the exit assertion because the
[coordinator](before/expiry-root.log.gz) returned success and accepted
results from slot zero in all nine maps.

The Linux processes now compare one wall-clock sample to each validity
interval. The local leaf and the verified peer path must be present and
current. The code uses OpenSSL's
[verified chain](https://docs.openssl.org/3.0/man3/SSL_get_peer_cert_chain/)
and [date comparison](https://docs.openssl.org/3.0/man3/X509_cmp_time/).
A date comparison error fails closed. Admission can reject a connection.
An expired authority detected while sending, dispatching, executing or
accepting results stops the affected process. A lost worker can trigger
a retry under the existing policy for pure computations.

[First two tests](live.log.gz), [leaf suite](final.log.gz) and [expanded suite](suite.log.gz) used
loopback TLS, six Linux worker processes and software Vulkan. The
harness checks admission before expiry and waits past the actual
certificate deadline without changing system time.

| Expiry point | Observed result |
|---|---|
| [Waiting for peers](final/expiry-root.log.gz) | Six joined. The coordinator refused dispatch and published no map. |
| [Worker stopped](final/paused-expiry-0.log.gz) after receiving input | The worker refused execution on resume. [Five survivors](final/paused-expiry-root.log.gz) retried the first tile once and verified all nine maps. |
| [Coordinator stopped](final/acceptance-expiry-root.log.gz) after verifying a correct tile | On resume it refused acceptance before copying or saving that tile. No map completed. |
| [CA expiry](suite/issuer-expiry-root.log.gz) during the same stop | A one-day worker leaf remained current. The coordinator refused acceptance when its local trust anchor expired. |

These are time checks at specific boundaries. A clock rollback, compromised
CA, stolen unexpired key or already dispatched computation requires separate
controls. No online revocation, clock attestation or continuous execution
deadline is established. The tests cover a worker leaf and the coordinator’s trust anchor. They do
not independently expire an intermediate.

## Commands

Use GNU date and an OpenSSL CLI supporting x509 -not_after for the expiry
fixture. The ordinary suites retain their one-day certificates. Use the
[host prerequisites](../cm5-members/) and fresh private output directories.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for target in test-cm5-expiry test-cm5-members qualification-cm5-network; do
        make "$target" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    make test-cm5-expiry GUEST_OS=none CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC="gcc -std=c11 -O1 -g -Wall -Wextra -Werror -fopenmp -fno-omit-frame-pointer -fsanitize=address,undefined" \
      ASAN_OPTIONS=detect_leaks=1:halt_on_error=1 UBSAN_OPTIONS=halt_on_error=1
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    make -j6 qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"

The [membership suite](members.log.gz) passed all nine scenarios.
The [host suite](host-final.log.gz) passed with 547 main xtask tests and
20 ignored. This Linux tool change did not change seL4 or any PD.
The full OS gate was not repeated.

[All 32 TLS regressions](network.log.gz) ran with the initial three-case
driver identified in environment.txt, as did the membership tests and
[first sanitizer pass](san.log.gz). After a separate [issuer test](issuer.log.gz)
the fourth scenario was added to the Make target. The [expanded hashes](expanded.sha256)
identify that driver. Both versions use the same network.c. The
trusted root in the fourth test uses the original CA identity and public
key with a shorter lifetime in the coordinator's trust store. Workers
retain the original CA. No private key is included in the evidence.

All four cases passed again under [ASan and UBSan](suite-san.log.gz).
The [six-board Arm QEMU run](native.log.gz) used Linux TLS gateways and
signed seL4 workers. All four cases completed 144 tiles. Losing a board
cost one retry. Losing the gateway after its reply cost one retry and
145 executions. These were ordinary-lifetime regression tests.
The [hashes](native.sha256) matched the local executables and images.
[Replay](replay.txt) checked all four [archived captures](native.tar.gz)
after extraction using the steps in [the previous run](../cm5-members/#six-emulated-arm-boards)
with cm5-expiry as the archive directory. No physical board participated.

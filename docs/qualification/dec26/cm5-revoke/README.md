# Revoking a compute credential during a job

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tested sources](environment.txt) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#withdrawing-certificates-from-running-jobs)

## Authority and recovery

The [Linux TLS transport](../../../../tools/cm5-pool/network.c) opts into
this profile with CM5_CRL. A distinct wire version prevents accidental
mixed operation. The [verifier](../../../../tools/cm5-pool/revocation.h)
checks the local certificate and the authenticated peer against one full
signed list at work boundaries. It builds a fresh OpenSSL
[verification context](https://docs.openssl.org/3.0/man3/X509_STORE_CTX_new/)
for each leaf with
[CRL checking](https://docs.openssl.org/3.0/man3/X509_VERIFY_PARAM_set_flags/)
and the TLS process's existing trust store. The issuer must sign the leaves
directly. Each process rejects earlier CRL numbers or changed bytes under
the same number. These checks add synchronous I/O and certificate
verification to the event loop. No throughput guarantee follows.

The [checkpoint writer](../../../../tools/cm5-pool/checkpoint.c) records the
number and SHA-256 digest on enrollment and subsequent changes. It syncs
a complete anonymous file, links it as crl.pending, syncs the directory,
renames over crl.v1 and syncs again. The coordinator checks this record
under the exclusive job lock before listening. This assumes trusted local
storage and a trusted issuer. Checksums detect corruption. A privileged
operator able to restore both stale files and stale policy can still roll
back authority. Workers have no durable revision floor after restart.

## Two reproduced failures

In separate disposable trees at cd744fb0 apply the relevant patch
with gzip -dc and git apply, then run the revocation Make target below.

* [First fixture](tests.patch.gz) changed the list between successful
  result verification and acceptance. The [original implementation](before/crl-accept-root.log.gz)
  completed nine maps despite withdrawal and [failed the assertion](before.log.gz).
* The [in-memory implementation](volatile.patch.gz) passed the
  [initial cases](first.log.gz) and [expanded live tests](final.log.gz)
  including [sanitizers](san.log.gz). On restart, it
  [opened the listener](volatile/crl-restart-old-root.log.gz) with
  an older signed list. The [new test failed](volatile.log.gz).
  The final code [rejects that restart](durable/crl-restart-old-root.log.gz).

## Current results

The [17 scenarios](durable.log.gz) passed again with
[ASan and UBSan](durable-san.log.gz). Six Linux workers use CPU and
software Vulkan over loopback TLS. Fault injection stops actual processes
using SIGSTOP and SIGCONT. The test harness atomically changes one local
list. A trusted test CA issues all fixtures except the foreign signature.

| Scenario | Result |
|---|---|
| [Revoked worker joins](durable/crl-admission-root.log.gz) or [profiles differ](durable/crl-mixed-root.log.gz) | Admission rejected before assignment |
| [Expiry](durable/crl-expired-root.log.gz), [foreign signer](durable/crl-foreign-root.log.gz), [trailing list](durable/crl-trailing-root.log.gz) | Startup rejected before listening |
| [Revoked after joining](durable/crl-dispatch-root.log.gz) | No dispatch to slot zero |
| [Revoked during verification](durable/crl-accept-root.log.gz), [older](durable/crl-rollback-root.log.gz), [conflicting](durable/crl-conflict-root.log.gz) or [missing](durable/crl-missing-root.log.gz) list | No first map published |
| [Worker stopped after input](durable/crl-worker-0.log.gz) | Worker refused execution. [Five survivors](durable/crl-worker-root.log.gz) verified nine maps with one retry |
| [New clean list](durable/crl-refresh-root.log.gz) | Job continued and saved the new revision |
| [Downgrade](durable/crl-downgrade-root.log.gz), [rollback](durable/crl-restart-old-root.log.gz), [damage](durable/crl-damaged-root.log.gz) or [pending link](durable/crl-interrupted-root.log.gz) | Recovery refused before listening |
| [Restart with current policy](durable/crl-resume-root.log.gz) | All nine maps verified with zero pending tiles |

The interrupted publication test creates the pending directory entry.
It does not power-cycle storage. The [installation example](install.txt)
was exercised with a disposable CA. The installed list compared byte
for byte with a separate DER conversion.

## Reproduce

Use the [previous build prerequisites](../cm5-members/) and private
scratch directories on a filesystem supporting O_TMPFILE.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for target in test-cm5-revoke test-cm5-members test-cm5-expiry qualification-cm5-network; do
        make "$target" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    make test-cm5-revoke GUEST_OS=none CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC="gcc -std=c11 -O1 -g -Wall -Wextra -Werror -fopenmp -fno-omit-frame-pointer -fsanitize=address,undefined" \
      ASAN_OPTIONS=detect_leaks=1:halt_on_error=1 UBSAN_OPTIONS=halt_on_error=1
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    make -j6 qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"

The [host suite](host-final.log.gz) passed with 547 main xtask checks
and 21 ignored. [Nine membership](members-final.log.gz) and
[four expiry](expiry-final.log.gz) scenarios passed with the default profile.
The [32 default TLS regressions](network-final.log.gz) also passed.
The full OS gate was not rerun. Changes here concern Linux tools and
the launch harness. No seL4 PD or kernel code changed.

## Signed board regression

The Linux gateways and coordinator in qualification-cm5-native-auth
now use a fresh, empty, signed CRL. Six Arm QEMU instances run the
existing seL4 stencil workers. The CA controls TLS membership at the
Linux boundary. The boards have separate message signing keys. The
packet replay can verify those messages independently of TLS. It
cannot establish that revocation reached a remote machine or that a
physical device is isolated. Withdrawal injection used the Linux
loopback suite above. The [initial QEMU run](native.log.gz) preceded
durable policy tracking.

All four [final scenarios](verified.log.gz) completed 144 tiles.
Normal operation and invalid requests used 144 executions each.
Board loss caused one retry. Losing the gateway after a signed reply
also caused one retry and 145 executions. The [image and tool hashes](native.sha256)
matched the local build. The [signed captures](native.tar.gz) passed
[replay](replay.txt) after extraction. Follow the [earlier replay
commands](../cm5-members/#six-emulated-arm-boards) with cm5-revoke
as the archive directory.

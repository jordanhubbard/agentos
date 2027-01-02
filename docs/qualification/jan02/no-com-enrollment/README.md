# Arm placement from a workstation without a checkout

[Criteria](criteria.txt) · [Parent](base) · [Operating instructions](../../../../tools/management/OPERATOR.md) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

The [previous enrollment test](../usb-enrollment/) enabled a legacy
serial port on the Linux manager. This rehearsal removes it. The QEMU
x86-64 manager runs Linux with KVM, read-only setup USB and a virtual
FTDI adapter. Its only job target is a separate Arm virt VM. The
workstation runs both packaged clients in the extracted directory with
a clean environment, using loopback SSH. The test harness still uses
the checkout for VM orchestration, adapter setup and external checks.

| Scenario | Observations |
|---|---|
| [Portable](portable/test.gz) | [32 absent UARTs](portable/ports), [USB](portable/usb), [SSH boot](portable/status) matches [history](portable/history.json), worker 887 → 7257 |
| [Recovery](recovery/test.gz) | [32 absent UARTs](recovery/ports), [USB](recovery/usb), [journal lock](recovery/interruption.txt), [reconciliation](recovery/reconciled.json) on the [original boot](recovery/status), worker 560 → 15522 |
| [Original enrollment](enrolled/test.gz) | Serial-enabled control with Cargo binaries passed |
| [Damaged kit](negative.log.gz) | Appending x to a separate copy of agentos-place caused checksum refusal before client status or job reservation, Make exit 2 |

The three successful runs verified six replies and one retirement each.
They reused the [same setup](../usb-enrollment/media.json) and [toolchain](../usb-enrollment/versions).
The absence checks refer to the manager. A physical USB adapter, installed
HP, Pi 5B execution, installed SSH and cluster membership remain untested.
The separate PC admission protocol still requires COM1.

## Reproduce

Use the [control setup environment](../usb-enrollment/) through the
SSH_SETUP_SHA256 export. Keep a trusted local parent, use a fresh work
directory and authenticate the tar digest independently before extraction.
The harness trusts OPERATOR_DIR and its manifest. It cannot reject a
malicious replacement of both executables and their manifest.

    set -eu
    umask 077
    PRIVATE_OUT="$work/kit" make GUEST_OS=none export-management-operator
    export OPERATOR_DIR="$work/operator"
    mkdir -m700 "$OPERATOR_DIR"
    tar -C "$OPERATOR_DIR" -xf "$work/kit/operator.tar"
    (cd "$OPERATOR_DIR" && sha256sum --strict -c SHA256SUMS)
    for name in portable recovery enrolled; do
        MGMT_RESULT="$work/$name" taskset -c 8,10,12,14 make GUEST_OS=none test-control-usb-"$name"
    done

[Initial](export.gz) and [repeat](repeat.log.gz) exports matched
byte for byte across a Make recipe cleanup. The [archive](kit.sha256)
contains [only the two clients, guide, license and manifest](contents).
Keep installer media and credentials separate. [Shared libraries](dependencies)
were checked locally. No distribution or other host acceptance follows.
The shared export recipe also rebuilt [preparation.tar](prep.log.gz).
Its [six file hashes](preparation.sha256) match the first six entries
of the [prior kit](../preparation-kit/SHA256SUMS).

The [management regression](regression.gz) ran cargo test --locked
--offline -p xtask --test management with 87 passed and 110 ignored.
The [host suite](host.gz) ran make GUEST_OS=none -j4 test-host with
private BUILD_TMP_DIR and passed, including 767 xtask tests and 219
ignored. Both ran on CPUs 16,18,20,22. These are host tools and test
changes. No new OS or physical boot claim is made.

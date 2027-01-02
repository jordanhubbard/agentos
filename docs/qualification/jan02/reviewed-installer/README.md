# Require the reviewed management boot for installer SSH

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Base](base) · [Criteria](criteria.txt) · [Operator guide](../../../../tools/management/OPERATOR.md)

A reboot of the same enrolled disk restores its keys. A status check
followed by an ordinary shell or install can reach a different boot.
The two new commands take an explicit lowercase boot UUID. They check
UID and boot inside the pinned SSH connection before exec. This closes
the gap between a separate status request and starting the action.
The UUID identifies a session under a trusted manager. It grants no
authority by itself. The original commands still accept the current boot.

## Installer

Follow the [private receiver procedure](../offline-receiver/) to supply
INSTALLER_OUT, SSH_SETUP_RAW, INSTALLER_SHA256, INSTALLER_HOST_SHA256,
SSH_SETUP_SHA256 and SETUP_BYTES. Set MGMT_RESULT to a fresh absolute
path for each operator test. The management VM is diskless apart from
its read-only boot image and uses loopback forwarding on one Linux KVM host.

    make GUEST_OS=none test-management-ssh test-management-client
    cargo test --locked --offline -p xtask --test management
    cargo test --locked --offline -p xtask --bin agentos-console
    make -j4 GUEST_OS=none test-host BUILD_TMP_DIR="$(mktemp -d)"

The [new test against the old client](before.gz) failed because the
unrecognized reviewed command exited 1. [First implementation](after.gz)
and [final](final.gz) passed. The live PTY test sends an all-zero
well-formed UUID different from the running boot for both actions.
It requires exit 73 and the remote refusal, no menu and no stale shell
marker file. A matching ID must open the menu and a root PTY that can
record the expected boot. [Results](installer.json) omit private pins
and identifiers. The existing key and new-login revocation tests passed.
The [integration suite](management.gz) passed 98,
including the no-connect checks for missing, extra, malformed and
nonterminal arguments. It skipped 132 opt-in cases. The [other console reader](console.gz) passed
nine tests. Both readers use the same frame ID validator. The [host
suite](host.gz) passed with 773 focused tests and 222 ignored.

## Standalone operator and installed QEMU pair

    make GUEST_OS=none PRIVATE_OUT="$(mktemp -d)/kit" export-management-operator
    make GUEST_OS=none check-qemu-pair
    taskset -c 0-15 make GUEST_OS=none serve-qemu-pair PAIR_SECONDS=120

For the pair use the [saved environment](../pair-runtime/) and the
same private PAIR_STATE. In a separate directory authenticate the
[archive](kit.gz), check [its files](client-pins) and follow START.md
with PATH=/usr/bin:/bin. The operator does not need the source checkout.
The supervisor still needs the host lab and private saved state.

Both [packaged client checks](packaged.txt) verified status, refusal of
an all-zero boot ID, root UID, terminal descriptors, the role and current
boot ID, and console output from offset zero without loss. An Arm-role
stop request ended [boot 4](serve.gz) before the first periodic check
([runtime](runtime.json)). The [operator receipt](operator.json) records
denial of new logins. Revocation alone does not terminate existing shells.
After teardown both [PC](pc-runtime.end) and [Arm](arm-runtime.end)
status calls failed with the session file gone. Preflight went from
[4](pre.gz) to [5](post.gz).

All access tested here is to separate Linux management VMs. This does
not establish guest SSH, physical console reachability, hardware isolation,
or persistent revocation across reboot.

For the final [installer repeat](remap.gz) the executable matched
the exported client byte for byte ([installed hash](installed.sha256)).
Use a new MGMT_RESULT directory path and the exporter's path mappings.

    export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo --remap-path-prefix=$PWD=/agentos"
    make GUEST_OS=none test-management-client
    cmp "$OPERATOR_DIR/agentos-ssh" _build/tools/agentos-ssh

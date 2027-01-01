# Restricted SSH delivery of a stopped compute job

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Tools](versions) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#deliver-a-fenced-checkpoint-over-ssh) ·
[Trust boundary](../../../TCB.md) · [SSH harness](../../../../xtask/src/qualification/quorum/cm5/ssh.rs)

## Protocol and scope

A trusted supervisor kills the coordinator after a durable tile save,
waits for all six prior workers and boards or guests to exit, and
exports the checkpoint. The receiving administrator fixes the job,
protocol, expected SHA-256 and absolute new path in a forced command.
The sender cannot select them. The Rust receiver requires exactly
`cm5-import-v1` as the requested SSH command and refuses a terminal.
It calls the same bounded importer as offline transfer and reports
`cm5-stored-v1 JOB SHA256` only after publication and parent sync.
The caller checks exit status and every receipt byte.

The fixture uses one Linux host and three local mTLS etcd voters.
Each attempt binds an ephemeral IPv4 loopback listener, accepts once,
closes the listener and passes that socket to an unprivileged OpenSSH
server in inetd mode. Disposable sender and host keys are independent.
The client uses a private pinned host file and disables agent use.
The server uses public-key authentication with a restricted key,
a fixed command and no terminal, forwarding or user rc. No system
daemon or user authorization files are changed. The shared administrator
configures both sides and delivers the pin independently of stdin.

Every transfer first tests the wrong host key, a different sender key
and a request to execute id. It then tries the wrong receiver profile,
half the stream and a one-byte mutation. No destination or success
receipt may appear. An intact transfer must succeed once and a second
import must fail with EEXIST, leaving exactly one entry in the parent.
The simulator sends a shortened stream to EOF. It does not simulate
a lost post-rename acknowledgement or prove power-loss durability.
A missing receipt leaves publication uncertain. Fence both copies
until the operator reconciles their state.

## Reproduce

Use the [native lab](../cm5-native-lists/) and
[mixed guest prerequisites](../cm5-confirm-transfer/). Require a
non-root Linux test account with a trusted shell, OpenSSH client,
server and key generator, an existing privilege separation directory,
a private writable home, and /var/tmp on a different device from
/dev/shm. Use absolute lab paths containing only letters, digits,
slashes, dots, underscores and hyphens. Keep the private lab directories
out of releases. No hardware or shared SSH endpoint is required.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true SEL4_SDK="$MICROKIT_SDK"
make GUEST_OS=none qualification-cm5-ssh-replay
for count in 23 24
do
    timeout -k 10 620 taskset -c 0-23 make -j6 GUEST_OS=none qualification-cm5-native-ssh \
        CM5_LAB="$(mktemp -d)" CM5_RESTART_MAP=6 CM5_RESTART_AFTER="$count"
done
timeout -k 10 640 taskset -c 0-23 make GUEST_OS=none qualification-cm5-fleet-ssh CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-native-ssh-replay
make -k GUEST_OS=none qualification-cm5-native-lists-replay qualification-cm5-native-transfer-replay \
    qualification-cm5-retire-replay qualification-cm5-quorum-confirm-replay
cargo test --locked --offline -p xtask --bin agentos-checkpoint
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
cargo fmt -p xtask -- --check
```

## Mixed Linux workers

[Live runs](mixed.gz) used three x86-64 q35 KVM guests and three
AArch64 virt TCG guests per epoch. Each run saved 24 CPU and 12
software Vulkan tiles and sent 1,181,104 bytes to tmpfs. Replacement
workers computed the remaining 12 tiles in counts 1, 3, 1, 3, 1, 3.
The coordinator verified 196,608 pixels at each stage with zero errors.
[Wire v3](transfer/resume.txt) took 8,976 ms and
[wire v4](confirm/resume.txt) took 21,558 ms from observed crash to
replacement coordinator exit, including failure probes and guest boots.
Only v4 requires confirmation and all six replied. These are single
recovery observations on a shared host. They measure neither VM
migration downtime nor physical VideoCore performance.

## Six native seL4 boards

Each epoch used six AArch64 virt TCG boards and Linux gateways with
the [v4 policy pins](../cm5-native-lists/). The round trip sent
the same bytes from disk to tmpfs and from tmpfs to a fresh directory.
The supervisor then issued new grants. Both trials confirmed all six
slots, checked 36 policy acknowledgements per epoch, verified the
2,303-point stencil and refused reuse. The timings start at replacement
launch and exclude the transfer.

| Trial | Saved tiles | Bytes each direction | New executions | Launch to coordinator exit |
|---|---:|---:|---:|---:|
| [Sparse](sparse.gz) | 143 | 59,788 | 1 | 19,640 ms |
| [Complete](cached.gz) | 144 | 60,200 | 0 | 16,635 ms |

[Replay](both.gz) verifies the [archived captures](recovery.tar.gz),
including signed link traffic and completion evidence, then uses fresh
OpenSSH connections to repeat both round trips and compare their
digests to the recorded transfers. Removing a receipt marker in a
scratch copy [failed as expected](missing.gz). Serial logs alone
cannot authenticate the historical SSH configuration. The replay
uses new keys. Physical fencing and independent hosts remain open.

## Failures and regression checks

The [first run](first.gz) passed the inetd socket through a local timeout
wrapper and failed before handshake. Using /usr/bin/timeout exposed
[OpenSSH's rejection](absolute.gz) of the authorized key under /var/tmp.
Moving ephemeral keys beneath the account's private .local/state/agentos
directory [passed](state.gz) without disabling strict ownership checks.
The [previous profiles](prior.gz), [checkpoint tests](checkpoint.gz)
and [host suite](host-final.gz) passed. The last included 657 focused
xtask tests and 135 ignored. The dedicated SSH targets ran separately.
This increment changes the Linux transfer tool and harness. It adds
no kernel or protection domain changes and makes no new OS gate claim.

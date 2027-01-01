# Two installed QEMU targets with a single Arm serial channel

[Criteria](criteria.txt) · [Keyboard and bridge harness](../../../../xtask/tests/management/primary.rs) · [PC admission](../../../../xtask/tests/management/installed_pc.rs) · [Arm placement](../../../../xtask/tests/management/installed_pair.rs) · [Issue 468](https://github.com/jordanhubbard/agentos/issues/468)

## Reproduce

Prepare the [primary installer](../primary-install/#reproduce) through
the USB image build, or use the private kit with the independent
[checksums](../primary-install/SHA256SUMS). Use a trusted Linux KVM
host with the same manager dependencies, staged OVMF firmware,
pidfd access and free loopback ports. For the retained kit set kit to
its absolute directory. No access to original target images is required.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true MGMT_PROFILE=compact
    pins="$PWD/docs/qualification/jan01/primary-install/SHA256SUMS"
    (cd "$kit" && sha256sum --strict -c "$pins")
    export INSTALLER_OUT="$kit" PRIMARY_OUT="$kit"
    export INSTALLER_SHA256=$(head -c64 "$pins")
    unset PC99_ADMIT_DISK USB_ADMISSION_INPUT MGMT_ARM MGMT_PUB
    logs=$(mktemp -d)
    MGMT_RESULT="$logs/pair" taskset -c 8,10,12,14 make GUEST_OS=none test-primary-placement
    MGMT_RESULT="$logs/single" taskset -c 16,18,20,22 make GUEST_OS=none test-primary-install
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

Choose available CPUs for affinity. On a fresh build point PRIMARY_OUT
at the external virt firmware directory's parent and INSTALLER_OUT at
the local setup build. Keep every result directory new and private.
For a replay without starting guests run the following.

    cargo test --locked --offline -p xtask --test management -- --exact primary::placement_replay

## Boundaries

The local installer VM accepts USB keyboard input without a NIC or SSH.
Each installed target runs under TCG with an independent Linux management
VM and pinned SSH sessions over host loopback. The Arm target uses one
PL011 through a private host PTY. See the [bridge trust model](../primary-ssh/).
The PC target uses its serial socket and a temporary disk overlay. The
Arm disk is read-only. The harness keeps the installed files open and
compares their device numbers, inodes and full hashes before and after
each boot. A fresh scratch directory for the second boot isolates keys,
sockets, firmware variables and process state. No physical device is used.

Each job is specific to one architecture. The first boot submits real
jobs through the two-member inventory. For the second boot the SSH
commands discard the helpers' stdout, then the controller queries each
manager's current claim by boot identity and request ID. This exercises
loss of the reply while the original manager is still alive. Claims are
boot-local. No job moves between machines. These checks do not establish
crash recovery, cross-ISA migration, persistent fencing, physical cluster
membership or a production OS gate.

## Observed

The [paired test](pair.gz) passed in 119.26 seconds including setup.
[Both cancelled selections](keyboard.json) had zero write bytes.
[Four distinct manager boots](result.json) were observed across two runs.
The two profiles retained the [original setup digest](../primary-install/SHA256SUMS).
PC QEMU [reported unsupported CPUID features](runtime/pc.qemu.gz)
including PCID. EPYC-Milan-v2 is the requested model, not an observation
of all its hardware features.

| Boot | PC calls | Arm progress | Arm stopped | Submission |
|---|---:|---:|---:|---|
| [First](runtime/pc.json) | 32 | 369 to 8,293 | 8,414 | [Direct](runtime/placement.json) |
| [Second](second/pc.json) | 32 | 558 to 13,349 | 13,980 | [Reconciled](second/placement.json) |

Both [PC](second/targets.json.gz) and [Arm](second/arm-interval.json.gz)
submission helpers exited successfully with zero stdout on the second
boot. The [Arm replies](second/wire.tx) start after the [boot log](second/console.gz).
The first six frames show admission, progress, stop and stable counters.
Only the before, after and stopped counters are exported by the job receipt.
The remaining eight replies match [individual commands](second/node.jsonl),
including the duplicate sequence refusal and successor retirement.
The release kernel does not report the retirement cause. Linux scheduler
samples are unavailable for the second Arm interval. No timing attribution
is made.

The [archive replay](replay.gz) compares both sets of job receipts and
serial evidence, rejects truncation and checks six changed counters per
run with repaired XOR. It tests internal consistency, not authenticity.
The live run also exercised cross-key and wrong-host denial, stale boot
and role rejection, refusal of duplicate admission, key removal and
bridge disconnect on target shutdown. The [direct bridge](prior.gz)
and [previous keyboard path](single.gz) regressions passed separately.
[Management tests](tests.gz) passed 41 with 67 ignored. The paired run
used the same implementation before adding the offline replay test.

[Host regression](finalhost.gz) passed including 744 focused tests with
211 ignored. No production OS behavior change is claimed.

# Coordinator-bound worker starts

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base](versions.txt) ·
[Provisioning](../../../../tools/cm5-pool/README.md#coordinator-bound-starts-v2)

## Authority

With v1 a worker holding a current start grant could accept another
otherwise valid coordinator certificate for the same DNS role under
the pool CA. V2 identifies the selected coordinator in the trusted
worker enrollment and the issuer's grant. The worker compares the
complete value inside the existing one-use etcd transaction. The TLS
verifier then checks the coordinator's certificate fingerprint before
the pool hello. It retains the normal chain and hostname checks.

Both versions use the same start key. Switching profiles cannot
reopen a consumed epoch. A failed TLS handshake can leave a consumed
start. Preserve the record and independently fence prior workers
before reissuing. Pinning a certificate does not identify an individual
machine or constrain which job the authorized coordinator requests.

## Mixed admission test

Use the [mixed setup](../cm5-worker-fleet/) with three local etcd 3.5.16
processes and QEMU user networking on a single Linux host. Slots 0, 2
and 4 boot ARM Linux with TCG. Slots 1, 3 and 5 boot x86 Linux with KVM.
Each has four vCPUs and 1 GiB of RAM. The CA issues two distinct leaves
for coordinator.cm5. All guests target the same server presenting A.

| Slots | Enrollment | Issuer value selects | Expected and observed |
| --- | --- | --- | --- |
| 0, 1 | A | A | Consumed, joined, stopped before map 1 |
| 2, 3 | B | B | Consumed, rejected A during TLS |
| 4, 5 | B | A | Unconfirmed start, no consumed key or coordinator bytes |

The [first run](first-qualification-cm5-fleet-binding.gz) verifies the
six guest boot IDs, guest architectures, signed policy revision 17,
four version-one start records and two absent starts. The coordinator
observed two authentication failures and two joins. It refused to
distribute policy or launch a map with the incomplete roster. Guest
and coordinator logs are compressed separately. No private key or
initramfs belongs in this directory.

## Commands

Use a fresh private directory for every target. Keep the existing
kernel and tool pins. The fault cases terminate only disposable test
processes.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for t in qualification-cm5-fleet-binding qualification-cm5-worker-fleet \
         qualification-cm5-fleet-vulkan qualification-cm5-fleet-no-icd
do
    timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)" || exit 1
done
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
for t in qualification-cm5-fleet-cpu-cut qualification-cm5-fleet-cut qualification-cm5-worker-race
do
    timeout -k 10 350 taskset -c 16-31 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)" || exit 1
done
for t in test-cm5-members qualification-cm5-quorum test-cm5-revoke
do
    timeout -k 10 350 taskset -c 24-31 make GUEST_OS=none "$t" CM5_LAB="$(mktemp -d)" || exit 1
done
```

## Regression evidence

The [second run](final-qualification-cm5-fleet-binding.gz) repeated the
same split. Both use the same C implementation. The first precedes the
extra host checks for invalid marker inputs. The [host quorum test](final-qualification-cm5-quorum.gz)
rejects simultaneous profiles, a missing permit, a v2 marker paired
with a legacy grant, a truncated record and a nonhex pin. Each failure
checks for exit 2 before reaching the listener. The original grant is
still unused when the negative tests finish.

The [CPU job](first-qualification-cm5-worker-fleet.gz) and
[software Vulkan job](final-qualification-cm5-fleet-vulkan.gz) used
v2 for all six workers. The [CPU interruption](final-qualification-cm5-fleet-cpu-cut.gz)
required an unconfirmed start during majority loss and a confirmed
spent grant after a full voter restart. The [Vulkan interruption](final-qualification-cm5-fleet-cut.gz)
verified the retry and denied the subsequent reboot.
The [duplicate race](final-qualification-cm5-worker-race.gz) retained v1.
Membership and signed revocation tests passed. The [host checks](host.gz)
include formatting, policy, make test-host and offline xtask tests
with 689 passed and 85 ignored. Read logs with gzip -dc. The .rc files
record Make exit status. Binary hashes cover the pool and PID 1 on
both architectures.

These checks assume trusted launchers, operators, voter state, supervisor
binaries and test logs. The host owns all credentials. A worker with raw
write access to its own etcd start key can bypass the cooperating
supervisor. This test cannot establish native seL4 authority, device
containment, physical VideoCore behavior or resistance to hostile hosts.

The [missing driver run](final-qualification-cm5-fleet-no-icd.gz) left
five workers ready and started no map. The first host run reported an
unused replay helper in the normal build. After limiting that helper
to test builds, the [recheck](trace-check.gz) passed policy, formatting,
the pinned trace replay and offline xtask tests without that warning.

# Worker revocation policy after process restart

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base and tool versions](versions.txt) ·
[Setup and recovery](../../../../tools/cm5-pool/README.md#preserve-worker-policy-across-restarts)

## Reproduction and result

On 7522ef99 apply the decompressed [test delta](base.patch.gz) with
git apply. Run the revocation target below. The same test CA and identities
were reused across two jobs. The coordinator first delivered list 18 to
workers with local list 17. After process turnover a coordinator with 17
completed nine maps again. See [baseline](baseline.log.gz) and
[worker and coordinator output](before.log.gz). The default volatile
profile still does this. Never use it as a persistent revocation record.

On this branch [worker storage](../../../../tools/cm5-pool/worker_policy.h)
and [verification](../../../../tools/cm5-pool/revocation.h) preserve signed
local and received histories separately. Only trusted provisioning can
establish the initial minimum. The coordinator cannot change the operator
file. Each new authenticated revision is published before acknowledgement
or further work, including when a certificate is withdrawn.

In [the new run](workers.log.gz), six production worker processes used
separate directories and mutual TLS over Linux loopback with software
Vulkan. All six reported local 17 and received 17 on enrollment, then
local 17 and received 18 on both restarts. The second coordinator offered
17. Slot 0 refused before map 1 and the coordinator aborted. The number
18 in that refusal is the stored minimum. With 18 restored on the
coordinator the third job finished. Each successful job ran 9 maps of
24 tiles and verified the result. These were separate processes on one
x86_64 host.

Additional scenarios used the test build. A conflicting 18 failed,
and withdrawal through either path prevented restart with old policy.
A SIGKILL after staging left a pending record and startup failed closed.
Recovery used a known signed copy. SIGKILL after directory sync but
before acknowledgement preserved the new minimum. An [initial harness
failure](early-limit.log.gz) applied RLIMIT_FSIZE before tile setup and
broke its shared memory allocation. Applying the limit just before
staging produced a real 96-byte partial write and startup refusal.
[All 64 scenarios passed](checked.log.gz), including missing, corrupt,
symlinked, accessible to others and locked state.

## Commands

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md) and
software Vulkan. Run each lab with a fresh private directory.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for suite in revoke members requests; do
        make GUEST_OS=none test-cm5-$suite CM5_LAB="$(mktemp -d)" || exit 1
    done
    make GUEST_OS=none qualification-cm5-six-{sync-,rotate-,crl-,deny-,}replay \
        qualification-cm5-six-{icd,schedule,integrity}-replay policy-check
    make test-host BUILD_TMP_DIR="$(mktemp -d)"

[Membership](members.log.gz) passed 12 scenarios and [requests](requests.log.gz)
passed two. [Archived replays and policy](reg.log.gz) and [host
tests](host.log.gz) passed. Host tests used REMOTEOS_SDL_BIN matching
the [pinned digest](../cm5-join/remoteos-sdl.digest).

## Limits

The directory is trusted local storage. A privileged rollback, a replaced
directory, a disabled service setting or failure before a durable write
can lose policy. Process death does not simulate physical power loss.
There is no remote attestation or guarantee of delivery to offline peers.
These checks do not establish physical CM5, VideoCore, cluster fencing,
seL4 isolation or live migration behavior.

## Arm compatibility run

Using the [six-board setup](../cm5-guest-crl/#reproduction), run

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    make -j6 qualification-cm5-six-sync
    make GUEST_OS=none qualification-cm5-six-sync-replay \
        CM5_SIX_PROOF="$PWD/docs/qualification/dec26/cm5-state"

The [launch extract](launch.txt) and [offline replay](pair.log.gz)
passed. Both runs used identical pool and init binaries. Across 14
QEMU boots the [stale case](six-stale/result.json) admitted six
workers but ran zero maps. The [synchronized case](six-sync/result.json)
verified six maps, ending at sum 4031247. These six seL4-hosted Arm
Linux workers and their Linux coordinator exercised the default
volatile version 3 path. They lacked persistent worker volumes.

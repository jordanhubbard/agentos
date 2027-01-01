# Confirming worker finish across six TLS connections

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and base](versions) ·
[Runbook](../../../../tools/cm5-pool/README.md#optional-finish-confirmation)

The [previous experiment](../cm5-board-finish/) left the coordinator
unable to tell which gateways had accepted finish. Enable CM5_FINISH_ACK=1
with CM5_CRL_SYNC=1 and signed local lists on all participants for
wire v4. A fresh roster binds the protocol at checkpoint creation.
Changing the wire version does not upgrade enrollment or confer new grants.

## Wire contract

The [coordinator](../../../../tools/cm5-pool/network.c) polls all remaining
nonblocking TLS streams under one 30-second monotonic deadline. Each
request is six little-endian 32-bit words, in order. They carry zero,
tag 0x454e4434, final map, slot and two random words from OpenSSL.
The reply replaces only the tag with 0x41434b34. The worker checks
the last synchronized policy map and its assigned slot before acting.
The coordinator checks the entire reply on the original stream,
rejects additional pending plaintext and rechecks the session and time.
An incomplete frame, expired authority or absent stream leaves the
slot unconfirmed. Future data on a separate TLS record is outside
this check. The challenge correlates replies. TLS authenticates them.

A worker acknowledges after leaving the tile loop. An authenticated
gateway also requires a verified board end exchange. The coordinator
trusts this gateway. No retries are issued for ambiguous finish outcomes.
The JSON status records computation. A separate process exit of 3
signals successful computation with at least one unconfirmed worker.
A missing report cannot establish success.

## Measurements

| Six Arm virt boards | Verified tiles | Confirmed mask | Unconfirmed mask | Coordinator exit |
| --- | ---: | ---: | ---: | ---: |
| Current policy | 144 | 63 | 0 | 0 |
| Local withdrawal at gateway zero | 144 | 62 | 1 | 3 |

[First run](boards.gz) and [repeat](validated.gz) used the same
gateway, launcher, loader and image hashes as the [v3 control](v3.gz).
The launcher checked that the v4 coordinator was still running with
no final report while gateway zero was stopped. In v3 the coordinator
exited successfully before release in both cases.
[Signed Ethernet captures and serial logs](boards.tar.gz),
[repeat](repeat.tar.gz) and [v3](v3.tar.gz) record independent boots.
The denied link ends after its final tile reply. The five peers each
record a signed end response. The launcher kills QEMU independently.

[Linux TLS tests](hosted.tar.gz) used software Vulkan. The ordinary
binary rejected a v3 peer and refused v4 checkpoint downgrade before
opening a listener. Restart with v4 restored all nine maps without
pending tiles. Injected bad tag, map, slot, challenge, nonzero map
prefix and trailing byte each prevented confirmation. When slot zero
stopped after half a receipt, the other five confirmed. The harness
observed 30,029 ms from the stop to coordinator exit on this host.
Local filesystem stalls and scheduling can delay deadline observation.

The [initial run](revoke.gz) preceded separate timeout budgets for
confirmation and revocation. [Final tests](final.gz) passed 98 scenarios.
The [first host build](host.gz) exposed a missing stdbool.h include in
the standalone UART reader. The [rerun](host-fixed.gz) passed.
[Regression checks](regressions.gz) include earlier link replays,
malformed requests and policy checks. [Replay](replay.gz) and
[Clang ASan and UBSan](sanitize.gz) rejected a forged all-confirmed
summary. The [clean export](clean.gz) passed the CI replay command.
Replay checks public credentials against the archived lists
with certificate time checks disabled only for historical inspection.

## Run

Use the [Arm build environment](../../runbook.md), OpenSSL 3 and
the [software Vulkan dependencies](../../../../tools/cm5-pool/README.md).
Adjust affinity to available cores.

```sh
set -eu
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
timeout -k 10 300 make GUEST_OS=none CM5_LAB="$(mktemp -d)" test-cm5-revoke
lab=$(mktemp -d)
timeout -k 15 580 taskset -c 0-11 make -j4 GUEST_OS=none CM5_LAB="$lab" qualification-cm5-confirm
for modes in 'confirm-current confirm-denied' 'finish-current finish-denied'
do
    timeout -k 15 440 make GUEST_OS=none CM5_LAB="$(mktemp -d)" \
        CM5_NATIVE_BOARD="$lab/native-auth/image" test-cm5-native-pool \
        CM5_ETHERNET=1 CM5_AUTH=1 cm5_native_modes="$modes"
done
make GUEST_OS=none qualification-cm5-confirm-replay
make test-host BUILD_TMP_DIR="$(mktemp -d)"
```

These are diagnostic board sessions and local TLS workers. This run
does not qualify v4 quorum launches, physical termination, resource
erasure, DMA isolation or VideoCore. Fence unconfirmed nodes before reuse.

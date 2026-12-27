# Signed withdrawal before the first distributed map

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and topology](versions.txt)

## Exercise

The [Make fixture](../../../../mk/qualification.mk) gives worker 2
a valid worker-2.cm5 certificate, signed by the same temporary job CA
as the other leaves. OpenSSL verifies its hostname and chain under
list 16. After revocation the chain check against list 17 must report
error 23. Only worker 2 receives the old list. The
[guest init](../../../../tools/cm5-pool/arm_init.c) selects the DER file
for each participant. The [pool](../../../../tools/cm5-pool/network.c)
prints the accepted list number after local validation in this build.
The ordinary membership checks still run. Worker 0 deliberately tries
the wrong slot before retrying with its own identity in both runs.

The [coordinator](six-revoked/6.log.gz) used list 17. It reported one
identity rejection and one revocation, admitted slots 0, 1, 3, 4 and 5,
and stopped at map 0. [Worker 2](six-revoked/2.log.gz) accepted list 16
locally but never received a welcome. All seven processes exited with
status 2. The [checker](../../../../xtask/tests/cm5_six.rs) compares
worker output to the six VMM console responses and tests altered
captures, including a changed rejection reason and swapped list numbers.

The first pair reached both guest outcomes but the [Make comparison](first-failure.txt)
passed directories to cmp because Make expanded a shell variable.
Direct comparison and [replay](precheck.log.gz) succeeded. The recipe now
compares both named files explicitly. The [fresh pair](live.log.gz)
passed with 14 distinct boot IDs and identical [negative](six-revoked/binaries.sha256)
and [control](six-current/binaries.sha256) application binaries.
The [control coordinator](six-current/6.log.gz) admitted all six workers.
All participants used list 17 from a new issuer. The six stencil sums
matched for 32,771 points each, with 144 tiles and zero retries.
The [compressed capture replay](replay.log.gz) passed both checks.
The [standalone test binary](unit.log.gz) runs two checks by default.
The eight capture tests require separate invocations through Make.

## Reproduction

Use the [Arm lab prerequisites](../cm5-six-deny/) and
[cross compiler setup](../cm5-input/README.md#arm-guest-regression).
Select the four-board Microkit SDK, a fresh private directory and
available CPUs. Each run generates disposable private keys. Never
publish the initramfs or reuse the test issuer.

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 20 1050 taskset -c 0-15 make -j6 qualification-cm5-six-crl
    make GUEST_OS=none qualification-cm5-six-crl-replay
    make GUEST_OS=none qualification-cm5-six-deny-replay qualification-cm5-six-replay qualification-cm5-six-icd-replay qualification-cm5-six-schedule-replay
    make GUEST_OS=none test-cm5-revoke CM5_LAB=$(mktemp -d)
    make test-host

The [host revocation suite](revoke.log.gz) passed 29 scenarios after
[an initial failure](missing-tools.log.gz) with spirv-as missing from
PATH. Provide SPIRV-Tools and Mesa lavapipe for that suite. Use the
[pinned operator build](../cm5-join/remoteos-sdl.digest) for
[test-host](host.log.gz). The [previous guest replays](regression.log.gz)
also passed.

The host provisions keys, clocks, networks and logs. Each worker
runs Linux under its own agentOS VMM on a separate QEMU Arm virt
board. A seventh Linux VM coordinates over six isolated virtual
Ethernet links. This tests admission using preinstalled lists. It
cannot establish dynamic distribution, restart protection, physical
identity, VideoCore operation, DMA isolation or a trusted native CM5
deployment. Replay checks captured output without booting new guests.

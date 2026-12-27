# Revoking a worker after computation

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools](versions.txt) · [Launch extracts](launch.txt)
· [Trust boundary](../../../TCB.md)

## Experiment

Six independent seL4 systems under QEMU each hosted one single-vCPU Arm
Linux worker behind the agentOS VMM and virtio network backend. A seventh
QEMU Linux machine ran the coordinator. Each link was private. Each of
the two jobs had its own issuer and credentials. The [pool and init
hashes](six-withdraw/binaries.sha256) matched [across jobs](six-refresh/binaries.sha256).
Only the coordinator had the next list in its initramfs.

All slots joined over mutual TLS at signed certificate revocation list
16. In both jobs worker 0 first attempted the wrong slot and was refused.
At map 1 the [lab hook](../../../../tools/cm5-pool/network.c) replaced
the list by rename after checking the first complete tile from slot 2
against the stencil reference. The ordinary acceptance check runs
before copying the result, saving a checkpoint or crediting the worker.
The coordinator used OpenSSL to evaluate the new signed list.

|Observation|[Withdrawal](six-withdraw/6.log.gz)|[Control](six-refresh/6.log.gz)|
|---|---|---|
|Offset and length in words|2732 and 1366|2732 and 1366|
|Worker 2 under list 17 in host OpenSSL check|Revoked, error 23|Valid|
|Decision after verification|Denied before acceptance|Accepted|
|Published maps|0|6|
|Coordinator exit|2|0|

All six workers in the withdrawal run reported losing the request stream
during map 1 and exited 2. No retry or completed map was reported. The
control verified all six sums on 32,771 points each, with 24 tiles per
map and zero retries. All seven processes exited 0. The [replay
checks](../../../../xtask/tests/cm5_six.rs) require 14 distinct boot IDs,
compare worker logs against VMM console bytes, verify coordinator
decisions, and reject altered list numbers, stage, identity, retry,
worker progress and publication. Results assume trusted capture and
coordinator code. Refusal cannot retract the input or cancel work already
performed. The hook tests the local update boundary only. No update was
distributed over the network. These are CPU tests with no physical CM5,
VideoCore or DMA claim.

## Reproduction

Use the [previous six-board setup](../cm5-guest-crl/#reproduction),
including the pinned Ubuntu kernel, cross compiler and sysroot.
Keep the private lab and generated images out of version control.
Only the console logs, VMM captures, digests and selected test output
are retained here. Launch extract line numbers refer to the local log.

```sh
export CM5_LAB=$(mktemp -d)
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
timeout -k 20 1050 taskset -c 0-15 make -j6 qualification-cm5-six-rotate
make GUEST_OS=none qualification-cm5-six-rotate-replay
make GUEST_OS=none qualification-cm5-six-crl-replay qualification-cm5-six-deny-replay qualification-cm5-six-replay qualification-cm5-six-icd-replay qualification-cm5-six-schedule-replay qualification-cm5-six-integrity-replay policy-check
VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make GUEST_OS=none test-cm5-revoke CM5_LAB=$(mktemp -d)
make test-host
```

The [standalone Rust run](unit.log.gz) passed two tests and skipped ten
capture tests by design. The [Make replays](reg.log.gz) ran the capture
checks with their fixtures, including the new paired run. The
[host suite](host.log.gz) and all 29 [revocation scenarios](revoke.log.gz)
passed. The guest workloads and seL4 configuration are unchanged.

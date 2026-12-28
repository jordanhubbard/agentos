# Mixed Linux finish confirmation

[Acceptance criteria](criteria.txt) for [#516](https://github.com/jordanhubbard/agentos/issues/516).
The test uses three x86 KVM guests and three AArch64 TCG guests,
six independent Linux initramfs boots, a local three-voter etcd cluster
and a coordinator on one host. Each job runs CPU then Mesa lavapipe
through the same API. Both stages matched the reference for all 196,608
pixels with 44,979 capped and zero errors per stage.

| Capture | Compute dispatches / credits | Confirmed / missing masks | Coordinator exit | Test time |
| --- | --- | --- | --- | --- |
| verified.gz | 24 / 24 | 63 / 0 | 0 | 17.94 s |
| loss.gz | 25 / 24 | 59 / 4 | 3 | 20.66 s |

In the loss run, the harness killed x86 slot 2 during its compute reply.
The coordinator discarded 16,404 bytes and Arm slot 0 retried offset
16,384 once. Map status stayed zero. Slot 2 was the only unconfirmed
worker. A seventh boot using its original grant exited 2 before contacting
the coordinator. The grant records stayed unchanged. The test expects
that denial and the coordinator's exit 3, so both Make invocations pass.
Times cover the Rust integration cases, excluding the preceding builds.

## Reproduce

Follow the [mixed Linux setup](../cm5-fleet-vulkan/#run), including
the Arm etcdctl binary, Mesa libraries and both kernel images. See
[versions](versions) for the base revision, tool versions and input
hashes. Keep the generated keys, initramfs and lab directories private.

```sh
set -eu
umask 077
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for test in fleet-confirm fleet-confirm-cut fleet-cut; do
  timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none \
    CM5_LAB="$(mktemp -d)" "qualification-cm5-$test"
done
make GUEST_OS=none qualification-cm5-fleet-confirm-replay CM5_LAB="$(mktemp -d)"
```

The archive contains selected console logs from verified and loss.
Replay checks architecture, ordered policy receipts, CPU totals,
compute assignments, field summaries and the terminal masks. It rejects
six mutations per run. Only live tests exercise the credentials, data
comparison, process exit and spent-grant reboot. Console replay trusts
the capture host and workers. It cannot authenticate a log independently.

Each compressed command log has a matching exit code in a .rc file.
Healthy was the initial smoke run. Final repeats both v4 cases after
adding CPU accounting checks. Legacy runs the v3 cut scenario.
Replay includes both v3 archive checks and policy-check. Sanitized
runs the v4 replay with Clang ASan and UBSan. Host runs make test-host.
Xtask runs cargo test --locked --offline -p xtask and the formatting
check. Clean-replay uses the staged tree without SDK environment settings.

These are Linux software Vulkan trials. They establish no physical
CM5, VideoCore, independent host failure, seL4 DMA isolation or guest
migration result. An acknowledged finish cannot prove machine shutdown.

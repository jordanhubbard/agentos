# Soak-kdItZg failure and independent restart

The earlier [source](../../dec20/soak-source.sha256) ran for 85087240 ms.
[Cycles](cycles.jsonl) contain 86 complete mixed/transfer pairs in
order from 0 to 85. Mixed cycle 86 failed. See the [result](failure.json),
[response tail](failure.txt) and [raw file hashes](failure.sha256).
The full records are under the previous long checkout's
_build/evidence/soak-kdItZg. No part of this elapsed time counts toward
the next 24-hour run.

Ubuntu reached its prompt and CC accepted input. The expected marker
was absent. Only 142 characters of the 164-byte command appeared in
the captured post-input tail. There was no 30-second probe progress
report. The shared 900-second login deadline may have left little
time for the probe. The original log lacks the remaining time and
cannot establish truncation, queue loss or the exact cause. A make
step includes more work than the console wait. Its duration alone
does not identify a console deadline failure.

## Experiment

For a disposable local checkout with the pinned Ubuntu 26.04 AArch64
ISO and guest inputs, offline SDK, QEMU 10.2.1 and dependencies from
the [runbook](../../runbook.md), use free loopback ports. Run the two
board tests in separate workspaces.

```sh
cargo test --offline -p xtask
make test-host policy-check qualification-desktop-write
timeout -k 15 360 make test-guest-net BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300 QEMU_TEST_SSH_PORT=12747
systemd-run --user --unit=agentos-qualification-soak-1221b \
  --working-directory="$PWD" --property=Nice=5 --property=RuntimeMaxSec=26h \
  --setenv=PATH="$PATH" /usr/bin/make qualification-soak QEMU_TEST_SSH_PORT=12744
```

Do not duplicate a live service. Inspect it with
`systemctl --user status agentos-qualification-soak-1221b` and
`journalctl --user -u agentos-qualification-soak-1221b`.
The new result path is _build/evidence/soak-BbufAN under the
preflight/clean NVMe checkout. This unit started on December 21.
It uses the [initial overlay](inputs.sha256) on base
286709131b2d15fed5b596f61eff1c4a9a7b9257. The [host overlay](host.sha256)
differs only in test code. Neither uses the release disk runner.

The soak now requests 1200 seconds for the mixed QEMU test. The
qualification harness still stops each make child after 1800 seconds.
Each console attempt measures elapsed login time, remaining time
and the smaller of remaining time and profile probe cap. An exhausted
window fails before sending input. The proof interval includes input
delivery. The guest-specific cap starts after send as before. No
fallback command or extra attempt was added. The separate [network
control](console.txt) passed with Buildroot. It does not reproduce the
Ubuntu failure. A future pass at 1200 seconds cannot establish a
900-second startup bound.

## Concurrent test correction

The first [host run](checks.txt) exposed EADDRINUSE in a port release
assertion after the allocator had returned. Immediate rebinding depends
on other processes. The revised test checks the rejected socket identity
among the current process descriptors and reserves both sides of the
intentional collision before exercising allocation. The exhaustion case
also checks descriptor release. The rerun passed, including 200 runs of
the three voter port tests with eight parallel workers and distinct
output files. The first parallel measurement had interleaved output
and was discarded as a count. No production allocator change followed.

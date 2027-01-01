# Saved-pair preflight and serial17 replay

Tested source 9c6e9d4abedf1285e58dbd5a079eefc1f7bd25f6 on Linux x86-64.
These changes cover the host harness and archived data. Physical installation
and power loss remain outside this run ([#468](https://github.com/jordanhubbard/agentos/issues/468)).

## Clean checkout

Use a Git clone with the pinned seL4 and Microkit sources, the installer
lock from boards/installer/pc-rebuild.lock and a populated Cargo cache.

    make -j4 GUEST_OS=none test-host
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none qualification-trace-serial17-replay
    make GUEST_OS=none qualification-trace-serial17-screen

Host checks passed, including 752 xtask library tests (213 ignored).
Management passed 50 tests (76 ignored). The last command **must fail**
on this archive. Zero of three serial17 trials met all cost limits.
[#492](https://github.com/jordanhubbard/agentos/issues/492) remains open.

Before the fix, replay failed with missing files. With the eight local
digest reports present but ignored, the new Git index test failed.
All eight tracked reports matched their original SHA-256 digests in the
clean clone and [replay](../trace-serial17/) passed. The index test
requires Git metadata. It complements the existing content checks.

## Disposable QEMU pair

Follow the [interruption setup](../pair-commit/) with the compact profile.
After install, try fence-qemu-pair with the coordinated flags still set.
It must refuse before boot-1 exists. We compared SHA-256 lists before
and after rejection. Five invalid combinations also ran in subprocess
tests before pair access.

The first interrupt attempt failed its Arm progress check before the
planned exit. The counter advanced from 186 to 3404 in 500183306 ns,
below the 4096 minimum count. The retained pair reported incomplete
boot 1. Separate retained incomplete boots at generations 1 and 2 also
reported the affected generation on check and recovery. No cause has
been established for the timing miss.

A fresh pair with CPU affinity 0,2,4,6,8,10,12,14 and unchanged limits
produced the following [observations](observations.txt) and
[selected result fields](results.json). The first two observation lines
belong to the failed attempt.

1. Interrupt exited 86 after verification. Boot and recovery refused pending
   publication. Finish published boot 1. SHA-256 comparisons covered the
   journal, media and staged versus published result. Repeat finish refused.
2. With observation flags unset per the [fence procedure](../usb-recover/),
   fence-qemu-pair recorded an injected unanswered STATUS at boot 2.
   Ordinary boot refused.
3. Coordinated recover-qemu-pair produced boot 3 with recovery_of set to 2.
   The boot 2 result digest was unchanged. Check accepted next boot 4
   and a second recovery refused.

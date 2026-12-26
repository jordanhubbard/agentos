# AArch64 compute pool on seven QEMU machines

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Initial criteria](criteria.txt) · [Harness](../../../../mk/qualification.mk) ·
[Topology and trust](../../../../tools/cm5-pool/README.md#seven-aarch64-linux-guests)

Each QEMU 10.2.1 Arm virt machine uses four emulated Cortex-A76 vCPUs,
GICv3 and 512 MiB RAM under TCG on one x86-64 host. Each boots the
[Ubuntu kernel](../../../../guest-profiles/ubuntu-e2e.toml) directly with a
test-specific initramfs. Six point-to-point virtio links terminate at
the coordinator, with no TAP, user-mode gateway or host IP addresses.

The first [coordinator](first-6.log.gz) rejected all seven handshakes.
The [first worker](first-0.log.gz) labeled its failed attempt as a denial
even though authentication had failed. The run failed. A diagnostic
[retry](clock.log.gz) observed the guest clock near zero and completed
the original two-step workload after bootstrapping time from the test
certificate file timestamp. The final harness supplies one host epoch
to all guests and requires an explicit identity rejection at the server.
TLS chain, name and time validation remain enabled. This trusts the
launch host and does not provision a production clock.

The final test expands both maps to a sequence of six dependent steps.
Require six authenticated identities, unique boot IDs, four participating
OpenMP threads per worker and exact agreement on all 32,771 values per
step. The ordinary run requires all participants on each map. For the
additional power-off test require one incomplete reply after the fourth
map, a single retry and no further assignments to the lost guest.
The [kernel substitution test](bad.log.gz) passed a text file as the
kernel. Make returned 2 before launch and the scenario recorded false.

## Reproduce

Use an Ubuntu 26.04 x86-64 development host with QEMU system Arm,
GNU Make, cpio, OpenSSL and the normal repository build prerequisites.
Stage the kernel with make fetch-guest GUEST_OS=ubuntu or set
CM5_ARM_KERNEL to the cached Image. The tested cache had SHA-256
94e37ccd7694d894e0d21f3f7c2e964046c77ce1c9208e11aa62fc98eb621696.
The Make target validates this before QEMU launch. For the local
cross toolchain, from the repository root run the following in Bash.
Packages are extracted privately. The [package hashes](packages.sha256)
identify the exact versions tested. Recheck availability if mirrors move.

    repo=$PWD
    work=$(mktemp -d)
    cd "$work"
    mkdir -p cross lists/partial cache/archives/partial sysroot
    touch status
    echo 'deb [arch=arm64 signed-by=/usr/share/keyrings/ubuntu-archive-keyring.gpg] https://ports.ubuntu.com/ubuntu-ports resolute main universe' >ports.list
    opts=(-o Dir::Etc::sourcelist="$work/ports.list" -o Dir::Etc::sourceparts=-
          -o Dir::State::lists="$work/lists" -o Dir::Cache="$work/cache"
          -o APT::Architecture=arm64 -o Dir::State::status="$work/status")
    apt-get "${opts[@]}" update
    apt-get "${opts[@]}" download libc6 libc6-dev linux-libc-dev libgomp1 libssl3t64 libssl-dev libvulkan1 libvulkan-dev libgcc-s1 libgcc-15-dev zlib1g libzstd1
    (cd cross && apt-get download gcc-15-aarch64-linux-gnu cpp-15-aarch64-linux-gnu binutils-aarch64-linux-gnu libgcc-15-dev-arm64-cross)
    sha256sum -c "$repo/docs/qualification/dec25/cm5-arm/packages.sha256"
    for f in *.deb; do dpkg-deb -x "$f" sysroot; done
    ln -s usr/lib sysroot/lib
    for f in cross/*.deb; do dpkg-deb -x "$f" cross; done
    cd "$repo"
    LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu" make qualification-cm5-arm \
      CM5_LAB="$work/results" CM5_ARM_SYSROOT="$work/sysroot" \
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-"
    make test-host

The first link attempt lacked ARM zlib and zstd dependencies of
libcrypto. Both are included above. The Vulkan loader is a link
dependency. Neither job requests GPU execution.

## Results

Both [ordinary](ordinary/result.json) and [worker loss](loss/result.json)
passed in the [final run](final.log.gz). The [ordinary coordinator](ordinary/6.log.gz)
recorded six complete maps with no retries. The [loss coordinator](loss/6.log.gz)
discarded 2,752 bytes, including the 20-byte header, after the other 23
tiles completed. [Guest 1](loss/1.log.gz) stopped after sending half
the payload with a deliberately incorrect first word. Its test init powered
off that VM. The coordinator's 30-second deadline expired. Five remaining
guests completed the reissued tile and all of the final map. Each run
verified 196,626 values and ended at sum 4,031,247. Coordinator kernel
power-down timestamps were 5.649485 and 37.350676 guest seconds,
including boot. These are single observations under TCG.

The [host suite](host-final.log.gz) passed in a local build copy with the
external RemoteOS SDL binary absent and its optional check skipped.
[Executable hashes](binaries.sha256) cover the guest init and compute
programs. Private keys and generated archives were removed after each run.
No claim of physical performance, VideoCore execution, seL4 enforcement,
installation readiness, shared memory or transparent VM migration.

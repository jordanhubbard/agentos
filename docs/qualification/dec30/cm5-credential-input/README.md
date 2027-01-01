# CM5 Linux credential startup · #516

[Criteria](criteria.txt) and [base revision](base). With a writerless FIFO
as ca.pem, the previous [binary](old.sha256) exceeded a two-second
deadline for both [worker](worker.rc) and [coordinator](coordinator.rc).
With the same FIFO both roles now exit 2 at the regular-file check
([worker](worker-after.log), [coordinator](coordinator-after.log)).

The [loader](../../../../tools/cm5-pool/network.c) opens each final
component without following symlinks and with nonblocking mode, checks
the open descriptor, and holds it through the corresponding OpenSSL
[file call](https://docs.openssl.org/3.5/man3/SSL_CTX_use_certificate/).
The [procfs path](https://man7.org/linux/man-pages/man5/proc_pid_fd.5.html)
keeps that call on the checked file even if the directory entry changes.
This requires trusted Linux procfs and trusted parent directories.
Deploy regular files in place of final symlinks. The guard cannot prevent
in-place changes, provide a consistent snapshot across rotations or bound
filesystem stalls. OpenSSL still parses the CA, chain and key and checks
the key pair.

## Reproduction

Use the [pool prerequisites](../../../../tools/cm5-pool/README.md)
and [versions](versions). Run the FIFO commands on each build with
bin set to its pool-net executable. Use separate private lab directories.

```sh
d=$(mktemp -d)
mkfifo "$d/ca.pem"
timeout -k 1 2 "$bin" coordinator 127.0.0.1 0 "$d" software -
timeout -k 1 2 "$bin" worker 127.0.0.1 0 "$d" software - 1
make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-revoke test-cm5-members CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[Network](network.gz) recorded 38 passing scenario rows. The
[18 rejection logs](rejections.log) cover each credential and role
with FIFO (0), final symlink (1) and directory (2). Each test required
exit 2 and the corresponding guard before a five-second alarm. The
[revocation and membership run](revocation.gz) recorded 116 passing
scenario rows including repetitions. [Host tests](host.gz) passed,
including 665 focused tests with 150 ignored.

## Mixed machines

Use the [same staged Linux inputs](../cm5-probe-receipt/README.md)
with work pointing to the Arm cross-toolchain and guest files.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 24,25 26,27 28-31"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$(mktemp -d)"
      CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
timeout -k 10 3400 taskset -c 0-7,24-31 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed "${args[@]}"
```

The x86-64 coordinator ran with three Arm and three x86-64 workers in
QEMU TCG. [Software Vulkan](mixed-vulkan/6.log.gz) verified 196,608
pixels on both CPU and compute paths. On [worker loss](mixed-vulkan-loss/6.log.gz)
the coordinator discarded 16,404 bytes and retried offset 8192 with
zero pixel errors.

[CPU](mixed/6.log.gz) and [CPU worker loss](mixed-loss/6.log.gz) both
verified six steps with final sum 4,031,247 over 32,771 points. The loss
case retried offset 1366 at step five. All four [guest tests](guests.gz)
passed. These are Linux workload retries. Neither guest migration nor
physical CM5, VideoCore, DMA or seL4 isolation was tested here.
A regular encrypted key can still cause an interactive OpenSSL passphrase
prompt on a terminal. The file-type guard alone does not bound that path.

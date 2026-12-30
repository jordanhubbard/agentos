# Unattended CM5 TLS keys · #516

The [regular-file guard](../cm5-credential-input/) lets OpenSSL parse
the checked file. With an encrypted private key on a management
terminal, both roles could still wait indefinitely for operator input.
The [base](base) was tested with a temporary Ed25519 certificate and a
key encrypted with a seven-character test passphrase. Both roles printed
a prompt and [timed out](before.gz) at five seconds (124 each, Make 2).

The [loader](../../../../tools/cm5-pool/network.c) now sets a
[password callback](https://docs.openssl.org/3.5/man3/SSL_CTX_set_default_passwd_cb/)
that declines password requests before loading credentials. The existing
OpenSSL chain, key pairing and mutual TLS checks remain active. Deploy
only unencrypted PEM keys protected by service-account permissions on
trusted storage. There is no interactive unlock path or new secret input.
Blocking storage and malicious in-place edits remain outside this check.

## Acceptance and reproduction

[Criteria](criteria.txt) and [environment](versions). Install util-linux
script and use the [pool build prerequisites](../../../../tools/cm5-pool/README.md).
The [Make test](../../../../mk/qualification.mk) opens a private FIFO
read-write to keep a pseudoterminal live without input or EOF. Each role
must exit 2 at private-key load without prompting or announcing a port.
The [initial fix](after.gz) passed both original cases. The
[final target](prompt.gz) passed those plus both empty-passphrase cases.
The five-second deadline covers each process in this test environment.

```sh
make GUEST_OS=none test-cm5-key-prompt CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

[Host tests](host.gz) passed including 665 focused tests, 151 ignored.

The [first network run](network.gz) on CPUs 16–23 passed the four
terminal cases and 37 scenario rows. The 165-second test command then
timed out (124, Make 2). The [final coordinator](missing-root.log)
recorded five admitted workers with no map. This alone cannot pass
the missing-worker test, which also requires the coordinator to refuse
incomplete admission and all five workers to terminate with exit 2.
The [filesystem timestamps](timestamps) place creation of the coordinator
log about 24.1 seconds before the Make status file. This is shorter than
the normal 30-second initial admission window in
[network.c](../../../../tools/cm5-pool/network.c). File times are
approximate wall-clock observations, not process timers. They do not
identify why earlier scenarios consumed the rest of the suite time.

## Mixed Linux regression

The [four deployments](guests.gz) passed, with three Arm workers, three
x86-64 workers and an x86-64 coordinator per deployment. Use the
[staged guest prerequisites](../cm5-probe-receipt/README.md) and run

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
args=(CM5_ARM_SYSROOT="$work/sysroot" CM5_LAB="$(mktemp -d)"
      CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed "${args[@]}"
```

[CPU](mixed/6.log.gz) and [CPU loss](mixed-loss/6.log.gz) verified six
steps over 32,771 points with final sum 4,031,247.
[Software Vulkan](mixed-vulkan/6.log.gz) and [compute loss](mixed-vulkan-loss/6.log.gz)
verified 196,608 pixels with zero errors. Loss cases discarded 2,752
and 16,404 bytes respectively before retrying the interrupted tile.
This checks Linux application recovery on QEMU TCG. It does not establish
physical CM5 behavior, native seL4 admission, DMA protection, VideoCore
support or guest migration.

## Network repeat

A [fresh run](network-repeat.gz) on CPUs 16–31 passed all four terminal
checks and 38 scenario rows with the same 165-second suite limit. The
[coordinator](repeat-root.log) refused five workers before map one.
The missing-worker test also checked all expected process exits.
This is one successful run with different CPU affinity. The earlier
timeout remains a failure and the suite has limited timing margin.

```sh
taskset -c 16-31 make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
```

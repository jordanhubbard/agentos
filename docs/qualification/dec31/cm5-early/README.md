# Mixed Linux startup evidence · #516

[Original criteria](criteria.txt) and [placement repeat](repeat-criteria.txt)
apply to the direct TCG tests only. Three AArch64 workers (even
slots), three x86-64 workers (odd slots) and an x86-64 coordinator
(slot 6) use private QEMU streams. All run Linux. Software Vulkan
runs on CPUs. No native seL4, physical CM5, VideoCore or DMA result
follows from these tests.

## What failed

The [previous silent console](../cm5-collect/guests/mixed/3.log.gz)
shows only emulator termination. [Replay](silent/startup.jsonl)
cannot locate that failure. Earlier quiet x86 boots lack the new
kernel markers even when Linux started.

An [early console pilot](pilot.gz) passed CPU before the checker
was introduced. In the [first series](series.gz), Vulkan with and
without loss and normal CPU passed. [CPU loss](series/mixed-loss/result.json)
failed. The [coordinator](series/mixed-loss/6.log.gz) verified all
six steps and sum 4,031,247. [Worker 1](series/mixed-loss/1.log.gz)
reported an RCU stall at guest time 61.585511 s (line 413), a
59,992-jiffy timer wakeup delay and 60,002 jiffies of starvation.
Linux logged the attempt to run /init at 64.920603 s and power down
at 68.316195 s. No user startup records survived on that console.
The missing records alone already failed the live check.

A worker panic injection on separate masks and sockets overlapped
that run. Neither host contention nor a specific timer defect has
been established. The earlier silent failure may have a different
cause. Both [CPU repeats](repeat.gz) passed with the original masks
and unchanged deadlines. The repeat with loss recovered at map five.

## Reading the evidence

Each startup.jsonl row gives one-based serial line numbers. Zero means
unobserved. x86 requires the pinned Linux version, early UART, four
CPUs and /init in order. Arm retains quiet boot. All slots require a
clock record, matching architecture and slot, boot UUID syntax and
ready links in order. The checker rejects duplicate stages, kernel
panic, selected RCU stall messages and link failure across the whole
capture. It inspects regular files up to 4 MiB with complete lines of
at most 4095 bytes including newline. Unrecognized text is ignored.
The evidence is diagnostic and assumes a trusted private lab directory.
Console output cannot authenticate a worker. The existing TLS, workload,
loss and shutdown gates still apply. Enabling printk can affect timing.

The live.jsonl files preserve original output. The first series and
faults predate stricter UUID and clock validation and explicit RCU
detection. The silent case is an offline replay. Each startup.jsonl
and startup.rc records final reader output and exit status. Top-level
rc files are Make command outcomes. Logs omit credential files.

## Reproduce

Run `make GUEST_OS=none test-cm5-startup` for bounded replay and
mutations. For live launches set work as in the
[guest setup](../../dec30/cm5-probe-receipt/README.md).
Use a fresh lab per command. See [CPU topology](cores).

```bash
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
args=(CM5_ARM_SYSROOT="$work/sysroot"
      CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
CM5_LAB=$(mktemp -d) timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed "${args[@]}"
CM5_LAB=$(mktemp -d) timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none qualification-cm5-mixed "${args[@]}"
export CM5_QEMU_CPUS="0,1 16-19 4,5 20-23 8,9 24-27 12-15"
CM5_LAB=$(mktemp -d) timeout -k 10 3400 taskset -c 0-27 make GUEST_OS=none qualification-cm5-mixed-vulkan qualification-cm5-mixed "${args[@]}"
```

The [missing init](negative/live.jsonl) override panicked the coordinator
at line 444 before any worker launched. The [worker override](slot/live.jsonl)
panicked slot 3 at line 417 and the coordinator failed the link barrier
at line 446. Both commands exited 2. The exit trap reported all seven
slots, including empty preinitialized logs. To reproduce these historical patches, use commit
`536787cc99a68c402a20fc0aeb72ba14d6b6eb06` and the
first CPU masks above for fault, or CPUs 16-31 in consecutive pairs
for workers and 28-31 for the coordinator for slot. Expect a Make
override warning and failure. These patches only change a temporary recipe.

```bash
kind=slot
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
lab=$(mktemp -d)
sed -n '/^test-cm5-arm: build-cm5-arm/,/^$/p' mk/qualification.mk >"$lab/launch.mk"
gzip -dc docs/qualification/dec31/cm5-early/$kind.patch.gz | patch "$lab/launch.mk"
CM5_LAB=$lab timeout -k 10 3400 taskset -c 16-31 make -f Makefile -f "$lab/launch.mk" GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed "${args[@]}"
```

## Final checks

The [wider placement](wide.gz) passed all four scenarios with 28
successful startup rows. Each x86 worker used four separate host
cores. CPU runs verified six steps over 32,771 points and sum 4,031,247.
Both Vulkan runs verified 196,608 pixels with zero errors. Loss runs
retried on map five for CPU and map two for compute. All six repeat
and wider reports matched final offline replay byte for byte. The
different core type, scheduling and concurrent load prevent attributing
success to affinity. Keep the original failure open.

The [host suite](host.gz) passed, including 669 focused xtask tests
with 154 ignored. [ASan and UBSan](san.gz) passed the same 13 archived
cases and 13 mutations. Both injected recipe patches reconstructed their
test inputs exactly. An independent [compact media check](media.gz)
passed all three checks on the [previous kit](../compact-media/).
That checks enrolled diagnostic bytes only. Installer and management
sources have changed since enrollment. This harness change makes no
new seL4 OS claim.

```sh
make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
make GUEST_OS=none test-cm5-startup CC="gcc -fsanitize=address,undefined -no-pie -fno-sanitize-recover=all"
make GUEST_OS=none qualification-compact-preflight
```

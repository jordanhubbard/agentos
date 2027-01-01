# Mixed Linux tick selection and console consistency · #516

[Base](base) · [Placement and cases](criteria.txt) · [Follow-up](binding-criteria.txt) · [Initial launcher change](pilot.patch.gz)

In the [previous CPU-loss failure](../cm5-early/series/mixed-loss/1.log.gz),
Linux reported starvation and a missed timer wakeup while CPU 0 was in
the idle path. The default Linux configuration can suppress scheduling
ticks during idle. The [Linux timer documentation](https://docs.kernel.org/timers/no_hz.html)
describes `nohz=off` for requesting periodic ticks instead. That trades
additional interrupts and potentially higher idle cost for regular
wakeups. The following test changes the kernel arguments of x86-64
Linux slots 1, 3, 5 and 6 only. Arm workers 0, 2 and 4 retain their
quiet command line. All seven still have four virtual CPUs under TCG.
No IRQ count or idle residency is inferred from command-line evidence.

## Reproduction

Use [the pinned Linux inputs](../cm5-early/#reproduce) and Bash. Set
work to the cross-toolchain and kernel staging directory as there.
Choose a private lab per command. The affinity list is slot ordered.

```bash
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu:$LD_LIBRARY_PATH"
args=(CM5_ARM_SYSROOT="$work/sysroot"
      CM5_X86_KERNEL="$work/x86/boot/vmlinuz-7.0.0-14-generic"
      CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$work/sysroot -B$work/cross/usr/bin/aarch64-linux-gnu-")
CM5_LAB=$(mktemp -d) timeout -k 10 3400 taskset -c 0-15 make GUEST_OS=none test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_X86_TICKS=periodic "${args[@]}"
```

Choose `stock` to omit the option. For CPU without loss use `mixed`.
The software Vulkan cases use `mixed-vulkan` and `mixed-vulkan-loss`.
The 90-second link rendezvous and 120-second per-QEMU timeout remain.
Use the sequence below to reproduce the workload on the final source.
The host was shared and affinity did not reserve CPUs.

## Console substitution

During the pilot, replacing periodic1's slot 2 with stock1's ARM log
still produced [seven successful rows](splice-before.jsonl). The
[corrected check](splice-after.jsonl) rejects slot 2. This is an
offline substitution of genuine captures. It demonstrates incorrect
attribution of boot evidence. No TLS credential was substituted.

The launcher now saves launch.epoch, passes its value directly to
the checker, and requires the same issued value in each init record.
Linux x86 must print the expected full kernel command between early
UART and SMP exactly once, including the same epoch. An unknown nohz
argument, duplicate boot UUID or wrong tick profile also fails.
Each JSON row contains the requested profile and kernel command line
number. Arm rows show unchanged and zero. Legacy no-argument replay
still supports the earlier [startup archive](../cm5-early/).

These checks assume a private directory. A seconds-resolution epoch
can repeat, boot IDs are guest assertions, and a writer can forge
logs. This does not authenticate a launch or prove hardware isolation.
TLS membership, computation, retry, result and exit checks are separate.

## Capture provenance

stock1 used the base launcher before the pilot change. For the next
six deployments, apply pilot.patch.gz to the base with git apply.
The initial launcher did not save launch.epoch. Those seven archives
derive that file from the coordinator kernel command for retrospective
validation. live.jsonl is the original report. startup.jsonl and
startup.rc record the stricter offline replay. The final two runs
use the launcher's own epoch file. The order file records UTC start
times for the timed launches after stock1. Their time files give
elapsed, user and system seconds for the whole Make command, including
build and teardown. Top-level rc files are command exits.

## CPU loss observations

Guest seconds when Linux reported attempting /init, on independent
guest clocks, rounded to milliseconds.

| Run | Worker 1 | Worker 3 | Worker 5 | Coordinator |
|---|---:|---:|---:|---:|
| [stock1](stock1/) | 2.135 | 2.124 | 2.115 | 1.726 |
| [periodic1](periodic1/) | 2.013 | 2.019 | 2.002 | 1.740 |
| [periodic2](periodic2/) | 2.133 | 2.198 | 2.135 | 1.756 |
| [stock2](stock2/) | 2.031 | 2.012 | 2.009 | 1.751 |

All four deployments used identical worker binary pin lists. Each
lost worker 1 on map five, discarded 2,752 bytes at 23 completed
tiles, retried and verified sum 4,031,247 on step six. All 28 startup
checks passed. Neither arm reproduced the earlier stall, so this
comparison cannot identify its cause or demonstrate a fix. Keep the
default configuration. No native seL4, physical VideoCore or hardware
timing claim follows.

The timed [stock2](stock2.time) used 37.41 user and 5.29 system
CPU seconds over 43.99 seconds elapsed. [periodic1](periodic1.time)
and [periodic2](periodic2.time) used 53.42 + 5.45 and 54.87 + 6.25
CPU seconds over 43.55 and 44.04 seconds respectively. This is a
possible host CPU cost, with only one timed control and no attribution
to a specific component.

## Other scenarios

Next [cpu](cpu/) passed all six steps without a cut. [gpu](gpu/)
and [cut](cut/) verified all 196,608 Mandelbrot pixels on both CPU
and software Vulkan with zero errors. The former credited 24 tiles
in 24 dispatches. The latter discarded 16,404 bytes at worker 1
loss on map two and credited 24 in 25. [finalstock](finalstock/)
and [finalperiodic](finalperiodic/) both passed normal CPU with
the stricter live checks. The nine deployments account for 63
successful startup rows. The eight profile-aware live reports match
stricter replay byte for byte. The first live report lacks profile
fields. The prior failed CPU-loss and silent cases remain in the
[original replay](../cm5-early/).

[Host](host.gz) passed with 669 focused tests and 154 ignored.
Both console replays passed with [ASan and UBSan](san.gz). Tests
cover opposite tick profiles, incorrect launch times, the substituted
Arm log, duplicate boot ID, missing or duplicate kernel command,
conflicting nohz values, unknown nohz argument and a changed kernel
epoch. [Make refusals](refusals) cover a misspelled mode on mixed
and periodic mode on ordinary.

```sh
make GUEST_OS=none test-cm5-ticks test-cm5-startup
make GUEST_OS=none test-cm5-ticks test-cm5-startup CC="gcc -fsanitize=address,undefined -no-pie -fno-sanitize-recover=all"
taskset -c 0-15 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

## Injected worker failure

A final independent [slot](slot/) launch used the updated
[temporary recipe patch](slot.patch.gz). Use the slot command from
[the earlier experiment](../cm5-early/#reproduce) on this source,
substitute cm5-periodic for cm5-early in the patch path, and add
`CM5_X86_TICKS=periodic` to Make. This uses CPUs 16–31 and a fresh
private lab. The older slot patch no longer applied after the
command-line change.

The extra rdinit argument invalidated the expected command at line 98.
Slot 3 panicked at line 417. The coordinator reported SIGALRM at
line 447 and exited 99 before any map. Make returned 2. The saved
startup check returned 1 and reproduced the live seven rows. The
[final host](host-final.gz) and [sanitizer](san-final.gz) runs include
this extra replay. See [versions and CPU topology](versions).

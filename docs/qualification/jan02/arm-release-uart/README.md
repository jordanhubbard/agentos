# Arm release kernel and UART polling

[Issue 468](https://github.com/jordanhubbard/agentos/issues/468) ·
[Criteria](criteria.txt) · [Inputs](versions) · [Reader](../../../../xtask/tests/management/period.rs)

The [first release comparison](../../jan01/arm-progress-period/)
saw higher minimum progress with release, but its slowest submission
was 24.9 ms slower than debug. An [earlier debug experiment](../../jan01/arm-uart-period/)
halved the polling periods. One series missed and the repeat passed.
Here we test the combination with contemporaneous controls for both
the original debug target and the unmodified release target.

* A uses Microkit 2.3.1 debug. B uses release with the same
  [system description](../../jan01/arm-uart-period/stock.system).
  SDK configuration changes the kernel and linked user components together.
* C uses the [shorter periods](../../jan01/arm-uart-period/uart.system)
  with the release build. For the physical UART driver in the model
  and its virtualizer, 500/10000 becomes 250/5000 microseconds.
  For the controller 1000/10000 becomes 500/5000. B and C must have
  identical CNode reports and all seven user ELFs. No UART register
  changes. [PL011 FEN](https://github.com/qemu/qemu/blob/v10.2.1/hw/char/pl011.c#L74)
  is already set by [0x70](../../../../boards/rpi5/port.c#L21).
* All three use one Cortex-A57 vCPU, a passive private service and the
  original worker reservation of 2000/10000 microseconds. The x86 KVM
  management VM and Arm virt emulator start fresh for each job. The
  release configuration lacks debug printing. All arms wait one second
  instead of parsing a readiness banner. Only the SSH placement, six UART
  replies including the 4096 minimum at reply four and independent lookup
  establish successful progress. Submission timing includes SSH and host
  sampling and excludes lookup.

## Reproduction

Follow the [manager and SDK prerequisites](../../jan01/arm-progress-period/).
Use a private filesystem on the Linux KVM host. ARM_INPUTS contains the
pinned sdk.tar.gz. MGMT_DEPS supplies the trusted inputs for the manager.

```sh
set -eu
umask 077
export MGMT_PROFILE=compact TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
lab=$(mktemp -d)
export ARM_PERIOD_OUT="$lab/images" MGMT_RESULT="$lab/live"
make GUEST_OS=none arm-progress-images
make GUEST_OS=none arm-progress-release-image
make GUEST_OS=none arm-release-uart-image
taskset -c 16-23 make GUEST_OS=none test-arm-release-uart
```

## Observations

[All twelve trials](live/screen.json) and the [comparison](series.gz)
passed. The release build with shorter polling qualifies for a separate
disk experiment under the stated criteria.

| Variant | Passed | Lowest fourth count | Slowest submission (ms) |
|---|---:|---:|---:|
| Debug | 4/4 | 5141 | 1333.682 |
| Release | 4/4 | 6853 | 1246.233 |
| Release with 5 ms polling | 4/4 | 7401 | 1034.088 |

The measured series reused a previously pinned stock image and SDK with
fresh [release](release.gz) and [short-period](uart.gz) builds.
A subsequent [clean build](clean.log.gz) from the pinned SDK archive
reproduced all three images byte for byte. The [management tests](management.gz)
passed 83 with 102 ignored. Replay also rejects missing launch records
and substituted image digests in all three arms. [Host checks](host.log.gz)
passed. To replay without booting, run

```sh
cargo test --locked --offline -p xtask --test management -- --exact period::replay_release_uart
```

These are four samples per variant on shared CPUs. The maxima do not
establish a deadline, explain the earlier timing variation or qualify
a change to the default schedule. No board firmware, disk, PC peer,
actual Pi controller, physical hardware or release artifact was tested.

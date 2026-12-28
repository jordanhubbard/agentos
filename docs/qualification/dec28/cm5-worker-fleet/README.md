# Six Linux workers with one start grant per identity

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Versions and input hashes](versions.txt) ·
[Harness](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)

## Reproduce

Use the [race prerequisites](../cm5-worker-race/#run), including the
x86 kernel in CM5_RACE_KERNEL, quorum tools, and the
[ARM kernel and cross sysroot recipe](../../dec25/cm5-arm/#reproduce)
through the return to the repository root. Retain its Bash work and
opts variables. Use an isolated host and disposable private directories.
Each guest image contains private test keys. The lab requires QEMU
user networking and 24 available logical CPUs for the recorded affinity.

```sh
set -eu
umask 077
(cd "$work" && apt-get "${opts[@]}" download etcd-client=3.5.16-10 &&
 echo 'f40a9773d8f940e5bdc06baeebc309cbdeba323392be0b9797bca08a7e7c711b  etcd-client_3.5.16-10_arm64.deb' | sha256sum -c - &&
 dpkg-deb -x etcd-client_3.5.16-10_arm64.deb client)
export CM5_ARM_CTL="$work/client/usr/bin/etcdctl"
export CM5_ARM_SYSROOT="$work/sysroot"
export CM5_ARM_CC="$work/cross/usr/bin/aarch64-linux-gnu-gcc-15 --sysroot=$CM5_ARM_SYSROOT -B$work/cross/usr/bin/aarch64-linux-gnu-"
export LD_LIBRARY_PATH="$work/cross/usr/lib/x86_64-linux-gnu"
for test in worker-fleet worker-race quorum; do
  lab=$(mktemp -d)
  timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none \
    "qualification-cm5-$test" CM5_LAB="$lab"
done
```

## Observations

Each slot booted a four-vCPU guest. Even slots used QEMU virt,
Cortex-A57 TCG and 1 GiB each. Odd slots used q35, KVM host CPU
and 512 MiB each. Two restricted user-mode TCP forwards per guest
relayed the TLS streams to one etcd endpoint and one coordinator.
The three voters and coordinator ran on the same Linux host. Each
worker had its own certificate, scoped client profile and private
copy of policy 17. The controller read back all six start records
at version one. No other workers ran in the fleet scenario.

The [fleet test](final-qualification-cm5-worker-fleet.gz) passed
in 15.91 seconds inside Cargo. The [coordinator](final-coordinator.log.gz)
verified six steps of 32,771 points ending at sum 4,031,247.
Each worker completed four tiles per step in this run. Scheduling
can vary. The checker requires positive credit per slot on each map,
24 total tiles per map and zero retries. All six distinct boots
acknowledged policy on all six steps and exited successfully.
See [0](final-arm0.log.gz), [1](final-x86-1.log.gz),
[2](final-arm2.log.gz), [3](final-x86-3.log.gz),
[4](final-arm4.log.gz) and [5](final-x86-5.log.gz).

The [prebuild](prebuild-qualification-cm5-worker-fleet.gz) caught an
empty test selection before the Rust test existed. The
[pilot](pilot-qualification-cm5-worker-fleet.gz) failed because the
checker expected every worker to report slot zero. The rerun checks
the actual slot and every step. Substituting /dev/null for CM5_ARM_CTL
[failed before launch](bad-client-qualification-cm5-worker-fleet.gz).
The [duplicate race](final-qualification-cm5-worker-race.gz) admitted
only one copy of slot zero. Each .rc file records the command exit code.

This lab measures functional behavior only. It establishes no seL4
isolation, physical CM5 or Ryzen support, GPU execution, Gigabit
performance, persistent fencing after a crash or cross-ISA VM migration.

The [quorum regression](final-qualification-cm5-quorum.gz) passed in
61.63 seconds. [Host checks](host.gz) passed with cargo fmt -p xtask
-- --check, make GUEST_OS=none policy-check, make test-host using a
fresh BUILD_TMP_DIR and cargo test --locked --offline -p xtask
(686 passed, 78 ignored). The three integration targets explicitly
select their ignored tests and require one pass each. No OS gate
claim is made for these Linux lab changes.

# Bind heterogeneous Linux workers to a launch

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Base and versions](versions.txt) ·
[Protocol and upgrade](../../../../tools/cm5-pool/README.md#job-bound-linux-fleet-v3)

## Why

The [v2 enrollment](../cm5-bind/) pins the coordinator certificate.
Two jobs can use the same leaf. The previous mixed coordinator could
start without an issuer grant and did not compare launch scopes.
The [v3 mixed fixture](../../../../xtask/src/qualification/quorum/cm5/worker_race.rs)
now obtains the coordinator's own one-use grant, uses distinct private
checkpoint and policy directories and checks the consumed key after
listen. All six guests use separate worker grants, not transferable seL4
capabilities. The [transaction](../../../../tools/cm5-pool/permit.h)
retains the same per-identity start key. The [TLS protocol](../../../../tools/cm5-pool/network.c)
checks the job, epoch and program together. Unlike the [native gateway](../cm5-job-scope/),
Linux workers can run a local shader. Replacing the shader digest
with the scope alone would lose the program identity.

The trusted issuer, launchers, credential storage, binaries and three
etcd voters share one Linux host. Each QEMU machine boots its own
Linux kernel with four vCPUs and 1 GiB. Arm uses virt with Cortex-A57
TCG and x86 uses q35 with KVM. Restricted TCP relays carry voter and
pool TLS traffic. Worker probes can run after consuming a grant but
before coordinator admission. Key holders can fabricate hello fields.
No remote attestation, hardware fencing, real VideoCore performance,
DMA containment or cross-host failure tolerance follows from this run.
The general OS gate was not rerun for these host-tool changes.

## Repeat

Follow the [Linux fleet setup](../cm5-fleet-vulkan/#run) and the
[native setup](../cm5-strict/#repeat). Keep private keys, initramfs
files and store data private. Use new directories and serialize
fixed job ID scenarios. Adjust CPU affinity for the host.

```sh
set -eu
umask 077
export CARGO_NET_OFFLINE=true TMPDIR=/var/tmp
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for test in fleet-scope worker-fleet fleet-vulkan fleet-shader fleet-binding fleet-no-icd fleet-cut fleet-cpu-cut fleet-scope worker-fleet worker-race quorum
do
    timeout -k 10 350 taskset -c 0-15 make GUEST_OS=none "qualification-cm5-$test" CM5_LAB="$(mktemp -d)"
done
for test in native-quorum native-restart
do
    timeout -k 15 590 taskset -c 0-15 make -j6 GUEST_OS=none "qualification-cm5-$test" CM5_LAB="$(mktemp -d)"
done
export CM5_QEMU_CPUS="16,17 18,19 20,21 22,23 24,25 26,27 28-31"
for test in fleet-replay fleet-cut-replay native-auth
do
    timeout -k 10 590 taskset -c 16-31 make GUEST_OS=none "qualification-cm5-$test" CM5_LAB="$(mktemp -d)"
done
cargo fmt -p xtask -- --check
make GUEST_OS=none policy-check
taskset -c 20-27 make test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 20-27 cargo test --locked --offline -p xtask
```

For the v2 compatibility run use a separate checkout of the base
commit in versions.txt. Copy only network.c, checkpoint.c, checkpoint.h
and permit.h from this change into tools/cm5-pool there. Export
CM5_ARM_KERNEL pointing to the pinned Arm Image and run the prior
qualification-cm5-fleet-binding target with taskset -c 16-31 and a
fresh CM5_LAB. It uses the original Make flags and v2 fixture.

## Observations

* [Host suite](host.gz) passed with 690 Rust tests passing and 88
  ignored in the default Rust run. Make selects the live scenarios
  explicitly. The first scope trial preceded adding the shader case.
  The run and final prefixes distinguish the repeated trials.
* [Scope mismatch](run-fleet-scope.tar.gz) with the correct certificate
  and program allowed only slots 0 and 1 to join. Slots 2 and 3 spent
  a different epoch. Slots 4 and 5 spent the correct epoch for a
  different job. Each pair included one worker of each architecture.
  The coordinator refused four profiles, sent no policy and left
  the checkpoint directory empty.
* [Shader mismatch](final-fleet-shader.tar.gz) used identical job and
  epoch on all six. An extra SPIR-V OpName changed the [bytes](final-fleet-shader.sha256)
  on slots 2 through 5. Both modules passed spirv-val. All six workers
  passed the local probe. Only slots 0 and 1 joined. No map ran.
* Both [v3](final-fleet-binding.tar.gz) and [v2](v2-fleet-binding.tar.gz)
  retained two TLS refusals, two grant refusals before coordinator
  contact and two matches. Neither incomplete roster started work.
* [CPU](run-worker-fleet.tar.gz) verified six maps of 32,771 points.
  [Mandelbrot](run-fleet-vulkan.tar.gz) verified 196,608 pixels in
  each of the CPU and software Vulkan maps with zero errors. All 24
  compute dispatches matched credits without retries. Vulkan used
  Mesa lavapipe. Both historical dispatch replay targets passed.
* [Absent driver](final-fleet-no-icd.tar.gz) spent all six starts.
  Arm slot 2 failed its probe. Five peers joined and no map ran.
  [Compute loss](final-fleet-cut.tar.gz) discarded 16,404 partial bytes
  from x86 slot 2 and retried on Arm. The check matched 25 dispatches
  to 24 credits. The rebooted guest failed before coordinator contact.
* [CPU loss](final-fleet-cpu-cut.tar.gz) discarded 2,752 partial bytes.
  A single retry completed map 5. The coordinator refused map 6 with
  slot 2 missing. A reboot against one isolated voter failed despite
  that voter's local start record. [Recovery](final-qualification-cm5-fleet-cpu-cut-quorum.gz)
  advanced the election term from 2 to 3 after restarting all voters.
  The six start records were unchanged and a new boot with the same
  grant failed before coordinator contact.
* [Repeat scope](final-fleet-scope.tar.gz) and [repeat CPU](final-worker-fleet.tar.gz)
  passed. The [two-kernel race](final-qualification-cm5-worker-race.gz)
  admitted one guest. [Legacy quorum](final-qualification-cm5-quorum.gz)
  verified and restored nine maps in both policy modes.
* [Native dispatch](final.log.gz) completed 144 tiles with no retries.
  [Native restart](single.log.gz) restored one and executed 143 after
  local teardown. Both runs denied 24 incomplete launch configurations.
  [Diagnostic compatibility](reg-qualification-cm5-native-auth.gz) passed
  all five cases, including 145 executions for 144 credits after one
  acknowledgement was lost. Retries still require pure work.

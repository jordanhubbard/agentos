# Worker digest file admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) · [base](base) · [criteria](criteria.txt) · [build and source identities](config.txt)

The Linux coordinator previously opened CM5_WORKER_DIGESTS with blocking
stdio before checking the file type. A FIFO with no writer could hold the
process before the TCP listener and its admission deadline existed. This
requires access to the operator's file or configuration. No network peer
supplies that path.

The [original coordinator](baseline.gz) failed the new five-second child
alarm test at the [FIFO case](before.txt). To reproduce, apply only the
test_network.c change to the base and run the network command below.
The alarm survives exec. A signal, wrong exit code or missing diagnostic
fails the test.

The coordinator now opens once with nonblocking, no-follow and no
controlling terminal flags and checks the descriptor for a regular file
before parsing it. The parent directory, file contents and local filesystem
remain trusted. This does not bound a stalled filesystem, authenticate a
binary measurement, or prevent a trusted operator from editing in place.
Deployments using a symlink at the last component must supply the regular
file directly. No wire format, worker deadlines or checkpoint layout changed.

## Reproduce

Use the [toolchain and SDK setup](../cm5-completion/README.md) including
the Arm sysroot, compiler, ISO, CPU masks and software Vulkan environment.
Point CM5_X86_KERNEL at the Ubuntu 7.0.0-14 generic kernel. The Make rule
checks both kernel hashes. Use independent local directories.

```sh
taskset -c 16-23 make GUEST_OS=none qualification-cm5-network CM5_LAB="$(mktemp -d)"
taskset -c 16-23 make -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
taskset -c 0-23 make -j6 test-cm5-arm CM5_ARM_CASE=mixed-loss CM5_LAB="$(mktemp -d)"
```

## Results

The [network run](network.gz) passed 36 scenarios on loopback including
seven invalid pin inputs in the malformed scenario. The coordinator
rejected a reader-only FIFO, a final symlink to valid pins, a directory,
missing file, truncation, extra records and nonhex data with exit 2
before announcing a port. Repinning rejected stale checkpoint data.
Ordinary joins and resume succeeded. [Host](host.gz) and [final host](host-final.gz)
both passed with 657 focused tests and 135 ignored.

The [first mixed build](mixed.gz) lacked the x86 kernel at the default
path. With CM5_X86_KERNEL set to the pinned cached image, [slot 2](retry/2.log.gz)
failed the timed TCP connect and the [first boot attempt](retry.gz) hit
the QEMU timeout. An [unchanged repeat](repeat.gz) passed. These logs
establish an intermittent failure during connection setup. They do not
establish its underlying cause.

The direct mixed Linux initrds now reuse the six-board lab's TCP
rendezvous on private links. The host starts workers after seeing the
coordinator's preflight listener. Each init waits for a successful
rendezvous child before executing its pool binary. The child alarm is
90 seconds. The first boot's expired connection cannot be replayed as
a successful admission. The preflight checks connectivity only and
does not guarantee continued availability through TLS setup.

Run the above Arm command with CM5_ARM_CASE=mixed for the healthy case.
Each run uses a fresh directory, x86-64 coordinator, three Arm and three
x86-64 workers, four virtual CPUs each and TCG. Logs under each run
directory use 6 for the coordinator. Slots 0, 2 and 4 are Arm.

### Link checks and fault injection

The first barrier build (first arm_init.c digest in config.txt) passed
[healthy CPU](normal/6.log.gz), [CPU cut one](barrier1/6.log.gz),
[CPU cut two](barrier2/6.log.gz) and [software Vulkan cut](vk2/6.log.gz).
The loss runs powered down x86 slot 1 during a reply. Both CPU runs
discarded 2,752 bytes, retried one tile and verified six steps with
final sum 4,031,247.

For the absent-link test, start the healthy mixed command in a new lab.
Once the coordinator prints CM5_LINKS_LISTENING, terminate only the
new slot 2 QEMU before its init reaches rendezvous. Verify the executable
is qemu-system-aarch64 and its stdout resolves to this run's
arm/mixed/2.log. Expect a failed Make run, no CM5_LINKS_READY, no
announced pool port and no map. The [first cut](cut.txt) produced
[exit 99](absent/6.log.gz) but also printed a misleading Success suffix
because a failed child status was formatted with perror. The final
initrd (second digest) reports child signals and exit codes explicitly
and handles EOF separately from system errors.

For software Vulkan use CM5_ARM_CASE=mixed-vulkan-loss. The [other
initial Vulkan run](vk/6.log.gz) recorded guest poweroff at 112.15 s,
close to the harness's 120 s wall timeout. Its x86 slot 3 was slow
to produce output but reached preflight. Preserve the tight margin
when interpreting results. CPU masks for vk, cpuA and healthy were
16,17 18,19 20,21 22,23 24,25 26,27 28-31 within host CPUs 16-31.
Other runs used CPUs 0-23 and the linked setup. Runs overlapped on
this host. These are functional results only.

### Final initrd

[Host checks](host-check.gz) passed again. The [healthy mixed job](healthy/6.log.gz)
and [first loss](cpuA/6.log.gz) each verified the six expected steps.
[Second CPU loss](cpuB/6.log.gz) repeated the same single retry
and final sum. [Vulkan loss](gpuA/6.log.gz) discarded 16,404 bytes,
retried once and verified all 196,608 pixels with zero errors.
The [dispatch trace](gpuA/dispatch.log.gz) matched 25 dispatches
to 24 credited tiles. Each of these four successful runs has seven
CM5_LINKS_READY records across seven guests.

After the [second cut](deny-cut.txt) the [coordinator](deny/6.log.gz)
reported signal 14 and exit 99 with no pool listener announcement,
join or map. The [run](deny.gz) correctly remains failed. No dispatch
or authentication is permitted on the preflight socket.

These runs exercise Linux initrds, CPU compute and Mesa software Vulkan.
They establish no physical CM5, VideoCore, seL4 isolation, DMA or VM
migration result. No OS gate was run for this Linux lab change.

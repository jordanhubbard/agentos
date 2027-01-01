# Missing Vulkan driver on one of six Arm workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight](criteria.txt) · [Versions and inputs](versions.txt)

## Boundary and failure

The [fixture](../../../../mk/qualification.mk) builds an Arm Linux
initramfs for each slot. In six-no-icd it withholds lvp_icd.json
only from worker 2. The build counts manifests inside the actual
cpio archives before compression. The shader, driver library and
worker certificate remain provisioned. The control restores the
manifest. The Make target compares the init, pool and SPIR-V binaries
byte for byte across the two builds. Credentials, timestamps and boot
identifiers differ. The disposable CA and guest images stay private.

Each of six independent QEMU Arm boards runs agentOS and one Linux
guest. A seventh Arm Linux VM coordinates the job over six private
virtual Ethernet links. The [35/15 schedule](../cm5-schedule/) applies
to every worker. The [worker](../../../../tools/cm5-pool/network.c)
runs its [probe](../../../../tools/cm5-pool/launch.c) locally before
joining the pool. Link readiness does not imply TLS membership.
The coordinator learns that one slot is absent. The operator needs
the worker console to distinguish a missing driver from other causes.

The trusted lab host provisions all guests and captures their consoles.
Software Vulkan uses CPU time. These checks cannot establish VideoCore
support, physical DMA isolation, hardware identity, protection from a
malicious lab host or native CM5 admission.

## Reproduction

Follow the [Arm compiler and SDK setup](../cm5-input/README.md#arm-guest-regression)
and [Vulkan prerequisites](../../../../tools/cm5-pool/README.md#six-guest-workers-behind-six-agentos-vmms).
Use a new private directory and adjust CPU lists to fit the host.

    export CM5_LAB=$(mktemp -d)
    export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
    timeout -k 20 1250 taskset -c 0-15 make -j6 qualification-cm5-six-icd
    make GUEST_OS=none qualification-cm5-six-icd-replay
    make GUEST_OS=none qualification-cm5-six-schedule-replay qualification-cm5-six-deny-replay qualification-cm5-six-replay
    cargo test --locked --offline -p xtask --test cm5_six
    make test-host

## Diagnostic history

The [first run](probe.log.gz) failed its verifier. The compiler
expanded NULL to ((void *)0) in the stringified Vulkan call. The
[unchanged failure capture](initial/) passed the [corrected replay](check.log.gz).
The first [regression run](regression.log.gz) selected the new tests
against the original four-case captures. The Make rule now names
and checks each of the four original tests. The [repeat](compat.log.gz)
passed including the two earlier scheduling pairs and certificate
denial. [Host tests](host.log.gz) used the [pinned SDL executable](../cm5-join/remoteos-sdl.digest).

## Observed results

The [combined live run](live.log.gz) passed with 14 distinct guest
boot IDs. In the [negative worker console](six-no-icd/2.log.gz)
the probe finished the reference calculation and failed at
vkCreateInstance. The [coordinator](six-no-icd/6.log.gz) admitted
slots 0, 1, 3, 4 and 5 and stopped at map zero. Its two explicit
rejections were the separate wrong-program and wrong-slot attempts
from worker 0. Worker 2 never joined. All seven supervisors exited 2.

With the manifest restored, the [control coordinator](six-control/6.log.gz)
credited all six workers with 24 CPU tiles in total and four Vulkan
tiles apiece. Both stages verified 196,608 pixels with zero errors
and zero retries. The longest observed successful probe through reap
was 6,885 ms in the failure run and 6,867 ms in the control. These
are observations from one pair. The [replay](replay.log.gz) checked
all 24 Vulkan dispatches against credits. It also rejected seven
alterations including a fabricated join, premature dispatch, false
shader readiness and a different Vulkan failure stage. Replay checks
recorded behavior. Rebuild to repeat the archive membership and
binary comparisons.

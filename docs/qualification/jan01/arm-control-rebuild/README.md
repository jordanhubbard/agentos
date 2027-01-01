# Rebuild the installed Arm virt control image offline

[Criteria](criteria.txt) · [Base](base) · [Tool versions](versions) · [Source archive pin](kit.sha256) · [Build](../../../../boards/qemu-aarch64/control.mk) · [Hardware scope](https://github.com/jordanhubbard/agentos/issues/468)

The private archive includes the [Pi source kit](../usb-rebuild/),
four sDDF headers, their license information and the control sources
listed in [control.sha256](control.sha256). It supplies no prebuilt
port.raw or port-boot.bin. The SDK still supplies the kernel and
Microkit tools. Use an independently verified archive in trusted private
storage. No third-party payloads or SSH keys are published here.

## Reproduce

Use the [Pi prerequisites](../usb-rebuild/#reproduce), short paths and
GNU sed. Export on a host with the pinned ARM_INPUTS. The build runs
without a checkout or a network fetch. For the separate live test return
to the repository with the [Arm manager setup](../arm-clock/#reproduction),
including MGMT_DEPS, private loopback SSH and pidfd access.

    set -eu
    umask 077
    export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
    work=$(mktemp -d)
    export CONTROL_SOURCE_OUT="$work/kit"
    make GUEST_OS=none export-arm-control-sources
    pins=$PWD/docs/qualification/jan01/arm-control-rebuild/kit.sha256
    (cd "$CONTROL_SOURCE_OUT" && sha256sum --strict -c "$pins")
    mkdir "$work/fresh"
    tar xf "$CONTROL_SOURCE_OUT/control-sources.tar" -C "$work/fresh"
    timeout -k 10 900 make -C "$work/fresh" -f boards/qemu-aarch64/control.mk
    export MGMT_ARM="$work/fresh/admission" MGMT_PROFILE=compact
    MGMT_RESULT="$work/run" taskset -c 8,10,12,14 make GUEST_OS=none test-arm-suspend
    cargo test --locked --offline -p xtask --test management
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

## Results

[Export](export.gz) and [repeat](repeat.gz) matched byte for byte.
[Changed port.c](changed.gz), [existing export](conflict.gz) and
[existing admission output](reuse.gz) stopped before a new build.
Keep failed extractions separate. The first attempts lacked the
[cross compiler and Bison data](build.gz), [M4 path](second.gz) and
[binutils runtime libraries](third.gz). For unpacked tools set PATH,
BISON_PKGDATADIR, M4 and LD_LIBRARY_PATH accordingly. A [pilot](pilot.gz)
reused earlier build intermediates. The [clean fourth run](four.gz)
started from a fresh extraction and reproduced both [admission pins](../../../../boards/qemu-aarch64/admission.sha256).
The Pi image and ordinary virt reader retained their separate hashes.

The [generated system](port.system) maps the second emulated UART
only to serial_pd. It uses two queue pages via serial_virt and a
controller with an admission call endpoint. The generated CNode section
matched [the reviewed inventory](../../../../boards/rpi5/port.caps).
The device address 0x09040000 is specific to QEMU virt. Never use this
disk or mapping on Pi hardware. The Pi image retains its local controller.

[Live SSH test](suspend.gz) used the rebuilt files. The [first boot](node.jsonl)
and [restart](restart/node.jsonl) exercised both worker slots.
During a [4.449132 s coordinated hold](restart/pause.json), all eight
[STATUS 14 bytes](restart/queue-alarm.json) were queued. The [helper timed
out and refused retry](restart/control-loss.json). The [separate observer](restart/late-read.json)
received 39 bytes. The command remained uncertain. This does not resolve
[abrupt suspension](../arm-clock/) or demonstrate physical fencing.
[Management](management.gz) passed 39 with 64 ignored and [host](host.gz)
passed 744 xtask tests with 210 ignored. No kernel or service code changed.

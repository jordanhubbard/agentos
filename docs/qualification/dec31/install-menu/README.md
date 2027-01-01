# Prepare a diagnostic disk pair from a Linux terminal

This operator tool creates regular files. Run it unprivileged in a trusted
checkout with private scratch space. Use the [compact kit inputs](../../dec29/paired-software/)
and [disk dependencies](../../runbook.md).
Keep the generated pair directory, including its diagnostics and arm subdirectories.

    make GUEST_OS=none qualification-compact-kit
    export PAIR_INPUT="$PWD/_build/evidence/boot-kit-BMn92a/pair"
    make GUEST_OS=none install-media

Replace the example directory with your build's path. Choose 1, enter the
two exact decimal byte counts for 512-byte sectors, review and type BUILD.
The example used 8000000000 and 16000000000. A nominal drive size does
not establish its capacity. The PC backup GPT depends on this value.
The Pi image uses an MBR. A fresh PC GPT changes the disk digest.
Do not substitute these new archives for an enrolled kit.

Require a successful result.json in the printed directory. Check both
manifests with sha256sum -c SHA256SUMS and sha256sum -c SHA256SUMS.zst-files
from its boot-disks directory. Preserve the receipt separately for readback.
After failure discard only that run's private files once diagnostics are saved.
There is no disk selector, physical write or installed rollback in this step.
Do not run the automatic lab writer on real devices. A physical trial needs
the specific target, proposed operation, expected data loss, verified backup
and restoration plan approved first.

## Observed on Linux x86-64

[Provision receipt](result.json), [events](events.gz) and [PC serial](pc.serial.gz)
cover a new PC99 Full HD survivor disk and Pi 5B diagnostic disk from the
previous compact build. Separate [PC](pc99.json) and [Pi](pi5b.json) archive readbacks passed. QEMU exercised PC execution. The Arm virt reader
checked the Pi payload without executing it. These disks have no resident
SSH manager or cluster store. No Ryzen or Pi hardware was exercised.

A zero-filled 66 MiB PC replacement in a private diagnostics directory
[failed the digest check](refused.json). The first two scripted attempts
lost stdin in a local timeout wrapper and failed before provisioning.
The first host policy check rejected module order. After formatting,
make GUEST_OS=none test-host passed, including 717 xtask library tests
with 195 ignored. The explicit_review_only test runs in the library.
A previous binary-only filter selected zero tests.

## Daemonarchy SDK portability decision

See also the [FreeBSD Arm kernel and interruption tests](../sdk-freebsd/).

Inspected [davisual 2.1](https://github.com/jordanhubbard/daemonarchy/tree/18113c341a622a1105dcb52f69864b170390fdf1/system/visual)
and its [license](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/LICENSE).
Original SDK files carry BSD-2-Clause. No SDK code is linked or vendored.
The SDK separates scenes and input actions from privileged operations.
Canvas, incremental screen updates, ASCII fallbacks, reduced motion,
plain output, scripted actions and silent audio are reusable for hosted
C++ applications. Plain output alone provides no confirmation workflow.
Disk discovery, policy, verification and write decisions belong to the host.

Built the eleven davisual sources from BUILD.bazel with Ubuntu GCC 15.2,
C++17 and pthreads on Linux, independently of the installer and Bazel.
From a checkout of that revision, set probe to the absolute path of
terminal.c here. Use a clean scratch directory for objects and binaries.

    src=$PWD
    cd "$(mktemp -d)"
    g++ -std=c++17 -pthread -I"$src" -c "$src"/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
    for f in system/visual/davisual_test system/visual/gfx_test sdk/visual/examples/sample_host; do
        g++ -std=c++17 -pthread -I"$src" *.o "$src/$f.cpp" -o "${f##*/}" || exit 1
        /usr/bin/timeout 20 "./${f##*/}" </dev/null || exit 1
    done
    cc -Wall -Werror "$probe" -lutil -o probe
    /usr/bin/timeout 10 ./probe

[Visual](davisual_test.log) and [graphics](gfx_test.log) tests passed.
The sample produced [plain text](sample_host.log). An [80 by 24 PTY](terminal.txt)
received output and sent q. The sample exited zero and restored termios.
Two script pipelines timed out with the same stdin-dropping wrapper.
Repeating with /usr/bin/timeout passed. The FreeBSD framebuffer path in
gfx_fb.cpp is conditional and was not exercised on Linux. No FreeBSD,
Arm, physical console, plugin or Lua results follow.

For portable hosted use, keep terminal detection, termios, poll, timing
and audio behind host adapters. For firmware, a different input and
display backend plus a C++ runtime would be required. Native seL4 PDs
also lack POSIX descriptors and pthreads in this composition. The Linux
Rust frontend uses the existing guardian, relies on line input suitable
for SSH, and introduces no new device owner. The installer-only menu
implements the requested exception to the general UI exclusion.

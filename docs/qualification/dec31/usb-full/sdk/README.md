# Daemonarchy visual SDK on a second CPU architecture

**Reuse on hosted POSIX systems with C++17.** Keep the installer’s disk
authority and confirmation workflow in the host. The independent
[x86-64 assessment](../../install-menu/#daemonarchy-sdk-portability-decision)
used GCC. This second build uses Clang, GNU cross libraries and Linux
AArch64 user-mode emulation. Both use the same unmodified
[upstream revision](https://github.com/jordanhubbard/daemonarchy/tree/18113c341a622a1105dcb52f69864b170390fdf1).
The [file identities](blobs.tsv) match GitHub blob IDs. Plugin source was
inventoried but excluded. No SDK or cross toolchain is shipped here.

The canvas, incremental drawing, text fallback, graphics tests and scene
API can live in a hosted operator process. Keep the caller responsible for
authentication, storage enumeration, explicit review, cancellation and
disk operations. A renderer should receive display data and return input
actions. It needs no device descriptor, root shell, DMA access or seL4
capability to write media. Escape or reject control characters in external
labels. Revalidate target identity outside the renderer before any action.

The [terminal backend](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/system/visual/io.cpp)
uses POSIX terminal settings, polling and file descriptors. Motion uses
C++ clocks and threads. The framebuffer backend is conditional on FreeBSD.
A native PD would need input events from an authorized service, an output
transport, timer support and a C++ runtime. Firmware needs its own console
bindings. Neither is a drop-in port. The current Rust installer keeps
line input over SSH and has no C++ dependency. Any future integration
has to account for the repository language and interface rules.

Both AArch64 test binaries passed. The sample matched the GCC host's
plain text byte for byte. The host PTY probe executed the Arm sample
through qemu-aarch64, observed 2491 bytes, sent q, got exit 0 and verified
termios restoration. This tests a Linux ABI on a second ISA, with the
same host kernel. It does not exercise a second OS kernel, a Pi, a GPU,
a FreeBSD framebuffer, a native seL4 console, Lua, or installation.

## Repeat

Use an empty private scratch directory on Ubuntu resolute with Clang and
LLD. Set src to the absolute upstream root and probe to the absolute
path of [terminal.c](../../install-menu/terminal.c). Use Bash with
`set -e`. Check [tools and package hashes](tools.txt). The first link
used a sysroot too deep for libm's absolute paths. The next include path
preceded the C++ headers and broke include_next. See [link](first-link.gz)
and [headers](second-headers.gz). The working order follows.

    apt-get download qemu-user libc6-dev-arm64-cross libc6-arm64-cross libstdc++-15-dev-arm64-cross libgcc-15-dev-arm64-cross linux-libc-dev-arm64-cross
    for p in *.deb; do dpkg-deb -x "$p" .; done
    CXX=(clang++ --target=aarch64-linux-gnu --sysroot="$PWD" -idirafter "$PWD/usr/aarch64-linux-gnu/include" --gcc-install-dir="$PWD/usr/lib/gcc-cross/aarch64-linux-gnu/15" -std=c++17 -pthread -I"$src")
    "${CXX[@]}" -c "$src"/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
    for f in system/visual/davisual_test system/visual/gfx_test sdk/visual/examples/sample_host;do
     name=${f##*/}
     "${CXX[@]}" -fuse-ld=lld -static *.o "$src/$f.cpp" -o "$name"
     file "$name"
     /usr/bin/timeout 30 usr/bin/qemu-aarch64 "./$name" </dev/null >"$name.log" 2>&1
     tail -1 "$name.log"
    done
    sed 's@execl("./sample_host", "sample_host", NULL);@execl("usr/bin/qemu-aarch64", "qemu-aarch64", "./sample_host", NULL);@' "$probe" >probe.c
    cc -Wall -Werror probe.c -lutil -o probe
    /usr/bin/timeout 10 ./probe

## Abrupt exit needs a supervisor

With an isolated PTY, send SIGTERM to the sample process after the first
100 bytes, wait for its signal exit, inspect the slave settings and restore
them from the parent. The [x86 process](x86.interrupt) and [Arm emulator
process](arm.interrupt) both left canonical input and echo off. Both parent
restorations succeeded. The Arm signal targeted the emulator process.
These results concern the sample and its process lifetime. A hosted
installer should supervise terminal settings and provide a recovery
path if its renderer exits unexpectedly. Avoid inheriting authorization
from a partially typed response.

    cc -Wall -Werror /absolute/path/to/interrupted.c -lutil -o interrupted
    /usr/bin/timeout 10 ./interrupted /absolute/path/to/x86/sample_host
    /usr/bin/timeout 10 ./interrupted usr/bin/qemu-aarch64 ./sample_host

The [FreeBSD system test](../../../jan01/sdk-bsd/) extends this assessment to a second kernel.

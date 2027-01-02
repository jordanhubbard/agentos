# Daemonarchy visual SDK on a second OS kernel

**Use davisual 2.1 for hosted C++17 frontends on Linux and FreeBSD.**
Keep the current Rust installer and its line input for now. Native agentOS
has no general POSIX terminal service or C++ runtime, and first-party
code here is C, Rust or assembly. An external frontend could use the
same review contract over a dedicated management session.

[Criteria](criteria.txt) · [Source pins](../../dec31/usb-full/sdk/blobs.tsv) ·
[Serial transcript](serial.gz) · [Result](result.json) · [Program hashes](programs.sha256)

## What transferred

The [pinned revision](https://github.com/jordanhubbard/daemonarchy/tree/18113c341a622a1105dcb52f69864b170390fdf1)
is C++17. Its [public API](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/system/visual/davisual.hpp)
includes scenes, canvas changes, input actions, terminal capability
detection, motion and plain text. Original files carry BSD-2-Clause.
Review [upstream notices](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/LICENSE)
before distribution. No upstream code or binaries are included here.
The older Python 1.0 package is a different API.

| Environment | Compiler and execution | Results |
|---|---|---|
| [Linux x86-64](../../dec31/install-menu/#daemonarchy-sdk-portability-decision) | GCC, native | Visual and graphics tests, plain output and PTY pass |
| [Linux arm64](../../dec31/usb-full/sdk/) | Clang, QEMU user mode | Same tests, same plain output, PTY restored |
| [FreeBSD 15.0 arm64](fresh.gz) | Clang, QEMU system mode | Both suites passed, identical 74 bytes, PTY received 2,552 bytes, sent q, exit zero and restored settings |

The FreeBSD test uses the DVD's GENERIC kernel, headers and libraries,
11 unchanged SDK translation units and unchanged upstream tests and
sample. Only the Linux PTY harness needed different include files.
A [minimal PID 1](init.c) mounts tmpfs, drops supplementary groups and
runs each test as UID and GID 65534. The harness has console output.
The ISO is read-only, firmware variables and boot drive use snapshots,
and there is no NIC. The program tests exercise the actual FreeBSD
kernel directly under QEMU. They do not run under an agentOS VMM.

The FreeBSD-specific framebuffer code compiled. The upstream
[framebuffer test](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/system/visual/gfx_test.cpp#L265-L270)
requires open to fail on a non-console descriptor. Positive framebuffer
mapping, GPU acceleration, sound hardware, Lua, plugins, firmware,
physical consoles and native seL4 execution remain untested.

## Integration boundary

Pass sanitized display fields and bounded input actions through the
host. Keep device discovery, identity rechecks, confirmation, write
access and verification in the installer. Never hand the renderer a
writable disk, a shell credential or a management capability. A PTY
supervisor must restore settings on abnormal exit and discard pending
confirmation. The Linux [signal tests](../../dec31/usb-full/sdk/#abrupt-exit-needs-a-supervisor)
explain why. A native port needs replacements for termios, poll, file
descriptors, timing and threads plus a runtime and explicit service
authority. No such port is required to reuse the library in a hosted
management process.

## Repeat

Use [these tools and media](versions) in trusted private local directories.
Set DAVISUAL to the exact upstream source directory, DVD to the arm64
15.0 release DVD ISO and AAVMF to the directory containing both pinned
firmware files. Use absolute paths. The [Makefile](Makefile) stages
only the listed source files. It omits the plugin from compilation.

    export DAVISUAL DVD AAVMF
    export LAB="$(mktemp -d)/run"
    timeout -k 10 360 make -C docs/qualification/jan01/sdk-bsd check
    cat "$LAB/result.json"
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The [initial ISO](first.gz) timed out at the EFI loader, status 124.
With a separate FAT boot volume, [attempt two](second.gz) and
[attempt three](third.gz) powered off with QEMU status zero but failed
to mount tmpfs even after supplying a mount source. Both loaded tmpfs
twice. Using just the built-in implementation passed the [pilot](fourth.gz).
The clean [repeat](fresh.gz) additionally redirected stdin to /dev/null
before exec. The Make check requires guest receipts and clean exit.
Appending x to a scratch copy of system/visual/io.cpp [failed](refused.gz)
before compilation with status 2. [Host tests](host.gz) passed with
718 library tests and 195 ignored. No agentOS runtime changes.

# Daemonarchy display boundary for the installer

**Use davisual 2.1 as an optional external renderer on a hosted OS.**
Keep the current Rust installer usable over SSH and keyboard without
a C++ runtime. The [cross-platform assessment](../sdk-bsd/) covers
Linux x86-64, Linux Arm64 and FreeBSD 15 Arm64. No native seL4,
firmware, GPU or physical console result follows.

All 19 [pinned files](../../dec31/usb-full/sdk/blobs.tsv) matched the
Git blobs at [upstream 7c713b54](https://github.com/jordanhubbard/daemonarchy/tree/7c713b5473e470ef45a2d7cb49f259c7f3b84a10/system/visual).
The local checkout lacked a test blob, so missing blobs were fetched
by ID and checked before building. No upstream code is vendored.
The Linux x86-64 [visual](davisual_test.txt) and [graphics](gfx_test.txt)
suites passed independently of the installer. The sample emitted
[plain output](sample_host.txt) without a terminal and restored the
[PTY](pty.txt) after q. After [SIGTERM](interruption.txt), the
supervisor had to restore echo and canonical mode.

## Two additional checks

Use the [standalone GCC build](../../dec31/install-menu/#daemonarchy-sdk-portability-decision)
with eleven unmodified objects and an external C++17 test process.
The [observations](fields.txt) cover in-memory streams only.

1. Create an 80 by 24 Canvas. At 0,0 put the bytes of
   `vol\x1b[31mTEST\x1b[0m`. Look for the entire sequence in the
   first plain row and in an ostringstream after presenting the
   canvas to a default Screen with Colors("none"). Both preserved it.
   Keep untrusted labels out of control sequences. Encode arbitrary
   bytes visibly, bound their display width and show an independent
   stable target identifier. Plain output alone offers no sanitization.
2. Set badbit on a fresh empty ostringstream, create another Screen
   and present the same canvas. The stream then reported good with
   zero bytes delivered. [Screen::write](https://github.com/jordanhubbard/daemonarchy/blob/7c713b5473e470ef45a2d7cb49f259c7f3b84a10/system/visual/canvas.cpp#L142-L146)
   clears stream errors. Keep an independent transport failure flag
   and invalidate pending confirmation on disconnect or renderer exit.
   Even successful output cannot establish that a person saw it.

These are properties of the tested rendering APIs. Whether an application
exposes either behavior depends on its input validation and transport.
The installer should own privileged operations and verify the selected
device again immediately before writing. Never pass writable device
handles, SSH credentials or launch authority to a renderer.

## Can a separate application consume the SDK?

Yes, for a compatible hosted C++17 toolchain. On Linux x86-64 the
[standalone check](Makefile) builds the eleven core translation units
with GCC, archives them, and gives a separate Clang build only
`libdavisual.a`, `system/visual/{davisual,gfx}.hpp` and its own application
sources. The client uses the unchanged upstream sample and test sources.
The sample header belongs to the client. The build requires neither the
Daemonarchy installer nor Bazel, plugins or Lua. This stages an experimental
prefix locally. It does not test an upstream installation package.

The [run](link.log) passed both suites, matched plain output byte for
byte and restored the terminal after q. With the same compiler and
archive, compiling the sample with the old libstdc++ string ABI succeeded
but linking failed at Audio::cue. The public interface passes C++ library
types across the boundary. Pin the source and rebuild with each host's
runtime, or isolate the renderer in a process with a versioned data
protocol. API version 2.1 alone cannot guarantee binary compatibility.
Even the base translation unit includes Unix headers and reads terminal
size and environment. A freestanding port would need to separate those
operations before reusing the drawing code.

To repeat with trusted local files, set DAVISUAL to the absolute upstream
checkout at the revision above. Run from the agentOS root on Linux with
GCC, GNU ar, Clang using libstdc++, Git and libutil available.

    export DAVISUAL
    export LAB="$(mktemp -d)/check"
    timeout 120 make -C docs/qualification/jan01/sdk-display check
    cat "$LAB/result.json"
    make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"

The check expects the legacy ABI link failure as a negative control.
Appending x and a newline to a disposable copy of system/visual/io.cpp
and repeating with a fresh LAB [failed before compilation](negative.log)
with Make status 2 and passed=false. The [host regression](link-host.gz)
passed with 744 focused tests and 211 ignored. No runtime or media
change is made by this check.

## Static Linux client for a management environment

The [static run](static.txt) repeated the independent library and ABI
checks. It then built the unmodified sample using GNU C++17, static
glibc and libstdc++ with -Os -s. The library objects use the original
check flags. The Linux x86-64 ELF had no interpreter or dynamic library
dependencies. With an empty environment and TERM=dumb it matched the
plain reference. On an 80 by 24 PTY it responded to q and restored
terminal attributes. The [2,350,760 bytes](static.json) measure this
sample file only. They exclude any installer workflow or disk backend.
There is no initrd, firmware or freestanding execution claim.

    export DAVISUAL
    export LAB="$(mktemp -d)/check"
    timeout 120 make -C docs/qualification/jan01/sdk-display static-client
    cat "$LAB/client/standalone/result.json"

The complete 19-entry manifest matched the LICENSE and both relevant
GitHub directory listings at 7c713b5473e470ef45a2d7cb49f259c7f3b84a10.
Use those listings directly since the recursive tree response was
truncated. The old Python package in an earlier checkout is a different
implementation. This test requires no Python, Lua, plugin or installer.
A static binary still uses Linux system calls. The library archive
references poll, ioctl, isatty, tcgetattr, tcsetattr and C++ threads.
For agentOS, run a frontend on an external management machine with a
narrow protocol. Preserve the existing line mode for recovery.

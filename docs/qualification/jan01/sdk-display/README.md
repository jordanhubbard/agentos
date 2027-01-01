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

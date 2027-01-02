# Can the Daemonarchy visual SDK travel across OS boundaries?

**Yes for hosted terminal applications.** The same unmodified davisual
2.1 core, tests and sample ran on Linux and FreeBSD. A good fit for
[agentOS installation](https://github.com/jordanhubbard/agentos/issues/468)
is an optional, separately deployed operator client. Keep the existing
line-oriented workflow available for serial and SSH recovery.

[Upstream revision](https://github.com/jordanhubbard/daemonarchy/tree/18113c341a622a1105dcb52f69864b170390fdf1)
matched HEAD at review. Its [API](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/docs/visual-sdk.md)
separates scenes, drawing and actions from host decisions. The original
sources carry [BSD-2-Clause](https://github.com/jordanhubbard/daemonarchy/blob/18113c341a622a1105dcb52f69864b170390fdf1/LICENSE).
Keep the notice, conditions and disclaimer with any redistribution.
This assessment ships no SDK code, guest media or executable.

| Environment | Evidence and result |
|---|---|
| Linux x86-64, GCC | [Independent native build](../install-menu/#daemonarchy-sdk-portability-decision), both suites, plain output and interactive PTY passed |
| Linux Arm64 ABI, Clang | [QEMU user mode](https://github.com/jordanhubbard/agentos/tree/9b1f5308730ebb471192b08aae6832212eb72870/docs/qualification/dec31/usb-full/sdk), both suites and sample passed on a Linux host |
| FreeBSD 15.0 GENERIC arm64, Clang | [Full QEMU boot and serial capture](console4.gz), both suites, VT100 fallback, color output, q and normal terminal restoration passed |
| Native seL4 PD or UEFI application | No run. Needs a platform port for input, rendering, time and C++ runtime dependencies |

## What to reuse

Use the canvas, damage updates, scenes, action mapping, reduced motion,
ASCII rendering and software graphics where a C++17 runtime is available.
A terminal host needs file descriptors, tty mode control and polling.
The pixel backend has a FreeBSD vt-specific ioctl and mmap path. The
graphics suite checks refusal on a non-console descriptor. A successful
framebuffer mapping, physical display, accelerated GPU path, Lua extensions
and physical keyboard remain untested. No seL4 isolation inference follows.

The plain sample prints two lines and exits. A serial operator still
needs target selection and explicit confirmation. Keep discovery, image
verification, authorization, stable target identity checks and the write
descriptor in a trusted service. Give the renderer sanitized labels and
opaque choices. Treat every returned action as untrusted. Recheck the
device identity and request a fresh confirmation through a trusted path
before writing. Discard pending input on cancellation or client death.
This arrangement keeps C++ and interactive UI code outside the agentOS
tree. It introduces a separate binary and an API version to maintain.

## Failure and recovery

With the FreeBSD console set to 80×24, both normal exits preserved
stty -g. A one-second TERM timeout returned 124. The comparison then
returned 1 and restoring the saved settings brought it back to 0. The
Linux interruption tests also needed external recovery. A supervisor
should own terminal recovery, including cursor visibility, and check
geometry before starting a full-screen UI. The DVD's own installer
reported a tiny terminal before the SDK ran. This is a separate failure.

[Reproduction](reproduce.md) includes the exact two read-only disks,
no NIC, disposable firmware variables and guest assertions. All three
guest SHA-256 values matched the host builds. The final guest synced
and powered off. Inspect raw captures as data since they contain terminal
control sequences.

Earlier attempts are preserved. The [first](console.gz) was stopped at
the firmware banner with CPU max and QEMU_EFI.fd. The [second](console2.gz)
reached the terminal prompt with cortex-a72 and AAVMF but the local timeout
wrapper gave QEMU a pipe without working interactive input. GNU timeout
in a separate process group stopped before serial output. Running it
in the foreground allowed interactive testing. No single firmware or CPU
cause was isolated.

## Linux x86-64 sanitizer cross-check, January 1

The upstream HEAD still matched 18113c341a622a1105dcb52f69864b170390fdf1.
Fetched individual files by revision and checked every [blob](blobs.tsv)
before compilation. Both suites and the sample returned zero under
AddressSanitizer and UndefinedBehaviorSanitizer. The interactive sample
received q and restored terminal settings. [Results and versions](sanitized.txt)
cover these executions only. The previously observed forced-exit failure
still needs an external supervisor.

To repeat in a fresh directory, set src to that source root and probe
to the absolute [PTY probe](../install-menu/terminal.c) path. Use Bash.

    set -e
    flags=(-O1 -g -std=c++17 -pthread -I"$src" -fsanitize=address,undefined -fno-sanitize-recover=all)
    timeout 120 clang++ "${flags[@]}" -c "$src"/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
    for f in system/visual/davisual_test system/visual/gfx_test sdk/visual/examples/sample_host; do
        clang++ "${flags[@]}" *.o "$src/$f.cpp" -o "${f##*/}"
        /usr/bin/timeout 20 "./${f##*/}" </dev/null
    done
    cc -Wall -Werror "$probe" -lutil -o probe
    /usr/bin/timeout 10 ./probe

## Terminal resize needs a host callback

A Linux PTY [probe](resize.c) started the sample at 32×12 and observed
the small-screen warning. It then enlarged the PTY to 80×24 using
TIOCSWINSZ. The [unmodified sample](resize-stock.log) produced zero
additional bytes before the probe stopped it after 400 polling cycles.
The default RunOptions has no size callback. The scene loop checks this
callback each frame when provided.

With just that callback supplied by the sample host, the [same probe](resize-adapted.log)
observed the full-screen controls, shrank the PTY to 32×12 and observed the
warning again. It sent q, reaped a zero exit and verified restored termios.
The SDK objects were identical in both runs. This exercises a real PTY on
Linux x86-64, without a controlling terminal, explicit SIGWINCH injection
or a physical display. It checks output markers, not pixel accuracy.
A hosted installer should poll its own output descriptor for geometry
and preserve a separate trusted confirmation path.

Use the sanitized object build above with the same src and flags.
Set probe_src to the absolute path to resize.c. Use a fresh scratch directory.

    mkdir stock adapted
    cc -Wall -Werror "$probe_src" -lutil -o probe
    sed '/davisual::RunOptions options;/a\  options.size = [] { return davisual::terminal_size(1); };' \
        "$src/sdk/visual/examples/sample_host.cpp" >host.cpp
    clang++ "${flags[@]}" *.o "$src/sdk/visual/examples/sample_host.cpp" -o stock/sample_host
    clang++ "${flags[@]}" *.o host.cpp -o adapted/sample_host
    (cd stock && /usr/bin/timeout 12 ../probe)   # expected exit 1
    (cd adapted && /usr/bin/timeout 12 ../probe) # expected exit 0

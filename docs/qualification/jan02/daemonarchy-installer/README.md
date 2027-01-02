# Which Daemonarchy installer components transfer?

Use the visual library for an optional external management client. Keep
the agentOS installer responsible for device selection, approval and the
result. **The complete upstream dashboard reports a false installation
when handed a successful agentOS media build.** See the [observed output](menu.txt)
from the [actual keyboard build](../menu-inventory/menu.gz). This is a
contract mismatch in our experiment. The upstream program expects an
installer result, and the input was a build result.

## What ran

Pinned [Daemonarchy 23e19839](https://github.com/jordanhubbard/daemonarchy/tree/23e198394b2bac8746f4f0f91aa96b8377dcb427/system/installer-ui)
on x86-64 Linux. The [offline build](Makefile) verified [40 Git blobs](blobs.tsv)
before compiling unmodified upstream sources in private scratch.
[Five upstream suites](check.log) passed with GCC 15.2, C++20, pthreads
and Lua 5.4.8. This includes the dashboard executable tests, the recorded
MSI installation replay and interactive PTY success, failure, interruption
and plain fallback. The activity test includes synthetic counters.
There was no live installation. The initial [missing fixtures](missing-fixtures.txt)
and [incomplete include tree](missing-header.txt) were resolved using
upstream files. A deliberately altered first blob [failed](reject.log)
before compilation with Make exit 2.

The [probe result](result.json) records reproduction of the mismatch.
The dashboard read the previous menu log and its exit code from separate
files with host activity disabled. A zero result displayed stage 10 of 10,
100% and “Daemonarchy is installed.” The [failed launch](first.txt)
returned 2 and displayed a stopped installer. Neither run started an
installation. Changing the branding would still conflate building,
writing, readback, booting and joining a cluster.

## Reuse boundary

* [davisual.hpp](https://github.com/jordanhubbard/daemonarchy/blob/23e198394b2bac8746f4f0f91aa96b8377dcb427/system/visual/davisual.hpp)
  offers terminal capabilities, layout, canvas, screen changes and input.
  The eleven visual implementation files in [units](units) match the
  [earlier manifest](../../dec31/usb-full/sdk/blobs.tsv). Of its 19 pins,
  only plugin.cpp changed. This experiment omits plugins. Prior Linux and
  [FreeBSD Arm](../../jan01/sdk-bsd/) evidence concerns the visual subset.
* [The progress model](https://github.com/jordanhubbard/daemonarchy/blob/23e198394b2bac8746f4f0f91aa96b8377dcb427/system/installer-ui/progress_model.cc#L135-L140)
  embeds ZFS, base sets, packages and CUDA. Its [result mapping](https://github.com/jordanhubbard/daemonarchy/blob/23e198394b2bac8746f4f0f91aa96b8377dcb427/system/installer-ui/progress_model.cc#L628-L634)
  is specific to that workflow. Reuse the idea of measured counters and
  separate final status. Avoid feeding raw build logs or inventing phases.
* The [full-screen dashboard](https://github.com/jordanhubbard/daemonarchy/blob/23e198394b2bac8746f4f0f91aa96b8377dcb427/system/installer-ui/BUILD.bazel)
  also pulls in the POSIX helpers, sound, Lua and activity collection.
  A standalone renderer using the smaller library can omit those dependencies.
  Keep terminal restoration, escaped labels and transport failure handling
  outside the renderer as established by the [display tests](../../jan01/sdk-display/).
* For a first consumer, show the three roles and capacities from the
  [inventory](../menu-inventory/inventory.json) and display verified
  results from [the menu](../menu-inventory/menu.json) as **media prepared**.
  Never derive write permission or physical installation from either.
  The [writer](../../../../tools/media-writer/writer.c#L313-L349) retains
  terminal confirmation, identity rechecks, blankness checks and readback.
  Keep the recovery console accessible without a graphical client.

No Daemonarchy source or binary is shipped. No native seL4, boot firmware,
Arm dashboard, audio device, privileged integration or redistribution
claim follows. The dashboard is an external candidate only.

## Reproduce

Use a trusted local checkout at [revision](revision), Linux x86-64,
GNU Make, Bash, Git, GCC, Lua 5.4 development headers and runtime, gzip
and xz. The recorded run unpacked the Ubuntu liblua5.4-dev package in
private scratch and set LUA_INCLUDE to its usr/include directory.
With headers installed in /usr/include leave LUA_INCLUDE unset.

```sh
export DA_SOURCE=/absolute/path/to/daemonarchy
export LAB="$(mktemp -d)/run"
/usr/bin/timeout 420 make -C docs/qualification/jan02/daemonarchy-installer check
cat "$LAB/result.json"
```

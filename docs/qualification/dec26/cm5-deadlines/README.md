# Tile deadlines across policy and application work

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Preflight criteria](criteria.txt) · [Environment](environment.txt) ·
[TLS runtime](../../../../tools/cm5-pool/network.c)

## Failure mechanism

The previous coordinator checked time at entry to the transmit and
receive loops. A pause during a synchronous credential check or verification
could consume the remaining budget. A full reply in private memory could
then reach application output and storage. A worker could also start
a child too late to transmit its reply.

The runtime now compares the monotonic clock to the original absolute
cutoff after policy checks and before accepting verified output. It
also checks send completion and worker launch. It drops a late connection
and uses the existing one-retry policy for pure tasks. This leaves
the [15-second child limit](../cm5-late/) unchanged. The checks bound
admission of work observed to be late. They cannot preempt an arbitrary
callback, guarantee completion by a wall-clock time, retract bytes
already sent or ensure a computation runs only once. The worker starts
its own timer after receiving the header. There is no clock synchronization
or distributed cancellation implied.

## Reproduce the failures

In three separate disposable copies of ae004228 apply one of the test
patches below with gzip -dc and git apply. Run the deadlines target in
each. The first patch stops on the first failed assertion. The other
two isolate the remaining scenarios. The harness sends SIGCONT only
after observing a real SIGSTOP. No clock or deadline is substituted.

| Fixture | Earlier behavior |
|---|---|
| [Acceptance patch](tests.patch.gz) · [failure](before.log.gz) | After five completed tiles and verification of the last tile, the coordinator stopped for 31 seconds. On resume it [credited the late tile](before/deadline-accept-root.log.gz) with zero retries. |
| [Send patch](send.patch.gz) · [failure](old-send.log.gz) | After a four-second stop inside the three-second send window, the coordinator [credited slot five](old-send/deadline-send-root.log.gz) on map three. That generated-input operation needs only a header. |
| [Execution patch](execute.patch.gz) · [failure](old-execute.log.gz) | The [worker](old-execute/deadline-execute-1.log.gz) reached launch after 31 seconds and failed when returning the status. The [coordinator](old-execute/deadline-execute-root.log.gz) had retried the tile. |

The [first corrected run](live.log.gz) stopped the sender on map one.
That request needs both header and payload. The final sender test uses
map three so a second write cannot hide a late first write. All tests
use six Linux supervisors, loopback mutual TLS, software Vulkan, CPU
transforms, real checkpoint storage and fresh keys.

## Commands

Use the [host dependencies](../cm5-members/) and O_TMPFILE-capable
local storage. The deadline tests spend at least 66 seconds stopped.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for target in test-cm5-deadlines test-cm5-timeouts test-cm5-revoke test-cm5-members qualification-cm5-network; do
        make "$target" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    make test-cm5-deadlines GUEST_OS=none CM5_LAB="$(mktemp -d)" \
      CM5_NET_CC="gcc -std=c11 -O1 -g -Wall -Wextra -Werror -fopenmp -fno-omit-frame-pointer -fsanitize=address,undefined" \
      ASAN_OPTIONS=detect_leaks=1:halt_on_error=1 UBSAN_OPTIONS=halt_on_error=1
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"
    make -j6 qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"

The [host suite](host.log.gz) passed with 547 main xtask tests and
21 ignored. All [17 revocation](revoke.log.gz) and [nine membership](members.log.gz)
scenarios passed. These are Linux tool changes. The full OS gate was
not repeated.

## Final results

All [three scenarios](final.log.gz) passed and repeated under
[ASan and UBSan](san.log.gz). The harness measured 31,000, 4,000
and 31,000 ms stopped in both runs. In each case the affected map
completed with one retry, the other eight with none, and all nine
verified. The harness checked all six affected checkpoint files.
The slot completing last can vary between runs.

* [Acceptance](final/deadline-accept-root.log.gz) discarded slot five's
  complete result at offset 20 before publication. In the
  [instrumented run](san/deadline-accept-root.log.gz) slot four was last.
* [Send](final/deadline-send-root.log.gz) lost slot five on map three
  before the header write.
* [Execution](final/deadline-execute-1.log.gz) refused slot one's stale
  input before launch. The [coordinator](final/deadline-execute-root.log.gz)
  recovered offset four on a survivor.

The [32 network scenarios](network.log.gz) and [two existing child timeout
cases](timeouts.log.gz) passed. The network suite and [six-board Arm
QEMU run](native.log.gz) started before moving the test-only pause to
map three. The non-injected pool and signed gateway binaries matched
the final builds [byte for byte](binaries.txt). All four QEMU cases
completed 144 tiles. Gateway loss after a signed response required
145 executions. [Build hashes](native.sha256) matched and all
[archived captures](native.tar.gz) passed [replay](replay.txt) using
the [previous procedure](../cm5-members/#six-emulated-arm-boards)
with cm5-deadlines as the archive directory. Pauses were injected in
the Linux suite. No physical board participated.

# Clean exit at the hosted compute deadline

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance](criteria.txt) · [Earlier loaded failure](../cm5-sel4-vulkan/suite/arm/sel4-vulkan-loss/) ·
[Supervisor](../../../../tools/cm5-pool/launch.c)

## Failure and decision

A child can exit successfully before the supervisor sends SIGKILL but
too late for the supervisor to observe success within 15 seconds. Linux
retains the original wait status. The previous supervisor required a kill
status even when it had reaped a clean exit. Applying the [injection
patch](injection.patch.gz) to f866106c and running test-cm5-timeouts
reproduced the [failed assertion](before/late-probe.log.gz) and
[failed test](before.log.gz). The injection delays observation of a
real Vulkan child, without modifying its clock, deadline or wait status.
The earlier loaded failure showed the same assertion without recording
the raw status, so its exact exit cause remains unknown.

The supervisor still requires pidfd completion and a matching waitpid
before retry. Late clean exit returns 256, sends no payload and cannot
admit a worker. The scheduler reissues a pure tile at most once.
A stopped child still requires a confirmed SIGKILL. A late error cannot
masquerade as successful computation. See the [completion contract and
upgrade order](../../../../tools/cm5-pool/README.md#scheduling-and-failures).
The elapsed times below include supervisor scheduling delay and reaping.
They are observations from these runs, without any hard real-time bound.

## Observations

* [TLS](test-cm5-timeouts/) rejected a late probe and discarded worker
  1's first map 5 tile at 15,000 ms. Credits were 6, 0, 4, 5, 4, 5
  with one retry. On map 6 all six workers earned four credits each.
* [MPICH](qualification-cm5-pool/) rank zero continued polling peers
  while deferring local collection. The late child was reaped after
  15,000 ms. One retry at offset zero gave credits 0, 6, 4, 5, 5, 4.
  All nine maps verified on each transport. The TLS coordinator rejected
  [257](network/bad-status-root.log.gz). MPI rejected
  [UINT32_MAX](qualification-cm5-pool/bad-status.log.gz) before signed
  conversion. Neither malformed run published map 5.
* [Mixed QEMU](board/arm/sel4-vulkan-late/) used the [same seven
  machines](../cm5-sel4-vulkan/) as the board-loss run. Slot 2 reported
  a shader probe and dispatch at offset 16,384, reaped after 15,045 ms,
  discarded the result and exited normally. Slot 0 retried that offset.
  The coordinator credited 6, 5, 0, 4, 5, 4 and checked all 196,608
  pixels on each path. This is guest software Vulkan. There was no
  physical GPU or board failure. The final [console replay](replay.log.gz)
  additionally checks expiry and discard order. It rejected an early
  timestamp and an omitted discard plus the original four mutations.

## Reproduction

Follow the [host setup](../cm5-shader-admission/README.md) for GCC,
lavapipe, SPIRV-Tools, MPICH and the private MPI flags if needed.
Use the [mixed guest arguments](../cm5-mixed/README.md#reproduction)
and [agentOS image setup](../cm5-sel4-vulkan/#reproduction) for QEMU.
Use a fresh private directory per test. This run used CPU sets 0–15
for the guest, 16–23 for MPICH and the targeted Linux suites, 24–31
for the full TLS regression on one shared x86-64 Linux host.

    export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
    for suite in qualification-cm5-network qualification-cm5-pool \
        test-cm5-timeouts test-cm5-requests test-cm5-affinity \
        qualification-cm5-dispatch-replay; do
        timeout -k 10 230 make "$suite" GUEST_OS=none CM5_LAB="$(mktemp -d)" || exit 1
    done
    make -j5 test-cm5-arm CM5_ARM_CASE=sel4-vulkan-late "${args[@]}"
    make test-host REMOTEOS_SDL_BIN="$REMOTEOS_SDL_BIN"

The [TLS regression](network.log.gz) passed 32 scenarios before the
additional guest-only injection selector. The [targeted TLS](test-cm5-timeouts.log.gz)
and [MPI](qualification-cm5-pool.log.gz) suites exercised the updated
selector. Both preserved stopped-child handling, with tile reaping
after 15,023 ms and 15,004 ms respectively. [Requests](test-cm5-requests.log.gz)
and [affinity](test-cm5-affinity.log.gz) also passed. A private build
copy [lacked the replay fixtures](qualification-cm5-dispatch-replay.log.gz).
After copying the captures it [passed replay](replay2.log.gz).
The final checker ran against the captured live guest consoles. The
guest boot preceded its stricter elapsed-time and ordering checks.
Only hosted tools, guest test programs and qualification recipes changed.
Both [initial](host.log.gz) and [final host regressions](host2.log.gz)
passed. The final main xtask suite reported 546 passed and 19 ignored.
The full OS gate was not repeated for this hosted runtime change.

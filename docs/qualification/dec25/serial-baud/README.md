# PL011 line configuration across clients

[Issue 515](https://github.com/jordanhubbard/agentos/issues/515) ·
[Acceptance before implementation](criteria.txt)

On 6724905e with the new assertions, the [host test](old-host.log.gz)
failed on the second owner and the [target](old.log.gz) failed assertion
14. The existing TAP writer configured 38400 but another slot opened at
the previous default. Both controls returned Make status 2.

STATUS now reads one value maintained by the single-threaded driver after
successful register programming. OPEN cannot reset it. A client authorized
to configure a virtual port may set its flags at the current line rate.
It now gets SERIAL_ERR_BAD_BAUD for a different rate because it cannot
program the line. Frame sizes and grants are unchanged. A rate change is
visible across open clients and could convey information between them.

The [host test](host.log.gz) uses register memory and two badges for
denial, BUSY rollback, unsupported rates, virtual flags, counters and
slot reuse. On [boot one](tap-1.log.gz), [two](tap-2.log.gz) and
[three](tap-3.log.gz) a single real seL4 client using two slots checked
38400 and restoration to 115200. All 18 assertions passed each time.
The TAP image logs a command-console startup record failure in both the
control and fixed runs. It exercises serial IPC and log drain without
qualifying that console. These tests do not measure physical bit timing.

## Reproduction

Linux x86-64, QEMU 10.2.1 TCG Arm virt, SDK 2.3.1-agentos-e60776ac-cr2.
Use the normal development build environment. Each log has a matching
.rc with the process status. Use fresh output directories for concurrent
builds. The two local trees matched tracked non-document inputs by checksum.

    ulimit -c 0
    timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-log-ring-host QEMU_TEST_TIMEOUT=300
    for i in 1 2 3; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 run-tests BOARD=qemu_virt_aarch64 QEMU_TEST_TIMEOUT=300
    done
    for target in test-serial-rx-pressure test-serial-isolation; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 "$target" QEMU_TEST_TIMEOUT=300
    done
    timeout 600 taskset -c 20-23 cargo test --offline --locked -p xtask
    timeout 600 taskset -c 20-23 make test-host QEMU_TEST_TIMEOUT=300
    for i in 1 2 3; do
        timeout -k 15 600 taskset -c 8,10,12,14 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300
    done
    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make gate QEMU_TEST_TIMEOUT=300

## Results and limits

[Host](final-host.log.gz) and [xtask](final-xtask.log.gz) passed. The
latter reports 574 passes and 15 ignored across test runs including a
filtered subprocess. [Pressure](pressure.log.gz) passed and all eight
[isolation probes](isolation.log.gz) produced the expected VMM data fault.

Three ordinary paired boots reported identical image hashes. All passed
the protocol test with 100 generations each. Only one passed the cost
limits in every mode. Entries show median rate loss % / p99 increase %
relative to each boot's baseline. Negative values indicate lower measured
cost with tracing in that comparison. Other tests ran concurrently on
separate CPU masks. These data do not establish a speedup.

|Boot|Direct|64 calls|Combined|All under 5% loss and 10% p99 increase|
|---|---:|---:|---:|---|
|[1](paired-1.log.gz)|3.49 / −57.37|−266.34 / −29.85|−254.12 / −29.82|Yes|
|[2](paired-2.log.gz)|7.31 / 966.88|6.68 / −3.22|−11.41 / 27.48|No|
|[3](paired-3.log.gz)|5.10 / −94.48|1.95 / −35.80|1.31 / −35.81|No|

In boot 2 direct p99 rose from 201313 to 2147767 ticks at 62.5 MHz
(3.22 to 34.36 ms). The IPC portion alone reached 2147477 ticks at
p99. Component percentiles need not refer to the same call. The pilot
fails the cost requirement and does not replace the 30-boot campaign
for [#492](https://github.com/jordanhubbard/agentos/issues/492).

## Full regression gate failed

[make gate](gate.log.gz) stopped after 22 board passes at test-child-spawn.
[Raw serial](gate-deadline.serial.gz) shows generation 2 untraced at
123789845 ticks (1.981 s). Of those, 123789748 ticks elapsed around
status_call in tests/child-spawn/parent_pd.c. This includes waiting and
scheduling. The receipt does not identify the root cause. This run used
the ordinary child workload outside the three paired cost pilots.

To retry that target and cover remaining targets after the first failure:

    taskset -c 1,3,5,7,9,11,13,15 timeout -k 20 2400 make -k test-child-spawn test-child-late-write test-serial-rx test-trust-anchor test-fault-handler test-riscv64 test-vnet-control test-vnet-two-guest QEMU_TEST_TIMEOUT=300

The [retry and remaining tests](remaining.log.gz) passed all 25 board
checks, including child-spawn and two-guest networking. This establishes
coverage across two invocations. The original gate remains failed.

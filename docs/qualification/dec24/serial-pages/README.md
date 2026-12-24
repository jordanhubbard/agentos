# Arm PL011 transfer pages

[Issue 503](https://github.com/jordanhubbard/agentos/issues/503) ·
[Acceptance](../../acceptance.md) · [Input policy follow-up](../serial-authority/README.md)

Rebuild in a short private Linux checkout with the [lab toolchain](../../runbook.md),
release SDK 0.8.0 and QEMU 10.2.1 TCG. The source manifest in source.gz lists
Git object IDs for the tracked C, assembly, Rust, build and linker inputs
checked against the private tree. check-source.gz is the separate focused
build. Each .rc records command exit status. Preserve raw terminal escapes.

    make test-log-ring-host
    make test-serial-rx QEMU_TEST_TIMEOUT=300
    make test-child-spawn test-child-late-write QEMU_TEST_TIMEOUT=300
    make test-log-rings test-log-isolation test-log-collector-fault QEMU_TEST_TIMEOUT=300
    make test-trace-paired QEMU_TEST_TIMEOUT=300
    make test-host
    cargo test --locked --offline -p xtask
    make gate QEMU_TEST_TIMEOUT=300

Run the targets serially. To reproduce the [negative control](shared.log),
start at 042b198ae0 and take only the parent and xtask marker changes from
the #503 commit. Run test-serial-rx. The parent opens a nonzero slot and
puts a marker in its page at the collector's offset. Subsequent collector
traffic destroyed the marker on the old mapping. QEMU failed with
`FAIL serial transfer page alias` (make exit 2). The [private mapping](test-serial-rx.log)
preserved the marker through 100 generations and two distinct interrupt
bursts. A successful marker alone would not prove every mapping disjoint.

Root allocates one new 4 KiB frame per diagnostic PD plus a policy page.
Each client retains 0x10005000 and eight 512-byte offsets. The trusted
driver maps the root page at 0x2b101000 and caller i at page i+1. It checks
the entire seL4 badge and the root-provided bitmap before accepting OPEN.
The IPC payload cannot select a page. The host dispatcher test exercises
invalid badges, TX and RX buffers, per-slot status and reuse. Its simulated
registers establish no interrupt or physical isolation result.

The trusted driver sees every page. Root still controls mappings and badge
derivation. No quotas, handle generations, authenticated UART output,
protection against a compromised driver or additional kernel proofs.
This first change leaves input replication in place. Deploy with #504.

Both host commands, all seven focused board targets and the
[full gate](gate.log.gz) exited zero. The gate recorded 47 board passes,
including guest console I/O and the two-guest VNET reconciliation check.
The optional RemoteOS SDL binary was unavailable. See xtask.log for
ignored tests. The single paired boot checks function only.

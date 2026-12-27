# Local provider death after remote file modification

[Issue 545](https://github.com/jordanhubbard/agentos/issues/545) ·
[Criteria](criteria.txt) · [Tools](versions.txt) · [Runbook](../../runbook.md#disk-and-ownership-fault-matrix)

The earlier [kill test](../../dec26/replica-stall/) stopped both processes
when it saw the pending marker. This test leaves the NBD file service
and a second provider alive. It uses disposable 64 MiB files on one
Linux host. The test filter stops the file service after the file
plugin returns success at offset 512, before it can reply. The client
observes the stop, compares both sectors directly and checks that
the provider holds the gate before killing it. It resumes the peer
and checks that the gate is free.

In the [CI command run locally](final.log.gz) and [ten repeats](repeat.log.gz)
each of the Alpha source and Beta destination paths showed the remote
change and unchanged local sector. A successful write at offset zero
and a read and flush through the surviving provider preceded each cut.
Beta also denied a write before writer admission. After the kill the
surviving connection returned EIO on read, flush and write. Offset
1024 stayed zero on both disks. Fresh opens failed on the survivor,
a restarted replica provider and a local-only restart. The Rust
controller then ran its actual grant exchange against each affected
directory. Both returned the unresolved write error, kept the original
owner and marker and left no staged grant.

A [negative control](negative.log.gz) used a disposable copy of
epoch_provider.c with only the intent lookup in enter changed to
look for a different filename. The test failed at the retained read
assertion. No modified provider is shipped.

This is process loss with a running host. The file comparison shows
visibility only. It establishes neither persistence after power loss
nor recovery of external ownership. No guest, board or network
migration ran in this test. Runtime authority and provider code are
unchanged.

## Reproduce

Use [the Linux NBD prerequisites](../../volume.md). For unpacked
nbdkit set NBD_FILE_PLUGIN and NBD_DELAY_FILTER to absolute paths.
The new target uses a private Rust temporary directory in /var/tmp
and a 30 second timeout around the fault client.

    sha256sum -c docs/qualification/dec27/replica-lost-ack/sources.sha256
    make GUEST_OS=none test-epoch-replica test-epoch-identity test-epoch-owner test-epoch-lost-ack
    export AOS_EPOCH_TOOLS="$PWD/_build/tmp"
    cargo test --locked -p xtask --lib lost_ack_blocks_owner -- --ignored --nocapture

Repeat the last command ten times for the repeated series.
[Host tests](host.log.gz) used make test-host with the
[pinned SDL operator](../../dec26/cm5-join/remoteos-sdl.digest).
[Policy](policy.log.gz), cargo fmt -p xtask -- --check and
clang-format checks on both changed C files passed.

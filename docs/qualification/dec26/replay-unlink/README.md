# Self-exec after unlink on Linux

[Issue 517](https://github.com/jordanhubbard/agentos/issues/517) ·
[Original acceptance](../../acceptance.md#campaign-replay-after-a-rebuild-497) ·
[Test](../../../../xtask/src/qualification/receiver_series/fence.rs)

On the shared NFS4 checkout, the [old test](nfs-before.log.gz)
failed when the running image still had a resolvable name after
the parent unlinked its disposable hard link. The assumption that
current_exe must be nonexistent depends on the filesystem.

The child waits for EOF, checks that the parent supplied its exact
launch path and requires that name to be gone. If current_exe still
resolves, the alias must be in the same private directory and have the
same device and inode as /proc/self/exe. The test requires the literal
process link as the replay command, executes it and verifies the test
listing. Production launcher code and deadlines are unchanged.

    cargo test --offline --locked -p xtask --lib replay_after_executable_replacement -- --nocapture
    make test-host

Run with build output on NFS and again with a local Cargo target
directory. [NFS](nfs-after.log.gz) retained a resolvable alias.
[Local disk](local-after.log.gz) had no resolvable pathname. Both
replayed successfully. In a disposable local copy replacing
`Command::new("/proc/self/exe")` in replay_command with
`Command::new(std::env::current_exe().unwrap())` [failed](pathname.log.gz)
the program check. [Host tests](host.log.gz) passed using the shared
checkout's default output, with the optional external RemoteOS SDL
binary unavailable. That run also included the #492 archive tests in
the same worktree. This checks executable replay, without rerunning
guest migration.

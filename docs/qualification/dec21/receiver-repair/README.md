# In-place guest RAM repair, 21 December 2026

[Acceptance](../../acceptance.md#post-fence-receiver-ram-repair)
and [procedure](../../receiver.md#post-fence-ram-repair). Two QEMU
virt-10.2 Cortex-A57 machines per transfer ran seL4 with a 512 MiB
Buildroot guest on one Linux host. Storage and quorum services were
local. Groups overlapped each other and a separate soak. Each used
direct v7 stop-read staging, the clock workload and the background-plain
job. This is a diagnostic with a trusted controller and private files.

In versions.txt the first two lines identify the source parent and local
NVMe build base. final.sha256 gives the source overlay. The other two
manifests are substitutions relative to final. All controllers ran the
same repair logic. The run overlay handled repair, bad, repeat and the
first clean trial. The check overlay added replay for the two remaining
clean transfers. Final adds the open descriptor regression test. Host
tests also included ../drain-clock/fixtures.sha256.

Successful receipts preserve replay inputs. Large transport captures
and private paths are excluded. The negative commands exited nonzero.
Bad rejected a changed copy before writing guest RAM. Repeat detected
a second mismatch during the new full RAM scan. Each log shows
denied writes, process death and staged ownership. The controller did
not commit or dispatch. The lab guardian removed private storage.
These tests establish no ability to continue after host or process loss.

```sh
proof=docs/qualification/dec21/receiver-repair
sha256sum -c "$proof/final.sha256"
sha256sum -c "$proof/../drain-clock/fixtures.sha256"
cargo test --offline -p xtask
timeout 240 make test-host policy-check
make qualification-desktop-write
```

Run separately. Inspect functional, retry_coverage, ownership_replayed
and all_callbacks_under_limit. A missed deadline returns nonzero.

```sh
FP_RUNS="$(echo "$proof"/repair/checkpoint-*)" make qualification-check-fp-series
FP_RUNS="$(echo "$proof"/clean/checkpoint-*)" make qualification-check-fp-series
```

Negative replays removed the mismatch, changed the copy digest, removed
the second stale rollback attempt, permitted the first, changed the
repair PID in both receipt and event, made the initial digests equal,
duplicated the completed repair or substituted an ordinary comparison.
See checks.txt. These are consistency checks on trusted records.

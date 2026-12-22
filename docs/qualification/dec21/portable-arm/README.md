# Portable worker and cluster lab

[Issue 449](https://github.com/jordanhubbard/agentos/issues/449) ·
[Acceptance](../../acceptance.md#portable-arm-worker-media) ·
[Build and launch](../../runbook.md#expanded-portable-cluster-kit) ·
[Included instructions](../../../../boards/qemu-aarch64/LAB.md)

The private artifact on madmax is
`_build/evidence/portable-zaPwAK/agentos-lab.tar.zst` (105305995 bytes).
Verify the [external digest](archive.sha256), [runner manifest](SHA256SUMS)
and [media manifest](MEDIA.sha256). Use a disposable Linux x86-64
environment and local storage. No removable media writer or physical
board installer is included.

## Why this boot path

The [worker controller](../../../../xtask/src/qualification/arm/port.rs)
previously required a development checkout and a direct loader address.
The packaged mode boots the reviewed raw disk read-only on QEMU virt
through U-Boot 2024.07. The controller stages regular files with fixed
lengths, checks the staged copies against the [compiled pair](../../../../boards/qemu-aarch64/admission.sha256)
and requires payload verification before UART readiness. Worker grants
bind to the disk digest. Only one loader digest is permitted. The
original development command retains its direct payload identity.

The operator, local evidence storage and host remain trusted. The
digests cannot authenticate their own runner. An independent trusted
archive hash must be checked before extraction. The two cluster disks
and worker profile use different board images. No simultaneous mixed
deployment, remote host fencing or physical device support follows.

## Reproducibility and failures

The [first overlay](first.sha256) produced identical media but distinct
runner bytes on two local checkout paths. The binaries contained an
absolute checkout path used for scratch files. The packaged-lab feature
uses runtime temporary storage. The kit recipe disables incremental
compilation and debug info for its runner. The [revised overlay](stable.sha256)
produced identical archives in busy and cancel, confirmed with cmp.
The regular kit target also built and preserved the original disk list.
This is same-host reproducibility with the same dependency cache.
Source manifests predate the final narrative updates.

Tests ran from a new extraction with an empty home and a restricted
[executable path](runtime-path.txt). Git, Cargo, Rust and C compilers
were absent from that path. The local voters used loopback. Network
access was not disabled at the host. Three other fresh extractions
received a one-byte disk substitution, a one-byte firmware substitution
or a disk symlink. Recomputed manifests passed in each modified copy.
The [runner refused all three](refusals.jsonl) before any emulator
or voter launch and the guardian removed private scratch.

## Results

All [eight packaged suites](results.jsonl) passed. The cluster suites
used the installed images. The managed guest recovered by cold boot
from its prior disk. The [15 worker serial extracts](boots.txt) show
the loader, payload match and management UART readiness. This includes
the intentionally [killed child](expected-kill.json) of arm-cleanup.
The outer cleanup test confirmed four reaped children and a surviving
sentinel. Default and packaged xtask runs each passed 351 tests and
skipped one SATA case. That case passed separately. Host tests, policy
checks, direct Arm fencing and admission passed. All seven earlier
admission artifact digests matched. No kernel or guest change was made.

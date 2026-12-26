# Reviewed HP and Pi archive replay

[Issue 461](https://github.com/jordanhubbard/agentos/issues/461) ·
[Acceptance](../../acceptance.md#one-command-admission-archive-461) ·
[Command](../../runbook.md#expand-the-reviewed-admission-archive)

In a fresh [Linux checkout](environment.txt), the first offline build
could only resolve a yanked spin 0.9.8 in its cache. Running
`cargo build -p xtask` resolved spin 0.9.9 and populated the local
lockfile. The initial policy check required wrapping the shared EFI
pin. After rustfmt, `make test-host policy-check` passed and
`make qualification-desktop-write` exercised the ignored SATA case.
See [check excerpts](checks.txt) including `cargo test -p xtask --offline`.
This change affects host rehearsal. No new kernel gate is claimed.

The [first run](first.json) took 53.698 seconds before adding the
negative unit test and formatting the constant. The [final source](source.sha256)
took [53.099 seconds](final.json). Its [events](final.jsonl) include
the desktop USB display marker at 6290 ms under EPYC-Milan-v2 TCG.
The emulator matched the Pi payload and refused to execute it on
raspi4b. The SD trace counted 2840576 bytes read and zero writes.
The [directory-based control](legacy.json) took 51.782 seconds using
the [previous procedure](../admission-kit/README.md#local-transport).
All three receipts agree on disk hashes and clean teardown. The
final raw pair also passed an [independent reread](digest.txt)
against the earlier [disk pins](../admission-kit/disks.sha256).

For the [four refusal trials](refusals.jsonl), use the same target
with a disposable archive copy whose second byte is replaced by X,
a symlink to the intact file, or the intact file with AOS_SD_DTB
or BOOT_KIT set to /dev/null separately. Each failed with no
extract-admission.log or raw-disks in its evidence directory.
The private archive, raw files and emulator logs stay local.
No physical media were written and no Pi 5 boot was demonstrated.

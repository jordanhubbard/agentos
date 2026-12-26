# Restarting membership from an extracted admission lab

[Issue 519](https://github.com/jordanhubbard/agentos/issues/519) ·
[Launcher protocol](../../dec23/cold/) · [Authority](../../../TCB.md#cold-installed-launchers)

## Scope and acceptance

The [original admission binary](before.log) refused cluster-cold even
with the approved digest. Enable the existing experiment only in the
admission build. Require both expanded disk hashes, a successful run
outside the checkout, voter identity continuity, replay rejection,
refusal after interrupted reservation, recovery with witnessed exit
and refusal without a witness. Keep the legacy runner closed.

The outer archive used here was 108,624,904 bytes with SHA-256
`d90eea31f3a8898d712ac4343cec4629152dece166ef2000468e6faa57f4e8c1`.
This identifies one local artifact. Builds can differ. Use the
[build instructions](../../runbook.md#build-a-portable-admission-lab)
and [bundled procedure](../../../../boards/qemu-aarch64/LAB.md).
Verify the trusted outer digest before extracting under a short private
path. For this trial run the two manifest checks and admission expansion,
then with the exported desktop selectors run only the following suite.

    export ARMVIRT_BOOT_DIR="$PWD/empty"
    timeout -k 20 660 ./agentos-lab qualify cluster-cold

Linux 7.0.0-48-generic x86-64, Rust 1.98.0, QEMU 10.2.1 TCG,
etcd and etcdctl 3.5.16. One host provides all three mTLS voters,
the supervisor and both emulators. The [build](pack.log.gz),
[runner manifest](SHA256SUMS) and [media manifest](MEDIA.sha256)
correspond to the [22 successful checks](checks). The [expansion](expansion.json)
took 48.794 seconds. [Both disk hashes](expanded) matched the extraction
manifest and the [independent pins](../../dec21/admission-kit/disks.sha256).
The Pi image deliberately stopped on raspi4b. Arm virt uses separate
firmware. No Pi payload execution, physical installation, guest migration
or physical host fencing follows from this trial.

## Negative tests and regressions

* Before expansion, set AOS_PORTABLE_LAB=1 and invoke the suite with
  PC99_INSTALLED_SHA256 [unset](missing.log) or set to the
  [legacy digest](legacy.log) from LAB.md. Both failed before staging.
* With the valid pin and empty profile, substitute a new sparse file
  created with `truncate -s 8000000000` in a fresh private directory
  for PC99_INSTALLED. [Digest rejection](wrongbytes.log) preceded
  voter launch. Selecting managed instead of empty separately failed
  [Arm image validation](wrongarm.log). Both guardians cleaned up.
* Run `cargo test --locked --offline -p xtask --features FEATURE --lib fixed_lab_identity_and_scope`
  for [admission-lab](admission-lab.log.gz) and
  [packaged-lab](packaged-lab.log.gz). Each passed.
  [make test-host](host.log.gz) passed with the SDL helper, including
  547 xtask passes and 21 ignored tests.
* Build the [legacy kit](legacy-build.log.gz) with
  `make qualification-portable-kit`. With its own desktop digest and
  portable mode enabled, [four invocations](legacy-cli.log) rejected
  the suite, cold launcher, fence operator and resume mode.

## Inspect the trial

The archive is retained in the build workspace under
`_build/evidence/portable-ZgHjNa/`. Keep it private. The
[expansion event](expansion-runner.json) and the first cold event must
identify the executable recorded by SHA256SUMS. A complete run has
nine pairs of serial logs below the suite directory. Exclude the six
top-level negative firmware fixtures when counting. Keep clocks from
different process logs separate. Each process measures time relative
to its own start.

The [result](result.json) passed in 270.540 seconds. Nine PC99 serial
captures contain the 32-call survivor marker and nine Arm virt captures
contain entropy_pd. All 18 are compressed under the original attempt
paths. The [operator events](events.jsonl) show three preserved voter
identities, refused replay, an unconfirmed minority and a refused
retry after a pre-boot interruption until exclusion was recorded.
[Live operator loss](live-operator/events.jsonl) and
[separate process observation](observed/events.jsonl) allowed recovery
after witnessed exit. When the [last witness died](last-witness/events.jsonl)
without publishing proof, retry failed and ownership stayed reserved.
The lab disposed of that isolated state. The guardian reported zero
remaining children and removed scratch. Event extracts omit command
lines. Raw logs remain in the private trial directory.

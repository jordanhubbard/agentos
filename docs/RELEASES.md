# agentOS Release Protocol

An agentOS release is an evidence-bound transition of one exact repository
revision. It is not a version bump followed by an optimistic tag.

The Rust `xtask release` state machine is the sole release authority.
Top-level Make targets are thin entry points; the former mutating shell release
script has been removed.

## Authority and states

agentOS uses Semantic Versioning and annotated `vMAJOR.MINOR.PATCH` tags.
`CHANGELOG.md` is the release-note authority. `docs/ROADMAP.md` records planned
release outcomes; GitHub Issues and Projects record work state and dependencies.
`DESIGN.md` is the authoritative current architecture and must be reviewed
and updated for every release. `docs/TCB.md` remains the binding resource
ownership and qualification inventory. Keep these documents consistent.

A release moves through five deliberately separate states:

1. **Plan** — `make release` (or `release-minor`/`release-major`) is read-only.
   Bind the proposed version, branch, source revision,
   required gates, milestone, changelog authority, remote, expected tag, and
   repository-relative artifact paths supplied through `RELEASE_ARTIFACTS`.
2. **Prepare** — `make release-prepare RELEASE_VERSION=X.Y.Z
   RELEASE_DATE=YYYY-MM-DD` runs only on `release/X.Y.x` and updates declared
   version and release-note paths. Before committing the preparation, perform
   the design review below. Then commit and merge the preparation through its
   protected-main PR; do not tag or publish until the check state succeeds.
3. **Check** — `make release-check RELEASE_VERSION=X.Y.Z
   RELEASE_CLAIM=tooling|os|guests|desktop
   RELEASE_ARTIFACTS="_build/path/image ..."` runs from a clean prepared commit,
   rejects open milestone tasks, revalidates identity, and
   runs its exact gates. It writes an ignored receipt beneath
   `_build/release/<version>/`.
4. **Publish** — `make release-publish RELEASE_VERSION=X.Y.Z
   RELEASE_AUTHORIZE=publish-vX.Y.Z` requires checked `main == origin/main`,
   verifies branch protection and merged-PR integration, creates an annotated
   tag, and performs only a non-forced tag push. Provider artifacts are
   published only after the tag exists remotely.
5. **Verify published** — `make release-verify RELEASE_VERSION=X.Y.Z` is
   read-only. Confirm the remote tag, source revision,
   checksums, release page, and downloaded attached evidence agree with the
   receipt. Extra, missing, renamed, resized, or byte-different assets fail.
   Session evidence can contain ANSI bytes. The verifier checks `gh api --help`
   and enables `--allow-escape-sequences` only for binary downloads from the
   repository's numbered release asset endpoint to new private files.
   Older clients use their original binary download path. A refusal fails
   verification. Never strip control bytes or replay raw logs to a terminal.

Publication is idempotent when an existing remote tag points to the checked
commit and is a hard stop when it does not. An authorized replay reconciles
the receipt-bound assets; verification still rejects every unrecorded asset.

## Branch policy

- Product work lands on `main` through reviewed pull requests.
- GitHub protects `main` for administrators and requires current
  `Host-side TAP tests`, `Rust xtask check`,
  `Dual-arch OS-claim gate (aarch64 + x86_64, GUEST_OS=none)`, and
  `OS-claim gate (boot + guest net/blk/console proofs)` checks.
  The dual-arch check is a boot gate only (`GUEST_OS=none` is a stub VMM).
  The required OS-claim summary also waits for Buildroot net and blk proofs
  and the Ubuntu VirtIO, native isolation and two-VM VNET proofs. Publication
  rejects protection that omits this guest-I/O summary, even if the boot-only
  check is required.
- A release preparation uses `release/<major>.<minor>.x`.
- The release line contains release metadata and trunk-first backports, not
  unreviewed feature integration.
- The release PR must merge before the final tag is created.
- No release tool may force-push, move a published tag, or push directly to
  protected `main`.
- A partial publication is recovered by inspection and idempotent replay, not
  by deleting remote state.

Patch releases contain bounded correctness, security, and reliability changes
that already landed on `main`. New protocols, contract wire-format changes,
guest architectures, and significant features wait for a minor or major
release.

## Release evidence matrix

Every plan selects gates from the claims made by that release:

| Claim | Required evidence |
| --- | --- |
| Host-only library or tooling change | `make test-host` |
| agentOS root task or service behavior | `make gate` |
| Linux or FreeBSD guest behavior | focused target test plus `make demo-test` |
| Authenticated dual-guest networking | `make demo-test` with retained SSH transcripts |
| Network desktop proof | `make demo-desktop-test` with protocol and non-empty-frame evidence |
| Framebuffer or guest graphics | target framebuffer test plus guest DRM/input/frame capture |
| x86 guest support | x86 guest userspace, device, lifecycle, and isolation gates |
| Major/minor public narrative | claim-ledger verification and rendered deck QA |

Passing a narrower row does not prove a broader claim. A skipped gate must be
recorded as a limitation and may block publication depending on release scope.

## Required release identity

The Rust plan and checked receipt together record:

- proposed and previous version;
- exact source commit and branch;
- clean/dirty status;
- canonical remote;
- release milestone and open GitHub issues scoped to it;
- declared changelog and version paths;
- exact Make gate commands;
- expected annotated tag;
- planned artifact paths plus checked sizes and checksums;
- explicit, version-bound publication authorization.

Any change to the source revision, policy, gates, release metadata, or artifact
set invalidates the prepared receipt and requires a fresh check.

The release checker reads every page of open GitHub Issues. It includes
issues assigned to the exact version or series milestone (with or without
a leading v) and titles prefixed with `vX.Y.Z:` or `vX.Y:`. Pull requests
are checked separately through branch protection.

## Release notes and presentations

### Required design review for every release

Review `DESIGN.md` against the selected descriptors, manifests, contracts,
queue mappings, implemented lifecycle paths and qualification evidence.
Update its design baseline version and review date for every release,
including patches. A patch with no architecture change still records that
the design was reviewed for that version; it does not inherit unqualified
runtime claims from an older receipt.

Reconcile README, `docs/TCB.md`, `docs/DEVELOPER_GUIDE.md`, `docs/VNET.md` and
the roadmap with the design. Keep current behavior, optional compositions,
historical receipts and future work distinct. Include the design refresh in
the release preparation PR before exact-revision checking. This editorial
review is mandatory; the Rust release tool does not validate prose or update
`DESIGN.md` automatically. Do not move a published tag or replace its narrative
to incorporate a later documentation correction.

### Release narrative

Release notes are reviewed claims, not mechanically categorized commit
subjects. Each claim states:

- what users can do;
- the mechanism that makes it true;
- the gate and retained evidence;
- known limitations or unsupported configurations;
- migration, rollback, and cleanup boundaries.

Major and minor releases refresh the agentOS systems/security narrative after
implementation and gate evidence are final. Patch releases keep the previous
edition unless the patch corrects a claim in that artifact. A published tag is
never moved to carry a later documentation refresh.

## Recovery

Publication must report Git and provider state separately. If a branch push,
tag push, or provider release fails, the operator runs read-only verification,
retains the failure record, and resumes only when local and remote identities
still select the checked commit. A conflicting remote tag is a hard stop.

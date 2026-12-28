# Standby RAM readback during fenced migration

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Versions and hashes](versions.txt) · [CPUs](cpus.txt)

All six transfers missed the strict five-second application limit.
The two joined readback stages together took 63.816, 70.387 and
73.643 ms less in the respective pipeline trials. Retain the bounded
pipeline for that local improvement. Median application time was
5.951397 s with the pipeline and 5.579742 s sequentially. With three
trials per group on a shared host, variable retry counts and different
TCP intervals, the data cannot establish an end-to-end speedup.

The [seed reader](../../../../xtask/src/qualification/handoff/checkpoint/precopy.rs)
uses the [existing frame pipeline](../../../../xtask/src/qualification/handoff/checkpoint/import.rs).
The reader retains the descriptor. One worker consumes owned frames in
guest physical order into a single SHA-256. Two 2 MiB buffers replace one.
The worker joins even on a short read. The controller still checks the
full digest and keeps the standby paused. This changes all image_hash
calls including online seed verification. No change to the guest,
storage protocol, grants, timers, deadline or trust in the host and QMP.

## Fresh transfers

[Candidate](candidate/series.json) then [control](control/series.json)
ran on one i9-14900KF with seven management VMs under KVM and two
single-vCPU Cortex-A57 virt-10.2 boards under TCG on CPUs 8 and 10.
Each moved a 512 MiB Buildroot workload with a held journal write.
The six input manifests matched. Runner hashes in versions.txt appear
in candidate then control order and matched both controllers per trial.

Values in µs. Each stage shows ram_us / total_us from guest events.
The joined time includes concurrent controller work. Submit and receipt
start at cut-loop entry.

| Mode and first withdrawal | Stop read | Fence read | Submit | Application receipt |
|---|---:|---:|---:|---:|
| Pipeline storage 1 | 219903 / 220159 | 201130 / 201204 | 4497126 | 6187034 |
| Pipeline network | 251565 / 251765 | 196803 / 196862 | 4592789 | 5951397 |
| Pipeline storage 3 | 208318 / 208415 | 209710 / 209782 | 4133855 | 5180063 |
| Sequential storage 1 | 240394 / 240472 | 244628 / 244707 | 4516737 | 5579742 |
| Sequential network | 275208 / 275427 | 243508 / 243587 | 4070541 | 5503718 |
| Sequential storage 3 | 245197 / 245266 | 246489 / 246574 | 4448392 | 5842865 |

Both series passed functional replay including withdrawal, source
revocation, destination grant and revocation, duplicate denial, disk,
TCP and retry checks. All retained atomic readback. No sampled clock
went backwards. Largest sample gap was 1.392327440 s. Both guardians
removed scratch with zero remaining children.

## Reproduce

Use the [live lab setup and commands](../live-release/#reproduction)
with the dev runner only. Run once with this change and once in a
separate checkout at the parent revision in versions.txt. Use the
same offline commands there with live-seed in place of live-release
and candidate control in place of release dev. Each Make invocation
returned 2 for the application deadline. The [candidate](candidate/offline.log.gz)
and [control](control/offline.log.gz) offline reports matched the
live series JSON byte for byte. As before the receipts omit resource
command and step status events.

* [Focused test](test.log.gz) via cargo test --locked --offline -p xtask --lib standby_digest checks noncontiguous order, swap and short final read.
* [Rust suite](rust.log.gz) via cargo test --locked --offline -p xtask
* [Host suite](host.log.gz) via make test-host
* [Policy](policy.log.gz) via make GUEST_OS=none policy-check

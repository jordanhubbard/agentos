# Full release build of the live migration controller

[Issue 556](https://github.com/jordanhubbard/agentos/issues/556) ·
[Criteria](criteria.txt) · [Parent, versions and hashes](versions.txt) ·
[Lab trust boundary](../../../TCB.md)

**Keep the dev default.** The median application receipt took 6.145484 s
in release and 5.601899 s in dev. All six missed the strict five-second
limit. Both series passed functional replay, including withdrawal, exclusive
grant, duplicate denial, TCP, disk and timer checks. All six retained
atomic readback. No sampled clock went backwards. The largest gap
between clock samples was 1.562120624 s.

The [Make profile](../../../../mk/qualification.mk) selects Cargo release
for the series, resource controller and guest transfer, including their
dependencies. The [earlier pilot](../../dec26/live-host/) optimized
only xtask. In each trial both live-runner hashes matched the selected
executable. The six resource input manifests were identical. The
controller, QMP and evidence store remain trusted. No target code,
authority, workload, protocol or timing gate changed.

## Observations

[Release](release/series.json) and [dev](dev/series.json) ran in that
order on one shared i9-14900KF with seven KVM management VMs and two
single-vCPU Cortex-A57 QEMU virt-10.2 TCG boards on [CPUs 8 and 10](cpus.txt).
Each transferred a 512 MiB Buildroot guest with a held journal write.
Host tests used CPUs 20–27 during first setup. Host load and retry counts
varied. These measurements cannot establish causality or physical timing.

Times are µs. Stop bounds the final suspension through dispatch and
overlaps submit. Submit and receipt are relative to cut-loop entry.
The three intervening TCP intervals sum to the remaining response time.

| Build and first withdrawal | Attempts | Stop bound | Submit | Submit to FIN | FIN to SYN | SYN to receipt | Receipt |
|---|---:|---:|---:|---:|---:|---:|---:|
| Release storage 1 | 5 | 2724597 | 4274946 | 538093 | 469274 | 214615 | 5496928 |
| Release network | 7 | 2909767 | 4761370 | 396824 | 967051 | 186700 | 6311945 |
| Release storage 2 | 3 | 2908873 | 3820501 | 656904 | 1443499 | 224580 | 6145484 |
| Dev storage 1 | 3 | 2919194 | 4403877 | 288087 | 633453 | 210737 | 5536154 |
| Dev network | 2 | 2964411 | 4223809 | 471877 | 691474 | 214739 | 5601899 |
| Dev storage 2 | 3 | 3080145 | 4285522 | 437821 | 884120 | 215063 | 5822526 |

Release had a smaller stop bound in every pair. The fastest submit
still spent 2.325 s waiting for application receipt. In the first
release trial even removing the entire FIN to SYN gap arithmetically
leaves 5.027654 s. The gap alone cannot account for every miss.

## Reproduction

Use the [management prerequisites](../../dec26/live-budget/#reproduce),
[storage dependencies](../../dec26/replica-stall/) and four-board SDK
with no extra AOS options. Both Make invocations exited 2 on the
application deadline. Both guardians reported zero children remaining
and removed scratch storage. See [release result](release/result.json)
and [dev result](dev/result.json).

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export AOS_RESERVED_EVENTS=1 AOS_LIVE_BACKOFF=drain AOS_LIVE_HOLD=1
export AOS_FP_SOURCE_PERIOD=live-100 AOS_RECEIVER_CPU=1
export AOS_LIVE_VCPU_PAIR=8,10 AOS_LIVE_RESUME_LOG=serial
export AOS_LIVE_PERIOD=seven-net20-guest36
cargo xtask fetch-guest --profile buildroot.toml
taskset -c 0-15 cargo build --locked --offline --release -p xtask
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series LIVE_RUNNER_PROFILE=release BUILD_TMP_DIR="$(mktemp -d)"
timeout -k 25 3400 taskset -c 0-15 make qualification-live-fence-series LIVE_RUNNER_PROFILE=dev BUILD_TMP_DIR="$(mktemp -d)"
```

Extract in a fresh shell. The archives omit resource command and
step status rows and retain the guest events. Both [release replay](release/offline.log.gz)
and [dev replay](dev/offline.log.gz) reproduced the original JSON
byte for byte before Make returned 2.

```sh
for mode in release dev
do
  d=$(mktemp -d)
  tar -xzf "docs/qualification/dec27/live-release/$mode/receipts.tar.gz" -C "$d"
  p="$d/proof"
  FENCE_PAIRS="$p/t1 $p/t1/guest $p/t2 $p/t2/guest $p/t3 $p/t3/guest" make GUEST_OS=none qualification-check-live-fence
done
```

Substituting dev t2 and its guest into the release series produced
[mixed live runner builds](mixed.log) before report generation.
`make GUEST_OS=none LIVE_RUNNER_PROFILE=bad qualification-live-fence-series`
[failed before launch](invalid.log). [Release build](build.log.gz),
[make test-host](host.log.gz) and
[make GUEST_OS=none policy-check](policy.log.gz) passed.

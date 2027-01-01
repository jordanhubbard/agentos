# Native six-board CPU dispatch after quorum admission

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Tools and input hashes](versions.txt) ·
[Operator instructions](../../../../tools/cm5-pool/README.md#quorum-admission-before-native-qemu-boot)

## What ran

One Linux host ran three disposable etcd voters with certificate
authentication and role permissions. Two launchers had distinct voter
client identities, grant directories, empty checkpoint directories
and policy state. They shared one job identity and lab CA. The real
coordinator checked a local signed revocation list and attempted a
conditional start through etcdctl. Each launcher waited for its own
confirmed epoch and port before launching any QEMU process.

The [pilot](first.log.gz) passed. After adding checks for the exact
observer error, epoch syntax, revision record and all 144 tile files,
the [second run](verified.log.gz) also passed. The Rust
[test](../../../../xtask/src/qualification/quorum/cm5.rs) and C
[launcher](../../../../tools/cm5-pool/test_native_pool.c) check the
following observations on the second run.

| Attempt | Observation |
| --- | --- |
| [Observer](observer.log) | etcd denied permission and the start key was absent |
| [Alpha](alpha.log) | One start, six joins, six verified maps and 144 tiles |
| [Beta](beta.log) | No confirmed start for the same epoch |
| [Replay](reuse.log) | No second start after process exit and no change to the nonce |
| [One surviving voter](minority.log) | Fresh grant issued before stopping two voters, transaction timed out |

For each refusal the launcher exited 2, with no port report, no
board or worker files and empty job and policy directories. Alpha
started six independent QEMU Arm systems with native seL4 compute
children, using Ethernet gateways. The measured interval from
launcher setup through coordinator exit was 21,749 ms. This includes
the cold boots and six steps of a 2,303-word stencil. The verifier
checked signed packets, per-slot credits and independently computed
tile values. The host retained [record hashes](records.sha256) for
a roster, a revocation record and 144 nonempty tile files. This
exercise did not restore those files.

## Reproduction

Use the [native setup](../../dec26/cm5-auth/) and the
[Linux tool prerequisites](../cm5-combined/). Use a fresh writable
lab on a filesystem with O_TMPFILE support. The CPU lists reflect
this host. Adjust them for the test machine.

```sh
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
export CM5_LAB=$(mktemp -d)
timeout -k 15 490 taskset -c 0-15 make -j6 GUEST_OS=none qualification-cm5-native-quorum
make GUEST_OS=none qualification-cm5-native-quorum-replay
```

The [image hashes](images.sha256) identify the launcher, gateway,
loader and system. The [public capture](dispatch.tar.gz) contains
only the winner's logs, signed first requests, public keys and
packet captures. The [offline replay](replay.log) verifies the
original, then copies slot 1's public keys over slot 0's in a
temporary directory. The signature check must fail with exit 1.
Replay checks the recorded computation. It cannot prove the launch
order or re-establish quorum history.

## Limits

The Linux operator controls QEMU, the launcher, the log directory,
key provisioning and the etcd clients. The unprivileged compute
children do not receive voter credentials. Separate launchers run
as the same host user. A malicious host can bypass the launcher.
The one-use transaction does not fence a running owner. No physical
CM5, VideoCore, DMA containment, native restart or distributed host
failure was tested. The independent Linux worker regression below
uses software Vulkan.

## Regressions

* [Linux quorum](linux.log.gz) passed both wire profiles with
  `make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"`.
* [Authenticated native regression](auth.log.gz) passed normal,
  board loss, lost acknowledgement, malformed requests and padding.
  The lost acknowledgement repeated one execution.
* [Host tests](host.log.gz) passed with `make test-host` and the
  [pinned SDL client](../../dec26/cm5-join/remoteos-sdl.digest).
* [Rust](all.log.gz) passed 605 tests with 48 ignored using
  `cargo test --locked --offline -p xtask`. The native and Linux
  quorum tests are selected explicitly by their Make targets.
* [Ethernet](ethernet.log.gz) and [UART](pool.log.gz) each passed
  normal execution and board loss. Run these and the authenticated
  cases with separate lab directories.

```sh
for path in ethernet pool auth
do
  timeout -k 15 490 taskset -c 0-15 make -j6 GUEST_OS=none "qualification-cm5-native-$path" CM5_LAB="$(mktemp -d)" || exit 1
done
```

The [OS gate](gate.log.gz) exited zero with 27 Arm, 10 RISC-V and
10 x86-64 QEMU passes including two-guest VNET reconciliation.
With MICROKIT_SDK and REMOTEOS_SDL_BIN set to the versions above,
run `timeout -k 30 2000 taskset -c 16-27 make gate`.

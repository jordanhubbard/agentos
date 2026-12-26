# Installed admission in a disposable quorum

[Issue 469](https://github.com/jordanhubbard/agentos/issues/469) exercises
two QEMU machines on one Linux host. Three etcd voters use separate
directories and mutually authenticated loopback endpoints. The operator
enrolls the certificate digest and private media digests for each launch
profile. The controller compares that record while consuming the proposal
and recording the incarnation. See the [trust boundary](../../../TCB.md)
and [acceptance criteria](../../acceptance.md).

## Reproduction

Use the [archived input procedure](../../runbook.md) for desktop kit
XD1SPa and ARM virt profiles zpq2Mm and NBWfvm. These are local inputs.
Other lab kits have different digests. Start in an initialized checkout
with the Linux qualification tools on PATH and those archives extracted.
Keep all disks as ordinary files. Use a new output directory per run.

```sh
unset AOS_PORTABLE_LAB
export TMPDIR=/var/tmp
lab="$PWD/_build/evidence"
work=$(mktemp -d)
export PC99_INSTALLED="$work/pc99.raw"
zstd -d --sparse "$lab/desktop-kit-XD1SPa/boot-kit/agentos-pc99.raw.zst" -o "$PC99_INSTALLED"
export PC99_INSTALLED_SHA256=7636a9ac11d7415c007fba2713ddc3fefcf97fba2778877fd2156051400f4d5a
export ARMVIRT_BOOT_DIR="$lab/armvirt-zpq2Mm"
timeout -k 20 660 make qualification-installed-nodes
timeout -k 20 660 make qualification-installed-gateways
export ARMVIRT_BOOT_DIR="$lab/armvirt-managed-NBWfvm"
timeout -k 20 660 make qualification-installed-guest-recover
AOS_CLUSTER_GUEST_LOSS=restore timeout -k 20 660 make qualification-installed-guest-io
```

Each invocation provisions a separate lab. The voter outage retains the
operator process. The supervisor crash test retains an outer guardian.
Neither demonstrates independent operator recovery across host boots.
That remains [issue 470](https://github.com/jordanhubbard/agentos/issues/470).
Withdrawal gates new joins. Existing writers still require fencing.

## Failure and correction

The first restore attempt failed at transaction 20 after the guardian
replaced both client certificates. The old enrollment correctly refused
the replacement PC. See `restore-before.json`. The guardian now compares
both retired states, consumed tokens, prior certificate digests and the
current media against the two prior records in one root transaction.
It can change the certificate fields together only after fencing.

## Observed on December 23 UTC

Linux 7.0.0-48-generic x86_64, Rust 1.98.0, QEMU 10.2.1, etcd
3.5.16. Local test clones used base 2827e882fa with the
[checksummed source overlay](overlay.sha256). The separate management
VM tools were unused. All four final runs removed scratch and left zero
tracked children.

|Run|Elapsed|Result|
|---|---:|---|
|[Nodes](nodes.json)|82.652 s|Five boots, two replacements, clone and stale requests denied. Seven records retained across total voter outage. Leader replaced and minority dispatch refused.|
|[Gateways](gateways.json)|62.710 s|Two gateway kills and replacement without command retry.|
|[Guest recovery](guest-recover.json)|100.470 s|Cold guest recovery with verified disk state.|
|[Guardian restore](rotation.json)|124.964 s|Both replacement nodes admitted after rotation, inherited guest sector checked and workload torn down.|

The [node events](nodes.jsonl) show three denials then success with the
same [join input](join-input.json). The [rotation events](rotation.jsonl)
show transactions 20–22 rejecting the wrong media comparison, accepting
the [joint update](rotation-input.json) and rejecting replay. These are
selected events from disposable labs. No private keys are included.

`cargo test --offline -p xtask` passed 372 tests with one ignored.
`make test-host policy-check qualification-desktop-write` passed,
including the separately selected ignored SATA test.

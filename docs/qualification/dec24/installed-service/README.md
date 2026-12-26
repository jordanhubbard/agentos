# Installed pair monitoring across client and voter loss

[Issue 478](https://github.com/jordanhubbard/agentos/issues/478).
Use the Linux host, SDK and private installed inputs from the
[cold launcher suite](../../dec23/cold/README.md). Use an initialized
checkout with [the qualification lock](../../dec23/guest-disk/qualification.lock)
as Cargo.lock and the same etcdctl, etcd and QEMU on PATH. Keep the
test directories private. No host devices are written.

```sh
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-zpq2Mm"
TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-service
TMPDIR=/var/tmp timeout -k 20 720 make qualification-installed-cold
```

## Trust and protocol

The Linux harness provisions a private three-voter etcd quorum and
holds administrative keys. The confined launcher has controller and
two board credentials, process handles and QMP authority. It stays
alive across monitoring clients. The test loses a monitor and restarts
all voters. It keeps the board supervisor, host and private storage.

|Principal|Permitted operation|Limit|
|---|---|---|
|Administrator|Issue boot grant, rotate monitor, put exact receipt at enrollment/drain|Trusted with the entire lab|
|Monitor|Write enrollment/health and read nodes/health over mTLS|No owner, drain, boot grant or receipt writes|
|Launcher controller|Read enrollment and manage nodes/|Can certify health and retirement, cannot issue a request|
|Board clients|Propose and read their own state|No health request or drain write|

The initial receipt is v1-OWNER-0-PC-ARM, with a fresh owner nonce
and both full incarnation tokens. A probe contains v1-OWNER-N for
the next decimal sequence. The launcher checks QMP running state and
quorum membership for each board, then conditionally advances the
receipt with the same owner and pair. Compare both member values,
owner, exact request and previous receipt together. No client input
selects a QMP method. A receipt attests a past observation. It cannot
guarantee current guest or application health.

There is a single mutable request slot. A writer can overwrite or
starve another request. Clients must coordinate and read the latest
receipt after lost replies. Revoking the identity blocks future writes
but cannot retract a previously submitted request. The launcher polls
at most four times per second and accepts up to 128 sequence advances.
It logs at most 16 invalid requests. The test bounds the service loop
at 240 seconds plus in-flight operations. A failed read alone never
releases ownership. An uncertain mutation, lost launcher or timeout
requires reconciliation through the [fencing procedure](../../dec23/cold/README.md#last-witness-lost-before-publication).
Drain compares the exact last receipt, publishes draining, probes and
stops both processes, retires both identities and removes the receipt
and owner together on the normal path.

## Evidence

The [installed run](result.json) took 49.541 s on base 56c6644c99
with [these inputs](overlay.sha256). Local evidence is in
cluster-service-aYYPGQ. The [selected events](events.jsonl) use
elapsed microseconds per source directory. Launcher 2009130 held
PC99 2024875 and ARM virt 2041445. Monitor 2057543 was killed
after its first write, before reading the reply. A fresh etcdctl
read confirmed sequence 1. The old identity lost read and write
access. The replacement recovered the same receipt after the three
voters restarted, then submitted sequence 2. Malformed text, a stale
owner, replay, a skipped sequence and padded text left the receipt
unchanged. Each original board had five successful observations
including startup and drain. No duplicate launch occurred. Scratch
was removed and no tracked child remained.

This is a bounded, single-host QEMU service test. The health slot
belongs to one installed pair. Multi-tenant dispatch, permanent node
daemons, remote fencing and physical-host survival remain unqualified.

The same inputs passed `cargo test --locked --offline -p xtask` (384
main tests passed and one ignored), `make test-host policy-check`
and the [cold launcher regression](cold-regression.json) in 265.815 s.
The local cluster-cold-203sWT logs recorded nine PC99 and nine ARM
virt starts across the recovery and refusal controls.

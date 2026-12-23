# Independent installed launchers

[Issue 470](https://github.com/jordanhubbard/agentos/issues/470) uses
the [installed PC99 and ARM virt inputs](../enrollment/README.md) with
the empty ARM profile. Use the same Linux toolchain and a kernel with
Landlock ABI 6 and seccomp. In the initialized Linux checkout, prepare
the ordinary files as in that procedure, stopping before the first
nodes command. Run the source-built harness.

```sh
export ARMVIRT_BOOT_DIR="$PWD/_build/evidence/armvirt-zpq2Mm"
TMPDIR=/var/tmp timeout -k 20 660 make qualification-installed-cold
```

Use the printed cluster-cold directory. Each attempt has its own
reservation input, result, diagnostics and events. Successful attempts
also have pc99 and armvirt directories with serial capture. Check
result.json for cleanup. Keep all inputs private. A new invocation
provisions an independent disposable lab.

## Recovery boundary

One external operator keeps the reviewed files, mTLS credentials and
etcd data directories across launches. The recurring process starts
from a fresh executable, its delegated files and a request on stdin.
No board or launcher remains alive across the three-voter restart.
The operator and OS stay alive. The test does not restore an operator
after host loss or transfer a running workload. See the
[authority inventory](../../../TCB.md#cold-installed-launchers).

If an attempt ends without an authenticated release, stop dispatch.
Read the durable owner and consumed nonce after quorum returns. A grant
timeout is insufficient to clear ownership. The only automatic recovery
here checks the exact pre-boot exit and absence of either emulator launch
before a conditional operator release. Later cuts need separate process
or hardware fencing. Do not delete the voter data to force a restart.

## December 23 results

The [final source overlay](overlay.sha256) on 2827e882fa ran with
Linux x86_64, QEMU 10.2.1, Rust 1.98.0 and etcd 3.5.16. The
[dedicated suite](cold5.json) passed in 118.199 seconds with zero tracked
children and scratch removed. [Operator events](operator.jsonl) record
13 distinct reaped launchers, three preserved voter identities and the
conditional release after the interrupted acquisition. Compare the
[reservation inputs](reservations.jsonl), [selected child events](launchers.jsonl)
and [serial hashes](serial.sha256). Full logs remain in the private
cluster-cold-PXO0g1 run directory.

|Attempts|Observation|
|---|---|
|unpublished, first, replay|A staged grant alone failed. The published grant booted both installed images. Its replay failed.|
|expired, minority|The two-second grant disappeared. Two voters were then killed. The transaction client hit the nine-second deadline. After quorum returned the operator verified no owner or consumed nonce.|
|retired-controller, stale-request|The previous principal lost access. The new principal could not publish a grant or use the stale request.|
|copied, rewritten, stale-media|Rejected a PC record copied over ARM, a byte-identical ARM record at a different revision and a one-byte change to private ARM U-Boot.|
|interrupted, unfenced, second|The launcher exited with status 86 immediately after reservation. A fresh grant failed until explicit fencing. Both replacement boards booted, answered probes and retired.|

Before the client deadline, [two](cold2.json) [runs](cold3.json)
timed out at the 150-second launcher bound during minority operation.
The etcdctl transaction process remained live well past its requested
five seconds. Its replacement is killed and reaped locally on timeout.
The post-quorum check is required even if local cancellation succeeds.
The earlier runs used the cluster-nodes entry point during development.

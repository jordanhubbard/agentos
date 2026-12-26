# Witnessed cold volume and second boot

[Acceptance](../../acceptance.md#durable-cold-service-after-witnessed-loss)
and [producer, reader and trust assumptions](../../volume.md#retain-a-witnessed-cold-disk).
All trials ran on one Linux x86 host with local NVMe. The supervisor
uses three local etcd voters and two or three QEMU ARM virt slots.
A new process reads the retained generation after guardian cleanup.
Use [these build prerequisites](../witness-cold/README.md). The last
two lines of versions.txt are the parent and scratch checkout base.
The source overlays were hash checked before running. Selected events
exclude command lines and credentials. Private raw disks stay outside Git.

Use a separate root from the producer instructions for each case.
Set AOS_SUPERVISOR_PHASE and AOS_SUPERVISOR_SLOTS from the filename,
for example retired3 means retired with three slots. Use the final suffix
as AOS_CUSTODY_COLD. For claimed3-1 omit AOS_VOLUME_ROOT to exercise
disposable recovery. The initial claimed2 attempt on first.sha256
[refused all four cuts](first.jsonl) with occupied list registers.
The supervisor [resumed the source](first.stderr) and the outer
[trial failed](first.json) before exercising storage. The final overlay
adds a post-stop kill point and names the retained lock field.
No capture threshold or eligibility condition changed.

After each durable success invoke the reader twice with the same pin.
Require the first readback digest to equal the producer's cold-readback
payload hash, the successor parent to equal the admitted pin, and stale
reuse to fail. On a private copy of retired3 generation one, writing X
at offset 10485760 produced [disk rejection](tamper.json) with its original pin.

For negative runs wait for failure and set F to the failed producer's
evidence path. Probe the blocked root with the actual staged digest.
This use of a log value is restricted to rejection tests.

```sh
pin=$(jq -er 'select(.event.volume_published) | .event.volume_published.manifest_sha256' "$F/events.jsonl")
test -d "$AOS_VOLUME_ROOT/.incoming"
timeout -k 12 180 make qualification-checkpoint-volume AOS_VOLUME_PIN="$pin"
```

* [pending](final-claimed3-pending.jsonl) returns an error before stop,
  checks that ownership remains held and revokes the cold permission.
  [Subsequent reader](deny-claimed3-pending.json) was refused.
* [crash](final-retired2-crash.jsonl) kills the controller after stop and
  revocation, before reader admission. The [guardian](final-retired2-crash.json)
  recorded SIGKILL. The [next process](deny-retired2-crash.json) was refused.

These probes require nonzero status. No reader launched a guest for a
stale pin, pending root or corrupt disk. The observers and host filesystem
remain trusted. There is no automatic pending-root reconciliation.

| Producer | Loss to fresh service | Generation two run including cleanup |
|---|---:|---:|
| [claimed 2](final-claimed2-1.json) | 34.461 s | [23.332 s](restart-claimed2-1.json) |
| [retired 2](final-retired2-1.json) | 35.970 s | [24.070 s](restart-retired2-1.json) |
| [retired 3](final-retired3-1.json) | 34.042 s | [24.789 s](restart-retired3-1.json) |

Each instance retained four records. Loss begins at custodian kill.
These are single observations. Stale pins failed in all three cases.
[Disposable recovery](final-claimed3-1.json) also passed.
[Host checks](checks.txt) cover this Linux harness change. No OS
release gate was rerun for it.

For retired3 use a disposable copy of generation two with its receipt
in the [cold transfer procedure](../../volume.md#move-a-cold-volume-in-the-linux-lab).
The [move](move.json) sent 446110783 bytes over authenticated
loopback in 718 ms. This interval excludes guest boots and fencing.
The [retired source](retired.json) refused the generation two pin
and [also refused](retired-current.json) the current generation three pin
from .evidence.source.volume.manifest_sha256. The destination wrote
generation four. Use its receipt for an independent fifth generation.
The [fresh restart](destination.json) passed. Generations two through five matched on record digest and instance, with each parent digest verified.

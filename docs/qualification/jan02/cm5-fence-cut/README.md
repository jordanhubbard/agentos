# Lose a CM5 fence write reply after the commit

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Base](base) · [Versions](versions) ·
[Operator procedure](../../../../tools/cm5-pool/README.md#reconcile-an-uncertain-fence-submission)

The [earlier recovery test](../cm5-inspect-fence/) ignored a saved
write verdict. Here a real etcdctl 3.5.16 client loses its connection
before it can return a transaction verdict. The client, credentials,
role permissions, compare-and-put transaction and subsequent inspection
are unchanged. Only the disposable lab injects a fault.

## Method

The [relay](../../../../xtask/src/qualification/quorum/cm5/fence_cut.rs)
binds a fresh port on the voter's loopback IP. The fencer still authenticates
the voter with its IP certificate and the voter verifies the client.
No TLS is terminated at the relay. The relay accepts one connection,
forwards encrypted client bytes and checks the fence using a separate
authenticated, default linearizable get before forwarding **each** chunk
from the voter. The expected ID must be absent or different before launch.
Only this transaction can write that ID during the test.

Once the independent connection observes the new ID, the relay discards
the pending chunk and closes both streams. The byte count is a socket
read length. It cannot identify a particular encrypted response. The
client must exit 1, report an unavailable connection ending in EOF and
produce zero stdout bytes. An early disconnect, observer failure or
timeout fails the exercise. A new connection then checks active job and
fence together. The operator cannot use the relay's observation alone
to authorize recovery.

## Reproduce

Use [mixed-fleet prerequisites](../../dec31/cm5-atomic/#reproduce).
Run on an isolated Linux test host with KVM, three local TLS etcd
voters, three Arm TCG and three x86 KVM Linux workers, four virtual CPUs
per worker, and software Vulkan. Use the pinned tools and jq. Never
copy private credentials or point the relay at existing services.

```sh
set -eu
umask 077
export TMPDIR=/var/tmp CARGO_NET_OFFLINE=true
unset CM5_FENCE_CUT
/usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
  qualification-cm5-fleet-fence-cut CM5_LAB="$(mktemp -d)"
/usr/bin/timeout -k 10 360 taskset -c 0-23 make GUEST_OS=none \
  qualification-cm5-fleet-confirm-lists CM5_LAB="$(mktemp -d)"
make GUEST_OS=none test-cm5-reserve
taskset -c 24-31 make GUEST_OS=none -j4 test-host BUILD_TMP_DIR="$(mktemp -d)"
```

The first command runs the eight-handoff case with CM5_FENCE_CUT=1.
The second is a direct control without any relay. Local credentials
and allocation IDs vary. The [original pilot](original.gz) used only
the first IP. The [eight-handoff pilot](eight.gz) retained the bound
listener until client exit and matched the voter IP. Both preceded
the explicit EOF check. [Host](host.gz) and [CLI](cli.gz) regressions
passed 766 focused tests (219 ignored), one reservation library test
and 15 CLI tests.

## Results

[Final target](final.gz) passed. The [eight-handoff run](quorum.gz)
took 49.58 s including the guest workload. Both cuts withheld a 31-byte
chunk. The [original](fence-original.stderr) and [eighth successor](fence-resumed.stderr)
clients returned EOF, exit 1 and no verdict. The CLI regenerated both
submitted writes and both inspection transactions byte for byte.
It rejected each empty write reply and confirmed only the independent
[original](original.observed) and [successor](resumed.observed) observations.
The two expected unconfirmed-record messages in the Make output are
negative checks. Repeated and stale assertions failed. The ninth
handoff was refused. Retirement retained 14 starts and left zero holds.

The [direct control](control.gz) ran for 22.08 s with no handoffs,
received a [normal success reply](control.reply) and retained seven
starts with no active boards or grants. These are different workloads
and timings do not measure relay overhead.

The quorum records an operator assertion. It does not establish that a
physical writer is excluded. Independent fencing must remain in force.
The test covers loss between commit and client observation in the local
lab. It does not establish physical partitions, persistent node failure,
VideoCore execution, native seL4 authority or DMA isolation.

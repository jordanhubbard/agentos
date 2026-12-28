# Losing an x86 worker mid-tile on a mixed Linux fleet

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Acceptance criteria](criteria.txt) · [Tools and base revision](versions.txt)

## Run

Use the [mixed Vulkan setup](../cm5-fleet-vulkan/#run) including the
worker fleet prerequisites. Use a private lab directory for each run.
The live tests require KVM and kill a QEMU child launched by the test.

```sh
export CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"
for target in qualification-cm5-fleet-cut qualification-cm5-fleet-cpu-cut
do
    timeout -k 10 350 taskset -c 0-23 make GUEST_OS=none "$target" CM5_LAB="$(mktemp -d)" || exit 1
done
make GUEST_OS=none qualification-cm5-fleet-cut-replay
```

Three ARM virt TCG guests take slots 0, 3 and 4. Three x86 KVM guests
take 1, 2 and 5. Each has four vCPUs and 1 GiB. The coordinator, relays,
six VMs and three etcd voters share one host. Each worker consumes its
own mTLS-scoped start grant. All six acknowledge signed policy revision
17 before each executed map.

The test worker at slot 2 corrupts a word, sends half the payload and
stops. The harness waits for its serial marker and the coordinator's
partial message at 23 completed tiles. It kills that VM by process
handle and checks SIGKILL. ARM slot 0 retries once. The coordinator
credits 24 tiles including zero for slot 2 on the interrupted map.

| Verified run | Discard including header | Result | Kill to observed shutdown |
| --- | ---: | --- | ---: |
| [Software Vulkan](verified-qualification-cm5-fleet-cut.gz) | 16,404 bytes | CPU and compute each matched 196,608 pixels, 44,979 capped | 617 ms |
| [CPU stencil](verified-qualification-cm5-fleet-cpu-cut.gz) | 2,752 bytes | Step 5 verified 32,771 points, sum 4,045,088. Step 6 denied | 1,739 ms |

These single observations include retry and waiting for the coordinator
and surviving guests to exit. They do not measure application downtime.
Each run then boots the same slot 2 initramfs again. The seventh boot ID
is distinct. The spent grant blocks startup before any job connection
bytes or probe. The quorum records and revisions remain unchanged.

## Failure and correction

The [first CPU run](before-qualification-cm5-fleet-cpu-cut.gz) failed
with Make status 2. [ARM 0](cpu-before-arm0.log.gz) applied policy for
step six before the coordinator encountered missing slot 2. Surviving
guests waited past the harness deadline. After verifying the signed list,
the coordinator now checks the full roster before sending any of it.
A known gap triggers nonblocking TLS shutdown and exit 2. The CPU test
requires all five survivors to report stream loss after step five. A
disconnect during transmission can still cause partial delivery.

## Evidence and limits

Read logs with `gzip -dc`. The verified and cpu-verified prefixes identify
post-fix serial logs and binary hashes. Pilot, final, repeat and pre-host
captures precede the roster fix. Each Make run has a matching .rc file.
The post runs repeat the worker race, healthy CPU and Vulkan jobs, CPU
interruption, membership, revocation and dispatch replays. The verified
missing-driver run tests initial denial. CI replays the Vulkan interruption
and rejects nine altered records. The host log covers formatting, policy,
`make test-host` and `cargo test --locked --offline -p xtask`.

Retry can execute a pure tile twice. A spent grant cannot stop a live
partitioned worker. Fence it independently before issuing new authority.
This experiment provides no VM migration, physical network or VideoCore
measurements, seL4 enforcement or DMA isolation.

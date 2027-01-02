# One ordered map across six CM5 workers

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Public API](pool.h) · [Example](check.c) · [Scheduling and failure tests](../../docs/qualification/dec25/cm5-scheduler/)
· [Independent worker tests](../../docs/qualification/dec25/cm5-network/)

The application supplies a pure transform and a single entry point. Only
the coordinator calls pool_main. The runtime distributes work and returns
results in input order. No worker address, rank, Vulkan device or MPI call
appears in application code.

    pool_map(CPU_ONLY, input, output, count);
    pool_map(CPU_THEN_COMPUTE, NULL, output, count);

NULL input generates work locally from the global index with zero input
value. The second form runs the CPU transform followed by a local compute
dispatch before gathering. The intermediate array stays on the worker.

MPI rank zero requires a regular local shader file. A FIFO, directory or
final symlink aborts the group before broadcasting shader bytes. Run
`make test-cm5-mpi-input` with the same MPI setup to check all three.

The example shader reads and writes a storage buffer at set 0 binding 0,
one unsigned 32-bit word per invocation, local size one. Input and output
are disjoint. One call takes 24 to 393210 words. A pure callback must use
only its arguments and immutable code or data available on every worker.

The hosted MPI and TLS coordinators reject [overlapping virtual address
ranges](../../docs/qualification/dec26/cm5-buffers/) before broadcasting
a map or restoring any tile. Adjacent slices of one allocation are valid.
The caller must still provide valid arrays and avoid distinct mappings of
the same storage. Run `make test-cm5-buffer-ranges` for the length sweep
and `make test-cm5-buffers` for the six-worker TLS restart scenarios.
The MPI cases run in `make qualification-cm5-pool`.

## Verifying work before publication

Hosted applications must now define pool_verify alongside pool_transform.
This is a source compatibility change. Rebuild the coordinator and workers
and refresh local executable pins. Use a new checkpoint directory. The
wire layout and pool_map call are unchanged.

The coordinator passes the stage, original map input or NULL, global
offset, borrowed candidate tile and tile length to pool_verify. Compare
tile[j] to the expected result for offset + j. Return nonzero only if
the entire range is acceptable. Keep this check deterministic, bounded
and independent of worker identity. The scheduler calls it synchronously,
potentially out of order, including on restart. Its cost is part of the
coordinator workload. A verifier that accepts everything provides no
protection against incorrect computation.

The TLS coordinator checks matched replies before staging a tile, saving
a checkpoint or crediting a worker. It keeps the whole map private until
the [publication check](../../docs/qualification/dec28/cm5-publication/).
After the last tile it checks its own certificate, every contributing
worker's chain and the configured signed list policy. A disconnected
worker that supplied an accepted tile still counts. A worker whose only
tile failed can be replaced by an authorized retry. If any tile came
from a checkpoint the check covers all six workers, since stored tiles
do not record who produced them. Reserve four bytes per output word
(up to 1,572,840 bytes) for the coordinator's staging array.

Policy denial before publication terminates the job without copying
the staged map into the caller array. The final copy is synchronous.
It cannot protect concurrent readers, survive process loss atomically
or recall output after a later policy change. Prior verified tiles may
remain on disk.

MPI rank zero also reserves four bytes per output word. It receives
remote results and snapshots local child results into private storage,
checks those bytes and copies the whole map only after all tiles pass.
The same final-copy limitations apply. MPI assumes a trusted group and
does not provide the TLS membership checks. The examples retain
whole-map checks to catch assembly errors. See the
[corruption experiments](../../docs/qualification/dec26/cm5-verify/).

## Architectural boundary

[ElixirSSI hosted tests and scheduling comparison](../../docs/qualification/dec26/cm5-elixirssi/)
cover ordered output, peer loss, service recovery and CPU accounting.


[ElixirSSI's scheduler](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/sched.ex)
maps a collection while hiding placement, reevaluating membership and
limiting outstanding items per node. It can retry failed work. Its
[Mandelbrot example](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/demo/mandelbrot.ex)
illustrates why irregular tiles benefit from dynamic scheduling.
The C runtime places tiles on available workers within six logical slots.
It does not embed BEAM, provide
ElixirSSI filesystem or process services, or move running threads.

## Scheduling and failures

The [shared scheduler](queue.h) partitions each map into 6 to 24 contiguous
tiles with at least four elements each. Every supervisor starts with
one tile. The next available supervisor receives another until the
queue empties. Only one tile can be outstanding per supervisor.
The [MPI coordinator](pool.c) also runs tiles while polling remote completions.
It checks the sending rank, map sequence, offset, length, attempt
and received word count before accepting remote work. Completion order
does not change array order.

Each [compute process](compute.c) maps a fresh anonymous file containing
the tile and executes the trusted callback with four OpenMP threads.
A signaled process loses its output. The supervisor that ran it sits
out the rest of the map. The coordinator requeues the same range once
from original input. The application must preserve that input until
return. No worker may rely on previous process state or external side
effects. A rejected computation, stale receipt, exhausted retry or
unavailable pool aborts the job. Discard partial results.

The hosted Linux supervisor requires pidfd_open and pidfd_send_signal
in the build environment and running kernel. Each disposable child gets
at most 15 seconds measured with CLOCK_MONOTONIC immediately before fork.
This includes handle acquisition and applies to the admission probe.
For TLS tiles the remaining local command budget can shorten this limit.
The 20-second child alarm cannot terminate a stopped process until it runs.
The Vulkan fence wait has a ten-second limit. The supervisor can
terminate the host process sooner if its deadline expires.

The supervisor polls the handle for exit. On expiry it sends SIGKILL
through that handle and waits up to two more seconds to observe exit.
Retry requires a successful wait. A confirmed kill reports 137. A
successful exit first observed after expiry reports 256 with no data.
Both consume the same single retry allowance for pure work. An expired
probe cannot admit a worker. Missing handles, unconfirmed exits and
late errors still fail the supervisor closed. See the
[stopped-child tests](../../docs/qualification/dec26/cm5-watch/) and
[late completion tests](../../docs/qualification/dec26/cm5-late/).

A [local completion flag](../../docs/qualification/dec29/cm5-completion/)
is required even when the process exits zero. Each fresh work page starts
clear. The child publishes the flag after the last check. A timely zero
exit without it fails readiness or returns status 1 without result data.
This detects premature exits in trusted code. It cannot authenticate a
child with write access to the page. Rebuild the supervisor and tile as
one executable and refresh executable pins. The wire format is unchanged.

[Compute streams](../../docs/qualification/dec31/cm5-streams/) on hosted
Linux use a fresh open of /dev/null for stdin and stdout on every probe
and tile. Supply a trusted /dev with the Linux null character device
(1,3). Leave stderr on a dedicated diagnostic sink. A child can still
write to that sink, so merging stderr into the supervisor's results
or giving it a duplex control connection defeats stream separation.
Use the work page for results. This limits accidental descriptor
inheritance within a trusted job. It does not sandbox hostile callbacks
or prevent access through the environment, procfs or other OS resources.
Run `make GUEST_OS=none test-cm5-streams` on the pool host.

The [tile request check](../../docs/qualification/dec31/cm5-tile-receipts/)
also compares the returned metadata, device identity and active shader
bytes with a private pre-fork copy. Each outstanding ordinary tile holds
the header through the device field plus up to 64 KiB of shader bytes.
A changed request with a successful completion returns status 1 without
results. A pending nonblocking poll keeps the copy until reap. Probe
device information remains an output and uses its separate admission
check. Run `make test-cm5-probe-mpi` and `make test-cm5-requests` for
the MPI and TLS cases. The shared data doubles as input and output,
so the coordinator must still verify answers against the original input.
A hostile child could restore changed metadata before inspection.

The completion word is unsigned. Only zero carries data. A computation
rejection is fatal. Both transports accept 129 through 255 for signals
and 256 for late success. Update coordinators before workers and refresh
the executable pins together. Older TLS coordinators reject 256. Drain
active jobs first and keep matched binaries with the old pins for rollback.

On a [terminal compute rejection](../../docs/qualification/dec28/cm5-terminal-rejection/)
the TLS worker sends status 1 without data and exits even if another
assignment arrives. The coordinator aborts the map and attempts one
nonblocking TLS close notification to each remaining peer. Discard
unpublished output. Check the device and driver locally, then use a new
authorized start and readiness probe. A transient link failure can hide
the status from the coordinator. Normal loss and retry policy still
applies to a missing receipt. Never infer remote shutdown from a send.

The budget applies to observed completion. Scheduling delays can cause
a completed child to miss it. Enforcement requires a running supervisor.
It cannot bound a stuck spawn, MPI transport or an uninterruptible driver
operation. The outer test timeout still covers the MPI job. The network
coordinator has its own independent 30-second tile deadline.

The MPI backend handles compute process failures while all supervisors
are alive. Loss of an MPI rank or coordinator still requires job restart.
The shared file and child process are trusted. Neither provides sandbox
isolation. Pure transforms may run twice. A clean exit alone cannot
detect a wrong answer, so the example checks each output independently.

Six [CM5s](https://www.raspberrypi.com/products/compute-module-5/) offer
24 Cortex-A76 cores and six local graphics engines. The intended interface
offers one service. Each module owns its RAM and an independent device.
The [Mesa V3DV path](https://docs.mesa3d.org/drivers/v3d.html) needs the
Linux DRM stack. This is an optional Linux qualification tool, outside
native agentOS. Trust all ranks, the operator-provided SPIR-V module,
MPI transport and the network. MPI membership is not authentication.
No tenant-supplied code, device passthrough or untrusted peers.
No changes to seL4, guest images, capability distribution or device TCB.

On Gigabit Ethernet each 1,000,000-byte transfer on one link takes at
least 8 ms before overhead. Prefer large independent tiles, generate
inputs locally where possible and return only needed results. The root
link and slowest tile can limit throughput. Each tile recreates Vulkan
objects. This is a correctness test. RAM size remains undecided. Choose
from the largest per-node working set including replicated inputs, OS
and driver memory, local scratch, output and coordinator headroom.

## Local Linux validation

Install GCC with OpenMP, MPICH and development headers, Vulkan loader and
headers, Mesa software Vulkan and SPIRV-Tools. MPICH supplies the Hydra
launcher. The Linux worker needs procfs, memfd with file sealing, pidfds, close_range
and glibc with _Fork. On the tested x86-64 Ubuntu host run

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-pool

Run `make test-cm5-page-size` for the [shared page regression](../../docs/qualification/dec30/cm5-page-size/).
Both hosted backends lock the length and seal set before launching a
probe or tile. The consumer checks those seals before mapping. Missing
support aborts launch. A writer can still change mapped data. Trust the
local compute executable and verify each result before publication.
Rebuild the supervisor and compute binary together and update executable
pins. The native seL4 tile protocol is unchanged.

The loader manifest location varies by distribution. Use the local
llvmpipe manifest. The software test accepts only Mesa llvmpipe on a CPU
device. Inspect pass.jsonl and the per-scenario logs under
_build/tmp/cm5-pool. The tests require six MPI ranks, four participating
OpenMP threads per rank, ordered CPU results, two forms of CPU plus
compute, an uneven partition, and minimum and maximum inputs. Jobs run
under a timeout. Missing ranks, co-located hardware ranks and a corrupted
output must fail. A separate check-inject executable delays or kills
compute children and corrupts a completion header. A timeout is never
a passing denial. Keep fault injection out of hardware measurements.

Run `make test-cm5-mpi-output` to isolate the
[publication test](../../docs/qualification/dec28/cm5-mpi-output/).
It uses a shared output file so the harness can check the complete
array after MPI aborts. Each CPU and software Vulkan pair includes
successful publication and a verifier rejecting the final tile.

## Independent workers over mutual TLS

The [network backend](network.c) runs the same public API and trusted
transform without MPI. Six supervisors connect to a coordinator that can
share one of the machines. Each supervisor has its own process lifetime.
Supply the local SPIR-V module as a regular file on both roles. A final
symlink, directory or FIFO fails startup. Use `-` for CPU-only work.
No commands, paths or shader binaries arrive from the network. By default, peers
need the same executable and shader bytes. A dedicated private CA signs
one coordinator certificate and six unique worker certificates. Each
process gets only its own key.pem, cert.pem and the public ca.pem. Use
DNS subject alternative names coordinator.cm5 and worker-0.cm5 through
worker-5.cm5. Use exactly one DNS SAN per non-CA leaf, with no other
SANs. Use a different key per role. The tested profile uses Ed25519
throughout. A key comparison must return unequal in OpenSSL. Unsupported
comparisons, including some mixed key types, fail admission. Restrict key
permissions to the owning service account.

Use regular files for all three credentials. Both roles reject a final
symlink, directory or FIFO before socket setup. OpenSSL reads each
checked file through Linux `/proc/self/fd`. Keep that mount available,
protect the parent directories and replace the set between jobs. Opening
each file separately provides no atomic snapshot of the whole set.

Both roles run unattended. Provision a service-private, unencrypted PEM
key in protected storage. Encrypted PEM keys are unsupported, including
keys encrypted with an empty passphrase. There is no terminal password
fallback. Run `make GUEST_OS=none test-cm5-key-prompt` with util-linux
`script` installed to check both roles under a silent pseudoterminal.

The first successful welcome fixes that slot's SHA-256 leaf fingerprint
for this coordinator process. Even after disconnect, a different slot
cannot reuse its key. A new certificate for the original key also fails
rejoin. Renew or rotate credentials between jobs. The default profile
checks expiration at work boundaries. To withdraw a certificate early
use the signed list profile below or stop the job and replace its keys.
See [membership and recovery tests](../../docs/qualification/dec26/cm5-members/)
and run `make test-cm5-members` with the same driver settings as below.

For the loopback tests install OpenSSL 3 headers, libraries and CLI in
addition to the compiler and graphics dependencies above. Run

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json make qualification-cm5-network

The Make target generates disposable test certificates. For an isolated
Linux hardware lab build with make build-cm5-network. From the build
directory on the coordinator and then each worker use these templates.
Set ADDRESS to the coordinator IPv4 address, PORT to a dedicated port,
KEYDIR to that process's credential directory and SLOT to 0 through 5.
Use only the ordinary pool-net binary and trusted inputs.

    ./pool-net coordinator "$ADDRESS" "$PORT" "$KEYDIR" v3dv affine.spv
    ./pool-net worker "$ADDRESS" "$PORT" "$KEYDIR" v3dv affine.spv "$SLOT"

Start all six workers within 30 seconds. A worker that loses its
connection exits. Restart it with the same slot and credential. Before
each subsequent map the coordinator waits up to 1.5 seconds for missing
slots. Five connected workers suffice after startup. The admission
check requires TLS 1.3 and a matching certificate identity, profile and
worker slot. A duplicate live slot is rejected. Replacement opens a
fresh connection. The limit of one lost supervisor is an availability
policy for pure maps, not a quorum or storage ownership mechanism.

During admission the coordinator watches accepted TCP connections for
shutdown, errors and unsolicited application data. A hello or reply may
span TLS records. Its last record must end at the message boundary.
Extra plaintext in that record rejects the hello before pinning or
stops the job before accepting the reply, including a retry status.
At admission and map boundaries, readable application data from an
idle worker releases the slot and preserves the existing credential pin.
These checks cannot detect bytes still in flight. See the
[framing tests](../../docs/qualification/dec26/cm5-input/).

Workers enforce the same rule on the welcome, policy list, tile and
finish commands. Send exactly one command at a time. The header and
payload may share a record or span several. Extra plaintext in the
last record terminates the worker before it applies the list, starts
the tile or forwards the finish. A command in a later record is
outside this check. See the [worker tests](../../docs/qualification/dec28/cm5-request-frame/).

A disconnected worker releases its slot before
pending replacements are checked. Replacements must authenticate within
the original window. The coordinator also checks for disconnects at each
map boundary. A silent partition or a crash just after the check can
still reach the tile timeout and retry path. See the
[early worker loss tests](../../docs/qualification/dec26/cm5-idle/).

The coordinator polls the listener and up to 12 incomplete connections
together during each admission window. Each candidate has a private
112-byte greeting and TLS state. Its three-second deadline starts at
accept and ends earlier if the window closes. A partial greeting does
not reserve a slot. The coordinator checks identity and availability
again on a welcome write retry. The first completed admission owns the
slot. Remaining pending connections close when all slots fill or time
expires. A full pending table causes immediate refusal of newly accepted
sockets. Keep the listener on an isolated network. Sustained connection
pressure can still deny admission.

Each window logs up to 12 individual rejection reasons. Where needed
one summary reports rejected candidates, excess connections refused
at capacity and incomplete connections closed at window end. See
[stalled admission and replacement tests](../../docs/qualification/dec26/cm5-join/).

The protocol uses little-endian 32-bit words. A tile carries a map
sequence, offset, count, attempt, stage and input flag. The reply repeats
the first four fields followed by status and, on success, the output.
Each worker checks the header before reading a payload. One map on one
connection permits up to 24 disjoint ranges in any order, with a fixed
stage and input flag. Changing the attempt cannot authorize overlap.
Map numbers may jump forward after a restore. Only six zero words
terminate the stream cleanly. A violation closes that connection.
The native gateway additionally limits input to six CPU stencil maps,
96 words per request and 2303 points. These checks do not survive a
reconnect or coordinate ownership across workers. Retries still need
pure operations. See [request tests](../../docs/qualification/dec26/cm5-ranges/).

Only a complete matched reply reaches the application array. A broken
connection or 30-second tile timeout discards the partial buffer and
permits one retry from the original input on another supervisor. Frames
are bounded. Each coordinator request has a three-second send deadline
inside its tile deadline. The coordinator polls sends and replies together
so a worker that stops reading cannot hold up the other sockets. Keep
input unchanged until return. Synchronous checkpoint I/O can still stall
all connections. See the [send stall tests](../../docs/qualification/dec26/cm5-transmit/).

The coordinator charges policy reads and verification to the original
monotonic deadline. It checks before each write and on observing send
completion. A complete result must still be timely after the application
verifier and policy checks, before copying or checkpointing it. Missing
this deadline loses the connection and consumes the same single retry
as a partial response. The worker separately checks its local 30-second
budget from the first plaintext command byte read through tile response,
including a check before launching computation. Splitting the header
or payload across records consumes the same budget. The hosted TLS
worker limits the compute child to the earlier of that deadline and
15 seconds from the pre-fork check. The child checks again before exec.
On timeout the supervisor uses its pidfd to request termination and
allows two seconds to observe exit. Scheduling and kernel delays can
extend cleanup. The MPI path and readiness probes retain the separate
15-second watchdog. See the [stopped tile trials](../../docs/qualification/dec28/cm5-execution-clock/).
Policy transfers and finish admission also count header time. The clocks and start
points are independent. Run `make GUEST_OS=none test-cm5-requests`
for the [partial command tests](../../docs/qualification/dec28/cm5-command-clock/).
These checks cannot interrupt a blocked callback, undo a send or cancel
a device submission. A checkpoint can finish after acceptance.
Run `make test-cm5-deadlines` for the
[stopped process tests](../../docs/qualification/dec26/cm5-deadlines/).

[Workers recheck credentials and policy on finish](../../docs/qualification/dec28/cm5-finish/)
before a gateway can send the board its end command. Protocol versions
1 through 3 do not await a finish acknowledgement. A verified result cannot
establish that a board shut down. Check worker exits and board logs
independently, and fence an unconfirmed board before reuse.

Workers exit after 120 seconds without a first command byte. Optional local checkpoints support manual
restart. A partition can leave the old computation running. Use only
pure tasks, never writes to shared external resources.

Keep clocks synchronized and provision certificates for the full job
including recovery. At admission and work boundaries the Linux TLS
process checks the dates of its own leaf and OpenSSL's verified peer
chain. With signed lists, the session checks those dates again after
the entire policy refresh. A local certificate can expire while the
supervisor persists a revision or validates its peer. Run
`make test-cm5-expiry` for the [mid-refresh expiry test](../../docs/qualification/dec28/cm5-policy-expiry/).
An invalid date during dispatch or result acceptance stops
the coordinator. Discard partial output. A worker that discovers expiry
before running a tile or sending its reply exits. Its lost connection
uses the ordinary pure-task retry budget. Already submitted work can
continue. If a credential is compromised, stop all participants,
isolate the old keys and start a fresh job with a new CA and directory.
See [expiry tests](../../docs/qualification/dec26/cm5-expiry/).

The peer's executable digest and boot ID are self-reported. They catch
configuration mistakes among trusted peers. Retain independent evidence
of board identity and device access. Credential rotation requires a new
job. The test CA, private keys and privileged management access must
stay outside guest and tenant environments.

### Withdrawing certificates from running jobs

To enable signed revocation lists set `CM5_CRL` in the launch environment
on **every** Linux participant before starting a new job. Use the local
path to a single DER file on a trusted local filesystem. For example,

    export CM5_CRL=/run/agentos/job42/current.der

Use a dedicated CA that signs all seven leaves directly. Have the CA
operator issue full lists including every outstanding revocation. Each
must carry a positive, strictly increasing 64-bit CRL number, a current
validity interval with nextUpdate, and no delta or issuing distribution
point extension. Keep the file within 65,536 bytes. Protect the parent
directory from workloads and keep the CA private key off compute hosts.
The following example assumes a signed PEM list has already arrived
through the management environment and the destination directory exists.
Run on each participant with the correct KEYDIR and CM5_CRL.

    (
        set -eu
        tmp=$(mktemp "${CM5_CRL}.XXXXXXXX")
        trap 'rm -f -- "$tmp"' EXIT
        openssl crl -in job42.crl.pem -outform DER -out "$tmp"
        openssl crl -inform DER -in "$tmp" -CAfile "$KEYDIR/ca.pem" -verify -noout -crlnumber -nextupdate
        chmod 0644 "$tmp"
        mv -fT -- "$tmp" "$CM5_CRL"
    )

Set read permissions appropriate to the management group and service.
The command assumes a private directory. Never truncate a live list in
place. Refresh it before expiry. Version 2 uses external delivery. A host
that has not received an update may continue using an older valid list.
Stop and isolate unreachable hosts before relying on cluster-wide withdrawal.
Roll out supporting binaries before enabling this profile. Workers and
coordinator use version 2 in their hello and welcome. Mixed profiles fail.
The default version 1 remains available with CM5_CRL unset.

With synchronized policy, the coordinator checks contributors before
publication and the roster again before distributing the next list.
If it sees a withdrawal at the first check it withholds that map. A
withdrawal at the second check leaves the earlier result visible and
prevents the next dispatch. Checkpoint tiles may exist in either case.
Preserve the advanced policy record and verify the status of each
worker before granting another start. See the [mixed guest tests](../../docs/qualification/dec28/cm5-withdraw-publication/).

The coordinator checks policy again between verifying a tile and
crediting it. A withdrawal observed there ends the session and excludes
that tile from the checkpoint. Other slots may already have saved
results. [Run the CPU and Vulkan acceptance tests](../../docs/qualification/dec29/cm5-withdraw-acceptance/)
to exercise this boundary. A policy interruption during finish can
leave some workers finished and others disconnected. Account for each
worker before retrying. Keep the previous checkpoint and check the
latest signed list before authorizing a resume.

### Optional finish confirmation

To [collect finish acknowledgements](../../docs/qualification/dec28/cm5-confirm/),
enable map-boundary distribution below and set `CM5_FINISH_ACK=1`
on **every** participant before starting a fresh job. This selects
wire version 4. Mixed versions fail admission. Rebuild and re-pin
participants together. Use fresh checkpoint directories. The roster
names are `members.crl.v4`, `members.external.v4` and `members.quorum.v4`
for local, external and quorum profiles respectively. Prior job
directories retain their original protocol. To roll back, unset the
option everywhere and restore the corresponding binaries and job state.
Never rename a roster to convert it.

The final JSON preserves computation `status` and adds two integer
bit masks. Bit 0 represents slot zero. A value of 63 for
`finish_confirmed` means all six workers acknowledged the final request.
`finish_unconfirmed` identifies every remaining slot. After successful
computation any missing confirmation yields process exit 3. An earlier
failure can exit without a report. Treat missing evidence as unknown.
Keep verified output separate from the decision to reuse a worker.

The coordinator allows 30 seconds total for final exchanges, including
credential refresh. It cannot preempt a blocked local policy read.
Hosted workers acknowledge after leaving the tile loop. A signed Ethernet
gateway waits for its board's signed END or parked RETIRED reply.
The gateway refreshes the TLS caller's authorization after a blocking
denial before issuing the next finish command. Run
`make GUEST_OS=none qualification-cm5-retire-withdraw CM5_LAB="$(mktemp -d)"`
to revoke the coordinator locally between denial and retirement on slot
zero. [Replay and evidence](../../docs/qualification/dec28/cm5-retire-policy/)
include the pre-fix failure and the signed link captures.
An older parked board cannot confirm retirement. A lost reply may
follow a successful end.
Do not infer power state, erasure, or fencing from an acknowledgement.

The [terminal command tests](../../docs/qualification/dec29/cm5-terminal/)
pause the gateway after signing END or RETIRE and after END succeeds.
The final policy check before the board write and the one before the TLS
reply can produce the same missing confirmation with different board
states. Reap or fence the old board before replacement. Rebuild and
reissue binary pins for a new job when upgrading. Keep the original
binaries for existing checkpoint profiles.

```sh
make GUEST_OS=none qualification-cm5-terminal CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-retire-signed CM5_LAB="$(mktemp -d)"
make GUEST_OS=none qualification-cm5-terminal-replay
```

### Optional map-boundary distribution

Set `CM5_CRL_SYNC=1` **and** `CM5_CRL` on the coordinator and every
worker to select protocol version 3 with finish confirmation unset.
Rebuild and re-pin all executables
and start a new job. Provision a trusted local list on each participant
before startup. Keep every local list current and unexpired. The worker
never overwrites that file. Use the update procedure above on the
coordinator to publish a new issuer-signed list for the next map.

Before checkpoint restore or assignment, the coordinator sends one
snapshot over each existing TLS connection. All six must acknowledge
within a shared 30-second transfer deadline. An absent slot, mismatched
acknowledgement or changed coordinator revision during the exchange
aborts the job. A lost connection during work can still use the ordinary
pure-tile retry. All slots are required again at the next map boundary.
File operations and X.509 verification can block beyond a network deadline.

Workers verify both the operator's file and the delivered list at work
boundaries. Either may deny access. The delivered revision must cover
the local revision and cannot go backwards within a process. Equal
numbers require equal SHA-256 digests. A newer local file can therefore
interrupt work until the coordinator catches up. Refresh stale hosts
out of band before restarting. A denied or offline peer might never
receive the list. An acknowledgement from a compromised worker cannot
prove it enforced policy. Use external fencing where necessary.

Run `make -j6 qualification-cm5-six-sync` with the six-VMM prerequisites
and a fresh private CM5_LAB. Use `make GUEST_OS=none qualification-cm5-six-sync-replay`
to verify the [captured pair](../../docs/qualification/dec26/cm5-sync/).

### Preserve worker policy across restarts

By default a restarted worker forgets the delivered list. For a version
3 worker on persistent Linux storage, give its supervisor a dedicated
directory per identity and issuer under a trusted parent. Require local
locking, atomic rename and file and directory fsync. For **first enrollment
only**, with the worker stopped and CM5_CRL already set to an independently
verified current full DER list, run as the supervisor account.

    export CM5_CRL_SYNC=1
    export CM5_CRL_STATE=/var/lib/agentos/worker-0/policy
    mkdir -m 700 -- "$CM5_CRL_STATE" &&
      install -m 600 -- "$CM5_CRL" "$CM5_CRL_STATE/local.der" &&
      install -m 600 -- "$CM5_CRL" "$CM5_CRL_STATE/received.der" &&
      sync -f "$CM5_CRL_STATE"

Require all steps to succeed. Keep the three variables in the worker
service configuration. Scope these variables to each process.
The coordinator uses CM5_CRL_STATE for its own checkpoint revision
directory when configured with CM5_CHECKPOINT and CM5_CHECKPOINT_JOB.
Give it a separate directory from every worker. Workers refuse
coordinator checkpoint and permit settings.
Keep CM5_CRL outside this directory and update it independently. Never
share or link the copies. The supervisor locks the directory for its
lifetime, verifies both signed snapshots on startup and reports their
restored numbers before checking the current operator file. Each advance
is staged as policy.pending, synced, renamed and synced before proceeding.
Authenticated withdrawals are recorded even when they deny execution.

Before restoring state, each persistent supervisor binds a Linux abstract
Unix socket named with the SHA-256 fingerprint of its leaf certificate.
Two such supervisors in the same network namespace cannot use the same
certificate concurrently, even with separate directories and coordinators.
The socket never listens. Suspension retains the claim. Closing the last
descriptor releases it. On `worker identity already active`, locate the
owner and check for a conflicting socket before attempting a restart.
Use one certificate per worker, upgrade all supervisors and refresh binary
pins together. Volatile workers, older binaries, other network namespaces
and other hosts do not participate in this local check. Fence the old
owner and reconcile state before relocating or rotating credentials.
An old directory remains stale even after the claim is released.
See the [duplicate and restart test](../../docs/qualification/dec28/cm5-worker-claim/).

On a storage error, pending file, stale snapshot or mismatch, stop the
service and preserve the directory. Check lock ownership and clock,
reconcile both revisions and any partial publication with the issuer's
authoritative history, and provision a fresh private directory with a
current signed list covering every advance. Refresh the operator file
and coordinator to match before restarting. Keep the worker offline
if freshness is uncertain or its identity was withdrawn. A local list
ahead of received policy can require this recovery even on a clean boot.
Never simply delete a pending file or disable persistence to regain access.
See the [restart tests](../../docs/qualification/dec26/cm5-state/).

For an [Arm cold boot exercise](../../docs/qualification/dec26/cm5-arm-disk/),
run `make -j6 qualification-cm5-six-disk` with the six-VMM prerequisites,
e2fsprogs and a fresh private CM5_LAB. This creates six disposable 16 MiB
disk files, boots each worker three times and checks policy after each
shutdown. Only the six-disk guest init mounts /dev/vda for policy.
Use `make GUEST_OS=none qualification-cm5-six-disk-replay` to check
archived evidence without launching guests.

### Credential lifetime

Each process checks its own leaf at startup. Peers check both leaves at
admission and at work boundaries including retries of blocked TLS writes,
tile execution, result receipt and acceptance. Invalid policy can stop the
job. A rejected worker can lose its tile to the existing retry path.
Credential checks cannot undo already issued requests. A copied key
remains usable until the corresponding certificate is denied or expires.
A checkpointed coordinator preserves the highest accepted list
number and digest across restarts. This includes an authenticated list
that [revokes the coordinator itself](../../docs/qualification/dec26/cm5-local-revoke/).
On startup it locks an existing matching job to record that denial
before exiting. A busy lock, damaged directory or failed write can
prevent persistence. Never rely on a failed startup to distribute policy.
Restore the latest signed list on
every participant before restart. Run `make test-cm5-revoke` for the
[loopback tests](../../docs/qualification/dec26/cm5-revoke/).

## Physical validation remains open

On six dedicated Linux CM5s verify board identity, thermal stability,
driver version and GPU access locally. Build the same revision on each
using make build-cm5-pool and stage the executable at the same path.
With a trusted isolated MPI fabric and one address per line in hosts,
run from a directory containing the staged binaries and shader

    timeout -k 5 120 mpiexec.hydra -f hosts -ppn 1 -n 6 ./check v3dv affine.spv

The runtime requires one rank per MPI shared-memory domain in this mode
and selects only Mesa V3DV integrated GPUs. That check alone cannot
attest a physical board. Retain per-node evidence, CPU and GPU utilization,
link traffic, wall time and equivalent one-board results. Failure aborts
the job. Discard partial output. Before agentOS admission require
authenticated membership, fenced job ownership, per-tenant reservations,
DMA containment and authorized local GPU service access. The current
two-slot capacity store must not be relabeled as a six-node scheduler.

## Comparing CPU and Vulkan on one field

The [Mandelbrot application](mandelbrot.c) uses the same pool interface
for two evaluations of a 512 by 384 grid. In the CPU map, each worker
derives coordinates from global indices. In the compute map, a nonzero
input selects index forwarding and the [shader](mandelbrot.spvasm)
evaluates the recurrence. Both return one iteration count per point.
The coordinator checks both arrays against its own sequential evaluation.
No image or display is required.

The network qualification command above runs both evaluations and a
negative control. To run this example with the manual commands, replace
pool-net with pool-field and affine.spv with mandelbrot.spv on every
participant. The execution profile still has to match on every peer.
See the [software results](../../docs/qualification/dec25/cm5-field/).

## Worker admission

Run one trusted Linux network namespace per board for v3dv. Before
probing, each MPI or TLS worker [claims that namespace](../../docs/qualification/dec26/cm5-claim/)
with an abstract Unix stream socket named `@agentos.cm5.compute`
(`@` denotes the leading zero byte). It never listens or carries data.
CPU-only v3dv jobs use the same claim. Keep provisioning and worker
versions consistent across coordinators. Decommission older workers
before relying on exclusion. Software workers do not participate.

The [claim checks](../../docs/qualification/dec29/cm5-claim-owner/)
require Linux SO_COOKIE support. Each hardware readiness attempt and
tile launch checks the supervisor PID and original socket cookie.
An inherited or replaced descriptor can no longer authorize a forked
supervisor or a second launch. A failed probe or software reprobe
invalidates hardware dispatch even for CPU-only tiles. If the socket
is lost, stop the affected supervisor and its descendants before
starting a new worker. A fresh successful hardware probe is required.

The [exec check](../../docs/qualification/dec31/cm5-exec-claim/) carries
the supervisor socket cookie in the private work page. Hardware workers
verify descriptor 4 on entry, before Vulkan dispatch and before reporting
completion. The supervisor also checks the page cookie after exit.
This detects persistent descriptor substitution in cooperating workers.
The page is writable and the cookie is an identifier. A hostile callback
can forge state or restore a socket between checks. The private layout
changed, so rebuild workers and refresh pins before deployment.
The same-boot target now includes test-cm5-affinity.

A [completion check](../../docs/qualification/dec31/cm5-collect/)
also verifies the hardware socket at reap, including for readiness.
Drain or discard all hardware and compute tiles before probing again.
Each readiness attempt supersedes their private launch generation,
even when an identical probe succeeds or the new request is invalid.
An old completed tile then returns status 1. Discard its output.
Do not interpret rejection as cancellation of work already submitted.
Software CPU-only tiles need no prior probe. The supervisor must
serialize calls to the launcher and protect its descriptor table.
Rebuild all consumers of worker.h together and refresh executable pins.
Use test-cm5-affinity on a Linux host with at least four allowed CPUs
and GNU ld wrapping support. Use test-cm5-probe-binding for llvmpipe.

The launcher arms [parent-death cleanup](../../docs/qualification/dec26/cm5-supervisor/)
before executing a tile. Use ordinary executables without set-ID bits or
file capabilities. If a child stalls before arming, its inherited claim
can still prevent replacement until it exits.

On `hardware claim unavailable`, check local worker and tile lifetimes
and socket resource limits. A stopped worker still holds its claim.
Only retry after the previous owner and all its children have exited.
There is no stale file to remove. Run the host admission tests separately
from active jobs. This cooperative rule cannot exclude untrusted local
programs, other network namespaces, or software workers from the CPUs
or GPU. A local process can prevent admission by binding first.

Each network worker checks its local resources before connecting, including
on rejoin. MPI ranks combine their readiness with MPI_MIN before rank zero
enters the application. A disposable [child](launch.c) uses the same
[compute path](compute.c) as a tile. Four OpenMP threads must participate.
If a shader was supplied, the driver and device must match the requested
profile, support the maximum tile, allocate and map the storage buffer,
create the provisioned pipeline and run 4-, 5- and 65,535-word dispatches.
These cover the minimum tile, the first uneven partition and the maximum.
Each dispatch starts with fresh input and an exact descriptor range on
the same device. After each fence every active word must match the CPU
reference. All three share the existing admission deadline.
Applications provisioning a shader must link `pool_shader_probe` from
[pool.h](pool.h). For each lane, supply a legal post-CPU input and
return its expected shader output, independent of coordinator state.
The disposable child runs this callback before joining. It skips
`pool_transform` and never receives job data. A dash in the shader
position skips Vulkan for applications using CPU_ONLY exclusively.

The [short-tile tests](../../docs/qualification/dec28/cm5-width/)
reject programs that corrupt only one of the two short lengths.
The [admission tests](../../docs/qualification/dec26/cm5-shader-admission/)
include a shader that passes the vector and fails at a later pixel.
Real tiles repeat resource checks and still need output verification.
The [hosted worker](../../docs/qualification/dec28/cm5-probe-binding/)
retains one private shader copy up to 64 KiB per supervisor. It copies
the requested program before launching the probe, then checks the returned
program, byte count, process identity, mode, stage, probe flag and header
after reap. [A changed work page](../../docs/qualification/dec30/cm5-probe-receipt/)
cannot supply replacement shader bytes for subsequent dispatch. A trusted
child is still required for device reporting and actual execution. Readiness
belongs to that process and mode. Every new probe, including CPU only,
invalidates it. A compute tile must match the admitted shader bytes.
Its disposable child selects a device matching the probed device and
driver UUIDs, vendor, model, driver version and API version before GPU
dispatch. Changes require a fresh start and successful probe. A mismatch
can leave CPU work in a private tile. The supervisor rejects the tile
without publishing it. Rebuild supervisors and children together and
refresh executable pins. Network and MPI message formats are unchanged.

For v3dv, including CPU-only jobs, each OpenMP thread reads its own
Linux CPU affinity. A [bounded search](../../docs/qualification/dec26/cm5-pinning/)
assigns a distinct eligible logical CPU to each thread. All four threads
bind and read back their masks before any transform. They restore their
original masks before Vulkan initialization. Linux can still
time-share cores, throttle a cgroup or change affinity later. No device
or CPU time remains reserved after the probe. Software mode permits
overcommit for emulator tests. A trusted peer can misrepresent its
environment.

On a Linux host with four available logical CPUs run
`make test-cm5-affinity` and `make test-cm5-same-boot`.
Use `make test-cm5-timeouts` with the Vulkan software driver to exercise
worker expiry and replacement.
For the [six-worker CPU admission experiment](../../docs/qualification/dec26/cm5-affinity/)
use `make qualification-cm5-capacity` with the Arm toolchain below.
It selects the hardware policy without a shader. It exercises no GPU.
Run `make qualification-cm5-shutdown` with the same toolchain to check
[post-job panic rejection](../../docs/qualification/dec26/cm5-poweroff/).
The injected guest must fail. Only the outer rejection check should pass.
See [admission tests](../../docs/qualification/dec25/cm5-admission/).

## Recovering a network coordinator

For a deterministic application, create a fresh private local directory
for each job and keep its path with the launch parameters. For example,
on the coordinator with an operator-owned local scratch directory use

    job=$(mktemp -d "$SCRATCH/cm5.XXXXXXXX")
    printf '%s\n' "$job"
    CM5_CHECKPOINT="$job" CM5_CHECKPOINT_JOB=new ./pool-net coordinator "$ADDRESS" "$PORT" "$KEYDIR" software affine.spv

Use the matching worker commands with software and affine.spv. Each
worker still needs its own credentials. Checkpointing defaults to off.
Start with an empty private directory. After all six initial joins the
coordinator publishes `members.v2` (or `members.crl.v2` with CM5_CRL,
`members.crl.v3` with synchronized lists)
before the first map. This 288-byte
file contains a checksum, seven ordered leaf fingerprints and a fresh
32-byte job ID. The coordinator logs checkpoint_job after joining workers.
Record that value with the original submission outside the checkpoint
directory. For recovery, set `job_id` from that trusted record and run

    CM5_CHECKPOINT="$job" CM5_CHECKPOINT_JOB="$job_id" ./pool-net coordinator "$ADDRESS" "$PORT" "$KEYDIR" software affine.spv

For [cold Linux recovery](../../docs/qualification/dec31/cm5-cold/)
set `CM5_CHECKPOINT_SCOPE=job` **on the coordinator only**, on both
commands above. Use this for fresh deterministic jobs under the basic
mutual TLS profile. Require the same binaries and leaf certificates
throughout. Record the selector separately. Stop and fence the old
coordinator and its workers before restoring. The local directory and
network namespace locks cannot exclude another host with a copied
volume. Protect the disk and selector from replacement and rollback.
An unkeyed checksum cannot authenticate storage. If any of those
conditions is uncertain, withhold restart.

This opt-in format uses `members.job.v1` with its own roster checksum
domain. In the saved map profile only, the coordinator boot field holds
the format tag padded with zeros. The random job ID, ordered certificate
fingerprints, executable pins and program digest remain bound. Live
worker boot checks are unchanged. A missing selector, a different format
or a mismatched job ID stops startup. Existing boot-bound jobs cannot
convert in place. CRL, quorum, native gateway and scoped launch profiles
do not support this option.

With the updated coordinator, `new` requires an empty directory and a
64-character lowercase hexadecimal ID requires the matching existing
roster. Missing paths, empty selectors and mismatches stop startup before
listening or updating the stored revocation revision. An unset selector
preserves automatic enrollment or recovery by directory alone in the default format. The
v0.9.0 binary ignores the selector. Use the same updated build throughout
a pinned job. If enrollment was interrupted before you recorded the ID,
keep the directory for investigation and submit the pure job afresh.
The ID is public. It detects accidental substitution of a different job.
It cannot detect rollback within the same job.

All updated checkpoint coordinators, including automatic restarts, also
[claim the job ID](../../docs/qualification/dec26/cm5-job-claim/) in
their Linux network namespace. An abstract Unix stream socket binds the
prefix `@agentos.cm5.job.` (initial NUL) followed by the 32 raw ID bytes.
No process listens on it. A suspended owner retains the claim. If startup
reports `job already active`, check the original coordinator and namespace.
Local processes can reserve names and deny service. Do not bypass a
conflict by switching namespaces or using an old binary. After owner
exit recover only from the authoritative directory with current policy.
Other hosts and namespaces need external fencing. A stale copy can still
start after release and may contain older revocation state. Discard no
evidence and never run non-repeatable side effects during replay.

The coordinator retains the ID on restart. The [job tests](../../docs/qualification/dec26/cm5-job-records/)
exercise cross-job swaps with identical programs and inputs. All records
must be regular files owned by the coordinator user, private to that user
and have one hard link. V1 directories require their original binary. Never
remove it to change the membership of an existing job. A populated
directory without this file is rejected, including legacy checkpoints.
Finish older jobs using their original binaries, certificates and
directories. Roll back using the matching prior set. Upgrades and key
changes require fresh job directories. A failed first enrollment with
no durable roster and no tiles can start over in the empty directory.

By default the signed list profile also requires `crl.v2` on restart. A valid newer
list advances this record. An older list or different bytes at the
same number stop recovery before the listener opens. A leftover
`crl.pending` indicates an interrupted update. Preserve the directory
for diagnosis and start the pure workload in a fresh directory with
current policy. Do not delete records to force a restart.

On coordinator failure stop any surviving workers, restart the coordinator
on the same Linux boot with the same job path and parameters, and start
all six workers again. The application entry point runs again. Keep all
external effects out of the replayed code. Expect repeated progress output.
Use a fresh directory to restart from scratch. Preserve a rejected
directory for diagnosis. Never share one across jobs or tenants.

On a [checkpoint hit](../../docs/qualification/dec26/cm5-restore/) the
coordinator checks the digest and computation of restored tiles in the
same private map buffer. Before scheduling missing tiles and again at
publication it checks the coordinator certificate and all
six admitted worker chains for expiry. With CM5_CRL it also checks all
seven leaves against one signed list. A tile carries no worker identity,
so even a disconnected member remains part of this decision. A failure
stops recovery. Keep the checkpoint for investigation.
Policy changes after this decision cannot recall published results.

The [checkpoint implementation](checkpoint.c) takes an exclusive advisory
directory lock. Each complete reply gets a SHA-256 checksum covering the
coordinator profile (boot ID or job format tag, executable, shader and ordered roster), input,
stage, map sequence, tile range and result. A temporary anonymous inode
is synced, linked without replacement and the directory synced before
retiring the tile. A missing tile runs again. Invalid tiles abort the job.
The filesystem must support O_TMPFILE, hard links and directory fsync.
The coordinator needs procfs. Use a trusted filesystem with space for
four bytes per output word and 32 bytes per tile plus filesystem overhead
across all maps. Retention and cleanup belong to the operator.

If the coordinator reports `checkpoint write failed`, it stops before
crediting the tile and attempts to close all live worker sessions.
The numeric errno is local to the host. Check quotas, limits, free
space and filesystem health. A failed directory sync or close can
follow publication of a file. Retain the entire job and validate
the checkpoint through normal restore under the original job ID.
Confirm the old coordinator has stopped and use fresh grants where
required. Do not remove the roster or overwrite a tile to force a retry.
The [file limit trial](../../docs/qualification/dec28/cm5-checkpoint-limit/)
uses `make GUEST_OS=none qualification-cm5-fleet-checkpoint-limit CM5_LAB="$(mktemp -d)"`
with the mixed guest prerequisites.

Run `make GUEST_OS=none qualification-cm5-fleet-restore-abort CM5_LAB="$(mktemp -d)"`
with the same setup to inject a [damaged compute record](../../docs/qualification/dec28/cm5-restore-abort/).
The coordinator names the rejected tile and attempts to close each
worker stream before exiting with status 2. A missing tile can be
recomputed. A present but invalid tile stops the job. Keep the original
directory for diagnosis and use a known good checkpoint for the same
job and independent current policy state when resuming.

Run `make GUEST_OS=none qualification-cm5-fleet-job-busy CM5_LAB="$(mktemp -d)"`
to reserve the job name in the Linux network namespace while six guests
join. The coordinator rejects enrollment before distributing policy.
The mixed labs reuse a job ID, so run them sequentially even with
distinct lab directories. A conflict consumes start grants. Confirm
the prior owner has stopped before issuing fresh grants.
Use `make GUEST_OS=none qualification-cm5-fleet-roster-collision CM5_LAB="$(mktemp -d)"`
to check that a file appearing at the roster path after startup survives
the failed publication and that all connected guests exit.

The [revocation write tests](../../docs/qualification/dec28/cm5-policy-write/)
exercise collisions at both policy paths during enrollment and a blocked
refresh during execution. On a policy write error, stop other launchers,
preserve both directories and compare the saved and pending revisions
against the issuer's current signed list and the job identity. A failed
directory sync leaves durability uncertain even if the rename succeeded.
Keep the job offline until the floor is independently established and
storage repaired. Never clear a pending record just to make startup pass.
Use fresh start grants for a retry.

The lock only coordinates cooperating processes using that directory.
Local storage contains plaintext outputs. Checksums detect accidental
damage and incompatible replay. A malicious writer could replace data
and recompute checksums. The coordinator calls pool_verify before saving a
reply and repeats that check during recovery. Synchronous disk writes
can delay other connections and trigger deadlines. This scheme provides
neither host failover nor protection against duplicate external effects.
See the [fault tests](../../docs/qualification/dec25/cm5-recovery/).

### Keeping revocation history across snapshot restores

For jobs that may be restored from a copy, keep the coordinator's highest
authenticated list number and digest in an independent private directory.
Use the updated binary from enrollment onward. Older builds ignore
`CM5_CRL_STATE` on new jobs. Provision the signed list on every worker
as described above. Only the coordinator needs the state directory.

    job=$(mktemp -d "$SCRATCH/cm5.XXXXXXXX")
    state=$(mktemp -d "$POLICY_ROOT/cm5.XXXXXXXX")
    CM5_CRL="$LIST" CM5_CRL_STATE="$state" CM5_CHECKPOINT="$job" CM5_CHECKPOINT_JOB=new ./pool-net coordinator "$ADDRESS" "$PORT" "$KEYDIR" software affine.spv

Keep the trusted submission record, including the emitted job ID and
state path, outside the checkpoint backup. Require `members.external.v2`
for local lists or `members.external.v3` for synchronized lists
in the job directory and `crl.v2` in the policy directory. Use dedicated,
empty directories on local Linux storage with the same locking, sync and
anonymous-file support as the checkpoint. Place the policy directory
outside the snapshot and restore domain. Preserve it across restarts.
To restore the job, stop and fence the previous owner, distribute the
latest signed list, and point `restored` at the recovered job directory.

    CM5_CRL="$LIST" CM5_CRL_STATE="$state" CM5_CHECKPOINT="$restored" CM5_CHECKPOINT_JOB="$job_id" ./pool-net coordinator "$ADDRESS" "$PORT" "$KEYDIR" software affine.spv

Both paths are locked. The [restart tests](../../docs/qualification/dec26/cm5-crl-state/)
cover older and conflicting policy, an authenticated coordinator withdrawal,
and concurrent use of the state directory. An unavailable directory,
missing revision or leftover `crl.pending` stops recovery. Preserve both
directories and use a fresh pair with current policy for a new pure job.
Do not convert existing jobs in place. Without this option the local
revision is restored along with the job. Rolling back both directories,
tampering by the coordinator user and remote ownership require separate
controls. This check protects policy history only. It does not establish
whether a snapshot contains the newest computation results.

## Seven AArch64 Linux guests

[Qualification and toolchain setup](../../docs/qualification/dec25/cm5-arm/)

    make qualification-cm5-arm CM5_ARM_SYSROOT="$SYSROOT"

Use an AArch64 Linux cross compiler and the pinned Ubuntu kernel.
The target runs two sequential scenarios. Allow 3.5 GiB of guest RAM
plus QEMU overhead and seven concurrent QEMU system processes. Set
CM5_LAB to a private output directory for concurrent test runs.
The harness creates disposable credentials and newc initramfs archives
under a private /tmp directory, then removes them on exit. A forced
SIGKILL of the harness can bypass cleanup. Treat leftover archives as
secrets. Inspect arm/ordinary and arm/loss under CM5_LAB for serial
logs 0.log through 6.log and result.json.

The [test init](arm_init.c) runs only inside disposable Linux guests.
It configures six separate IPv4 subnets using emulated NICs attached
to point-to-point QEMU Unix sockets. The host provides a common test
clock after certificate issuance. Each guest sees its own private key
and the public test CA. The coordinator is guest six. Guest zero
attempts to claim slot five before using its own identity.

The [CPU application](stencil.c) supplies adjacent samples for a periodic
heat equation, including across tile and array boundaries. It checks every
point against a local calculation after each of six steps. In the loss
build, after a partial reply from worker one, PID 1 powers down that VM.
The coordinator must reissue just that tile and complete the remaining
step with five workers. The ordinary binary has no fault hooks.
These images use Linux process privileges and direct QEMU virtio NICs.
They are disposable control-plane tests, outside the seL4 guest stack.

## AArch64 Vulkan across guest kernels

[Setup and results](../../docs/qualification/dec26/cm5-arm-vulkan/)

    make qualification-cm5-arm-vulkan CM5_ARM_SYSROOT="$SYSROOT"

This separate target uses the Ubuntu 26.04 Arm64 lavapipe driver, LLVM
21, SPIRV-Tools and 1 GiB RAM per QEMU machine. Allow 7 GiB of guest RAM
plus QEMU overhead and 2 GiB free in /tmp. It leaves the CPU-only suite
independent of Mesa and LLVM. The two cases write serial logs, result.json
and dispatch.log under arm/vulkan and arm/vulkan-loss in CM5_LAB.

Guest zero first presents a mismatched compute profile and attempts a
different slot. The coordinator requires six authenticated workers before
starting the Mandelbrot application. Each worker checks for the software
driver and verifies the shader probe before connecting. After the CPU map,
the workers run the same field through Vulkan. In these test images each
completed Vulkan dispatch emits its map, offset, length and attempt to
the VM console after fence completion and readback. The receipt excludes
input and output words. Preflight dispatches produce no tile receipts.

In the loss build, guest one powers down during a deliberately corrupted
partial result. The other five workers must finish all outstanding work
including one replacement dispatch for that exact range. This tests
Linux process and network recovery with an emulated CPU. The guest has
no physical GPU or DMA assignment.

## Mixing x86-64 and AArch64 workers

By default the coordinator requires each worker to report the coordinator
executable's SHA-256. For different architectures build the same pure
application for each platform. The operator must verify that both builds
implement the same transform, numeric behavior and little-endian wire
contract. Supply the coordinator with a protected local regular file containing
exactly six lowercase SHA-256 digests, one per line in slot order, each
terminated by LF. Keep the parent directories trusted. The final component
may not be a symlink. Publish updates by renaming a complete file into
place before coordinator startup. For example, with trusted copies of both builds

    sha256sum arm x86 arm x86 arm x86 | cut -d' ' -f1 >pins
    CM5_WORKER_DIGESTS="$PWD/pins" ./x86 coordinator "$ADDRESS" "$PORT" "$KEYDIR" software -

The example places AArch64 workers at 0, 2 and 4, and x86-64 workers
at 1, 3 and 5. Use the dash only for CPU jobs. Vulkan participants
must supply identical shader bytes and use the same backend mode. No
code or file paths travel over the wire. The coordinator reads the pins
before listening, checks the TLS certificate for the requested slot
and requires its specific digest on every join, including replacements.
The coordinator and all six digests enter the checkpoint checksum.
Restart with a new checkpoint directory after updating the policy.

The digest is self-reported. Neither a matching digest nor a TLS identity
proves which instructions a compromised worker executed. The pin file
does not authenticate dynamic libraries, drivers or the operating system.
Protect it and the local binaries against modification. Verify results
independently. Retain the same trust boundary as the homogeneous pool.

    make qualification-cm5-mixed
    make qualification-cm5-mixed-vulkan
    make qualification-cm5-mixed-silent
    make qualification-cm5-mixed-rejoin
    make qualification-cm5-mixed-resume
    make test-cm5-mixed-resume-replay
    make test-cm5-arm CM5_ARM_CASE=mixed-cold
    make test-cm5-mixed-cold-replay
    make test-cm5-arm CM5_ARM_CASE=mixed-crash CM5_X86_ACCEL=kvm
    make test-cm5-mixed-crash-replay
    make test-cm5-arm CM5_ARM_CASE=mixed-field-recovery CM5_X86_ACCEL=kvm
    make test-cm5-mixed-field-recovery-replay
    make test-cm5-arm CM5_ARM_CASE=mixed-field-crash CM5_X86_ACCEL=kvm
    make test-cm5-mixed-field-crash-replay
    make test-cm5-arm CM5_ARM_CASE=mixed-field-retry CM5_X86_ACCEL=kvm
    make test-cm5-mixed-field-retry-replay

The [silent worker cases](../../docs/qualification/dec31/cm5-silent/) keep
a TLS peer connected after a damaged half-result until the coordinator
closes the stream. Both CPU and software Vulkan must recover one tile.
The [mixed rejoin test](../../docs/qualification/dec31/cm5-rejoin/) keeps
the retired CPU worker alive until its replacement receives a new map.
It attempts the missing suffix on the old connection. A separate
`make GUEST_OS=none test-cm5-requests` case sends an old map number
on the replacement connection and checks the entire caller buffer.
The [mixed coordinator restart](../../docs/qualification/dec31/cm5-resume/)
kills the coordinator after a tile save, checks a wrong job refusal, then
starts seven new processes on the same seven Linux guests. The checkpoint
is in guest RAM and cannot survive a machine reboot.

The [cold deployment](../../docs/qualification/dec31/cm5-cold/) uses a
job-scoped disk across clean unmounts. The [abrupt deployment](../../docs/qualification/dec31/cm5-crash/)
kills a private coordinator QEMU process after a tile save. Allow time
for the 120 s worker receive timeout. This fixture requires KVM on x86,
Linux procfs and e2fsprogs. Keep the captured lost.raw.gz private. It
contains job inputs or results and enrollment metadata. Use only the
disposable fixture for recovery rehearsal. The host keeps its cache and
storage online throughout. A real takeover requires independent fencing.

The [software Vulkan recovery scenario](../../docs/qualification/dec31/cm5-field-recovery/)
keeps the disconnected source disk in private scratch while testing a
damaged clone. The coordinator must reject a bad tile before modifying
the application output or assigning more work. A fresh deployment uses
a copy of the intact disk. It must compute exactly the missing offsets.
If restore reports corruption, preserve the volume, stop the job and
recover from an independently trusted copy. Do not edit the digest,
discard the failed tile or silently start a new job.

The [Vulkan VM-loss case](../../docs/qualification/dec31/cm5-field-crash/)
cuts the coordinator QEMU process after the third compute save. Both
restarts use disposable copies after ext4 journal recovery. To verify
the original disk against the console job ID and every surviving file,
use a private, trusted local capture from a successful live run.

    make GUEST_OS=none test-cm5-field-journal CM5_FIELD_CAPTURE="$CM5_LAB/arm/mixed-field-crash"

This extracts the disk into private scratch and replays a separate
copy. Never publish lost.raw.gz or give this filesystem tool untrusted
captures. The public replay checks transcripts, hashes and startup
modes. It has no disk bytes. Neither check demonstrates physical media
durability, remote fencing or real VideoCore execution.

The [combined failure scenario](../../docs/qualification/dec31/cm5-field-retry/)
adds loss of the slot 2 Arm supervisor during intact recovery. It sends
a corrupted half-result before PID 1 kills it. Require exactly one retry
on a surviving member and verify both maps again from the unmounted
disk. Only the fault-injection builds enable this path. Check the original
private journal from that scenario with its matching reader.

    make GUEST_OS=none test-cm5-field-retry-journal CM5_FIELD_CAPTURE="$CM5_LAB/arm/mixed-field-retry"

See [setup and results](../../docs/qualification/dec26/cm5-mixed/).
Direct mixed Linux runs also write startup.jsonl beside the seven serial
logs. See [startup evidence](../../docs/qualification/dec31/cm5-early/)
for per-slot stage numbers, RCU failures and panic injection. Replay
with `make GUEST_OS=none test-cm5-startup`.
The live checker matches each issued time to launch.epoch and requires
distinct boot IDs. To request periodic Linux ticks on x86 only, add
`CM5_X86_TICKS=periodic` to either mixed target. The default is
`stock`. Replay the [profile and console substitution tests](../../docs/qualification/dec31/cm5-periodic/)
with `make GUEST_OS=none test-cm5-ticks`. These consistency checks assume
a private lab directory and cannot authenticate the consoles.

The [link replay](../../docs/qualification/dec31/cm5-links/) checks
interface and subnet assignments, per-slot accepts, release order
and worker acknowledgements. Run `make GUEST_OS=none test-cm5-links`.
To diagnose emulator scheduling, `CM5_X86_TCG=single` selects a single
TCG thread per x86 process in these two direct mixed targets. Each guest
still sees four vCPUs. The default `stock` leaves the TCG thread choice
to QEMU. Keep these measurements separate. Record the Make output for
the actual accelerator arguments. Guest console logs cannot prove the
host thread mode.

For [accelerated mixed Linux tests](../../docs/qualification/dec31/cm5-kvm/),
append `CM5_X86_ACCEL=kvm` to either target on an x86-64 Linux host
with usable /dev/kvm. Slots 1, 3, 5 and 6 use QEMU KVM with the host
CPU and nested VMX and SVM disabled. Slots 0, 2 and 4 retain Arm TCG.
This lab mode exposes host-specific CPU features. It provides no
portable CPU or live migration contract. Keep stock ticks and leave
the TCG watcher off. The default accelerator is `tcg`.

The x86 kernel console and QEMU diagnostics go to N.kernel. The
fixture writes N.log on ttyS1. Keep both files with launch.epoch and
startup.jsonl. The checker pairs them by slot, epoch and boot ID and
verifies the requested Linux hypervisor markers. Replay the two profiles
without /dev/kvm with `make GUEST_OS=none test-cm5-kvm test-cm5-console`.

Set `CM5_BOOT_WATCH=1` on a direct mixed target with stock x86 TCG
to [observe the four x86 processes](../../docs/qualification/dec31/cm5-boot/).
This requires Linux pidfds, procfs schedstat and QEMU debug thread labels.
Use a fresh private lab. Each observer adds a host process on the same
CPU set. The scheduling files contain host task IDs and timing. Keep
them with the trusted operator. No monitor or remote debugging socket
is opened. Run `make GUEST_OS=none test-cm5-boot-watch` to exercise
observer cleanup and `make GUEST_OS=none test-cm5-boot-span` to replay.

The [mixed Linux connect test](../../docs/qualification/dec31/cm5-connect/)
sets TCP_SYNCNT to 1 on each worker's port 5307 socket. A failed connect
closes that socket before a 200 ms backoff. The same 90 s alarm covers
all attempts and the final release. There is no retry after release.
Each worker records the attempt number, elapsed guest milliseconds
and Linux error code. A pending attempt has no recorded result.
Run `make GUEST_OS=none test-cm5-connect` for the fault replays.
These settings apply only to the direct mixed Linux test barrier.
They do not change TLS, seL4 links, job retry policy or physical hosts.

These targets use an x86-64 coordinator and three workers of each ISA.
The direct mixed Linux QEMU initrds check all six private TCP links on
port 5307 before starting the pool. The coordinator accepts one connection
per worker subnet. Workers wait two seconds after release for coordinator
startup. This test-only exchange grants no authority. The timed TLS joins
on port 5306 still check the slot, certificate and binary digest.
The compute failure case explicitly checks that AArch64 worker zero
recomputes a range previously dispatched on x86-64 worker one. This
works for deterministic tasks that can restart from their inputs.
It does not transfer CPU registers, process address spaces or VM state.

## Native seL4 CPU test

`make qualification-cm5-native QEMU_TEST_TIMEOUT=300` runs the same
[stencil source](stencil.c) on Arm virt without Linux. In this test
configuration the application calls `pool_map` six times on arrays of
7,679 words. A new child executes each tile. The local backend supports
this fixed CPU workload only. Its 96 successful tile invocations execute
sequentially. See [authority and fault evidence](../../docs/qualification/dec26/cm5-native/).

The standalone backend stages the 16 verified tiles in 30,716 bytes
of private parent memory. On a bad final tile the parent stops with the
previous map intact. The final copy assumes exclusive caller access.
Run `make -j4 GUEST_OS=none qualification-cm5-tile-reply QEMU_TEST_TIMEOUT=300`
for the [overlap, corruption and control runs](../../docs/qualification/dec29/cm5-native-publication/).
Run `make -j4 GUEST_OS=none qualification-cm5-native-staging QEMU_TEST_TIMEOUT=300`
to check terminal child read and write faults against the parent ELF.
Run `make -j4 GUEST_OS=none qualification-cm5-native-services QEMU_TEST_TIMEOUT=300`
for service invocation denials and a damaged child receipt.
Run `make -j6 GUEST_OS=none qualification-cm5-native-slots QEMU_TEST_TIMEOUT=300`
for the [pre-resume CNode checks and two injected launch failures](../../docs/qualification/jan02/cm5-slot-audit/).

## Six native seL4 boards

The Ethernet gateway checks the TLS caller and the worker's original
tile deadline after preparing the frame, immediately before sending it.
Run `make GUEST_OS=none qualification-cm5-dispatch-policy CM5_LAB="$(mktemp -d)"`
to pause a signed tile, revoke the coordinator at one gateway and test
timeout separately with a valid certificate. The coordinator may retry
pure work elsewhere. No global cancellation is implied. See the
[signed traces and offline replay](../../docs/qualification/dec28/cm5-dispatch-policy/).

Run `make qualification-cm5-native-pool` on a Linux build host with
QEMU AArch64, the Arm SDK, OpenSSL headers and CLI, and room for six
2 GiB virtual machines. The host schedules one 2,303-word periodic
stencil across six independent kernels. Each gateway forwards tile
inputs over a private simulated UART and returns the native child's
result over TLS. Before sending a result the gateway recomputes
every expected byte from its private request. It has no fallback
worker that can substitute a local tile for a missing board reply.
The second scenario cuts one board during step five and checks the
retry on another board. Results and transcripts are in
`$(CM5_LAB)/native-pool/{normal,loss}`. The fixture assumes a trusted
host and private links. See [protocol and evidence](../../docs/qualification/dec26/cm5-native-pool/).

`make qualification-cm5-uart-retry` also builds a disposable fault
image for slot 2. It corrupts one byte after native execution. Run
`make GUEST_OS=none qualification-cm5-uart-replay` for the
[archived rejection and retry](../../docs/qualification/dec28/cm5-uart/).

## Linux worker under the agentOS VMM

[Reproduction and qualification evidence](../../docs/qualification/dec26/cm5-sel4/)

Run `make qualification-cm5-sel4` with the mixed CPU suite parameters
and the agentOS AArch64 build prerequisites. Slot 2 uses a single-vCPU
Ubuntu guest behind the agentOS VMM. The other five workers and coordinator
boot directly in QEMU. One private link joins the host NIC owned by net_pd
to the coordinator. The Linux process sees the VMM's emulated virtio NIC.
Each case reads the guest console with agentctl over a private CC socket.
The suite covers a normal run, loss of x86 worker 1, and
[abrupt loss of the agentOS board](../../docs/qualification/dec26/cm5-board-loss/).
To run only the last case, use `make test-cm5-arm CM5_ARM_CASE=sel4-board-loss`
with the same parameters. This test kills its own isolated QEMU board after
an intentionally corrupted half-response reaches the coordinator. Only
pure functions can be retried safely. Other workers can repeat computation
that already finished on the lost board.

Run `make -j5 qualification-cm5-sel4-vulkan` with the same mixed
parameters plus the [software Vulkan dependencies](../../docs/qualification/dec26/cm5-sel4-vulkan/).
The four cases use Mandelbrot tiles and check all 196,608 pixels on
both paths. Each Vulkan case builds a host checker in its case directory.
To replay the console checks there, run `./check-dispatch mixed 0` for
an intact run. Use 1 for a cut reply from slot 1, 2 for board loss
and `late` for a discarded completion on the still-running board.
For the all-Arm direct Linux cases replace `mixed` with `arm`.

The caller trusts the host, coordinator and test CA. The seL4 guest holds
a disposable credential for one slot. Its Linux kernel can impersonate
the process and misreport the executable digest. No native worker
authority or physical DMA protection is established here.

### Private Ethernet transport

Run `make qualification-cm5-native-ethernet CM5_LAB="$(mktemp -d)"`
with the same dependencies. Six private QEMU stream netdevs carry
the stencil frames. The parent uses client 2 of net_virt and no UART
input. The runner checks both the serial diagnostics and every packet
recorded in `native-ethernet/{normal,loss}/link-*.pcap`. Only run this
with synthetic inputs on an isolated host. The trusted gateways still
terminate TLS and hold credentials. See the [test and packet replay
instructions](../../docs/qualification/dec26/cm5-ethernet/).

Run `make qualification-cm5-parent-faults CM5_LAB="$(mktemp -d)"`
to repeat the workload on ten separate images. Each image checks a
different forbidden parent access after completion. The [results and
replay instructions](../../docs/qualification/dec26/cm5-parent-faults/)
identify the five regions and both access directions.

### Signed Ethernet test

Use `make qualification-cm5-native-auth CM5_LAB="$(mktemp -d)"`
with OpenSSL 3 and Rust's aarch64-unknown-none target. The Linux TLS
processes share a fresh, empty, signed revocation list for the run.
The list covers their TLS credentials. Board signing keys have a
separate lifetime. The host provisions two fresh signing identities
per board. The launcher
retains public keys for offline verification. Both loss cases replay a
valid tile from the normal run after key rotation. Keep all five case
directories together. See the [signed protocol](../../docs/qualification/dec26/cm5-auth/)
and [gateway failure experiment](../../docs/qualification/dec26/cm5-unacked/).

The native parent checks up to 24 disjoint ranges in each map. The
signed fixture challenges this check immediately after replaying the
first tile, using a fresh sequence and an overlapping range. The next
valid assignment must succeed with the same application sequence.
Run `make test-cm5-link-ranges` for the interval oracle and
`make qualification-cm5-parent-ranges-replay` for the
[signed captures](../../docs/qualification/dec26/cm5-parent-ranges/).

For bound v3 launches the private 68-byte bootstrap uses
`AOS_LINK_STENCIL` for both new and resumed workers. A parked board
still accepts no work. The [board admission test](../../docs/qualification/dec28/cm5-board-scope/)
injects six signed requests that would pass the generic range checks.
Run `make GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"`
with the quorum prerequisites, or replay the captures with
`make GUEST_OS=none qualification-cm5-board-scope-replay`.
Upgrade the launcher, gateway and board image together. Refresh program
pins, fence prior work and issue fresh grants. Older parents reject the
new mode. A bound gateway refuses legacy working credentials. Keep the
generic signed test image path and its keys isolated from bound jobs.

The [padding case](../../docs/qualification/dec26/cm5-padding/) uses
the same four-denial budget. It substitutes a one-point tile with a
nonzero unused input word for the invalid offset, and a malformed end
command for the overlap. An authenticated refusal consumes a transport
number. The next valid tile or end command must succeed at the unchanged
application sequence. Run `make qualification-cm5-padding-replay` for
the signed packet, serial, worker and coordinator checks.

Run `make qualification-cm5-unacked-replay` to check the captured signed
frames, board receipts, gateway reports and coordinator credits without
booting QEMU. The harness also rejects a credit reassignment and a
missing execution record in a temporary copy. A lost acknowledgment
can cause a second execution. Only pure tasks are eligible.

## Six guest workers behind six agentOS VMMs

Use `make -j6 qualification-cm5-six-vmm CM5_ARM_SYSROOT="$SYSROOT" CM5_LAB="$(mktemp -d)"`
on a Linux host with the [Arm Vulkan dependencies](../../docs/qualification/dec26/cm5-arm-vulkan/),
the [agentOS VMM prerequisites](../../docs/qualification/dec26/cm5-sel4/)
and the pinned Ubuntu kernel and ISO. Reserve at least 13 GiB of VM
memory plus space for QEMU, parallel compilation and six independent
build directories. All links are private Unix sockets. Keep the lab and
build trees private. Each guest image contains an ephemeral worker key.
A forced stop can leave key material in /tmp/cm5-arm.* and _build/cm5-*.

The default read-only medium is `_build/guest-images/ubuntu-26.04-aarch64.iso`.
For an existing cache use `CM5_ARM_MEDIA=/absolute/path/to/ubuntu-26.04-desktop-arm64.iso`.
The fixture checks availability before building the boards. Verify the ISO
identity separately. The six-disk profile supplies its own writable media.

The seventh machine boots Linux directly as the test coordinator.
Each worker boots its own seL4 system, net_pd, net_virt, VMM and
single-vCPU Linux guest. The virtual NICs present the same MAC address
on independent links. The initramfs selects a subnet from its local
slot. Never bridge these links. TCP port 5307 synchronizes startup
within the isolated test network. A process on that port can delay
startup. It receives no job data, credentials or authority. Port 5306
uses normal pool mutual TLS and slot checks.

The suite tests stencil work, stencil with loss, software Vulkan and
software Vulkan with loss. In each loss case the harness terminates
its own QEMU board 2 after checking the partial transfer on both ends.
Only pure jobs may retry. Run `make qualification-cm5-six-replay`
for the [archived captures](../../docs/qualification/dec26/cm5-six-vmm/).
To check a fresh completed run, use `make test-cm5-six-receipts` with
the same CM5_LAB. These tests retain per-guest memory and scheduling
boundaries. They establish no common address space or hardware GPU pool.

### Rejection of a complete incorrect Vulkan result

For three Arm and three x86 guests with independent one-use starts,
run `make GUEST_OS=none qualification-cm5-fleet-invalid-reply CM5_LAB="$(mktemp -d)"`.
The test flips one bit of the last word after a software Vulkan
dispatch on Arm slot 2. It requires rejection of that exact range,
an absent checkpoint for that tile and all six workers exiting with
status 2. See the [mixed guest reproduction](../../docs/qualification/dec28/cm5-invalid-reply/).

Run `make -j6 qualification-cm5-six-integrity CM5_ARM_SYSROOT="$SYSROOT" CM5_LAB="$(mktemp -d)"`
with the same prerequisites. The first job injects a one-bit error after
slot 2 completes its Vulkan tile. A full invalid result must abort the map.
The second job uses the same pool and shader with injection disabled and
must finish both maps without retries. Both programs are lab builds with
test hooks. Run `make qualification-cm5-six-integrity-replay GUEST_OS=none`
to check the [archived captures](../../docs/qualification/dec26/cm5-integrity/).

### Worker scheduling experiment

With the same prerequisites and a new private CM5_LAB, run
`make -j6 qualification-cm5-six-schedule` for the damaged and clean
Vulkan cases with a 35 ms guest and 15 ms monitor per 100 ms.
The standard targets retain 25 ms each. The probe deadline remains
15 seconds and initial admission still requires six workers in 30 seconds.
Run `make qualification-cm5-six-schedule-replay GUEST_OS=none` to check
the [captures](../../docs/qualification/dec26/cm5-schedule/).

### Late Vulkan result on a running board

Run `make -j6 qualification-cm5-six-late` in a fresh private CM5_LAB
with the six-board prerequisites. Worker 2 delays observing one child
until the local execution deadline. The coordinator must retire the
expired attempt, assign its tile to a different available worker and
credit the verified retry once. The paired control uses the same pool
binary and shader. Both cases use the 35/15 schedule.

Run `make GUEST_OS=none qualification-cm5-six-late-replay` for the
[captured cases](../../docs/qualification/dec27/cm5-six-late/).
The dispatch checker also revisits the failed pilot where worker 3
retried the tile. Only the fresh pair has coordinator retirement records.

### Refusal before the first map

Use `make -j6 qualification-cm5-six-deny` with the same private lab,
cross compiler, sysroot and CPU masks as the six-VMM run. During
six-deny, worker 2 has a freshly issued worker-3 certificate. All
six links must reach readiness. The test expects the supervisor
processes to exit with status 2 and their guest kernels to power
off. It then repeats the ordinary stencil on fresh boards with
matching identities. The [paired evidence](../../docs/qualification/dec26/cm5-six-deny/)
can be replayed with `make qualification-cm5-six-deny-replay`.

Use `make -j6 qualification-cm5-six-icd` with a fresh private lab and
the same Arm Vulkan prerequisites to exercise a local accelerator
failure. Worker 2 lacks the software Vulkan driver's JSON manifest.
Its probe must fail at instance creation before TLS join. The other
five workers must join and receive no work. The second run boots
fresh guests with the manifest restored and checks both Mandelbrot
maps. Both cases use the experimental 35/15 schedule. Run
`make qualification-cm5-six-icd-replay GUEST_OS=none` to check the
[captures](../../docs/qualification/dec26/cm5-icd/). This exercises
software Vulkan discovery on Arm. VideoCore remains unqualified.

Run `make -j6 qualification-cm5-six-crl` in a fresh private CM5_LAB
to test signed membership withdrawal. Worker 2 presents a matching
certificate under an older signed list. The coordinator must reject it
under the newer list before map 1. The control boots seven fresh guests
with a new CA and current credentials. Both runs use the CPU stencil
and the software backend. Run `make GUEST_OS=none qualification-cm5-six-crl-replay`
to check the [recorded consoles](../../docs/qualification/dec26/cm5-guest-crl/).
This case tests admission with already provisioned lists. It does not
exercise CRL distribution or physical device isolation.

### Withdrawal during a map

Run `make -j6 qualification-cm5-six-rotate` with the same prerequisites
and a fresh private CM5_LAB. Both cases start at list 16. A test hook
atomically installs the next signed list in the coordinator after the
first verified result from slot 2, before the ordinary acceptance check.
The revoked case must terminate without publishing the first map.
The renewed list retaining slot 2 must permit all six stencil steps.
Use `make GUEST_OS=none qualification-cm5-six-rotate-replay` to verify
the [captured pair](../../docs/qualification/dec26/cm5-rotate/).
Only the test coordinator receives the staged replacement. Deployment
still requires trusted list delivery to each participant.

To exercise withdrawal **after the last verified Vulkan tile**, run
`make -j6 qualification-cm5-six-publish` with the same prerequisites
and an empty private CM5_LAB. The coordinator replaces its signed list
after staging all 24 tiles of the second map. In six-publish-deny the
list revokes worker 2. The job must exit without changing the caller's
196,608 output words. In six-publish-allow the new list keeps worker 2
and both maps must verify. The two jobs use identical pool, init and
shader binaries. The injection is compiled only into these lab images.
Run `make GUEST_OS=none qualification-cm5-six-publish-replay` to check
the [recorded pair](../../docs/qualification/dec28/cm5-arm-publication/).

For reproducible host placement set CM5_QEMU_CPUS to seven
space-separated CPU lists accepted by taskset. The first six entries
apply to workers 0–5 and the last to the coordinator. For example,
on the test host logical siblings were consecutive pairs. The setting
`CM5_QEMU_CPUS="0,1 2,3 4,5 6,7 8,9 10,11 12-15"` gave each worker a
different physical core and the coordinator two. Check your own
topology with `lscpu -e=CPU,CORE,MAXMHZ`. Affinity limits eligible CPUs.
Other host processes can still compete for them. The Vulkan probe
deadline is sensitive to emulation speed and host contention.

The QEMU Mandelbrot fixture builds the guest shader and its compute
worker together with 64 invocations per workgroup. Each invocation
checks the descriptor's runtime array length before accessing a pixel.
The short probes each occupy one group. The 65,535-word admission
vector occupies 1,024 groups with one
unused lane. Each 8,192-pixel tile needs 128 groups. The Arm and x86
guests use Mesa software Vulkan with GALLIVM_PERF=nopt to reduce LLVM
compilation work. CM5_PROBE_REAP_MS measures the supervisor interval
through cleanup. Eligibility still depends on timely exit and a full
match against the CPU vector. The generic host pool keeps its original
single-invocation contract. Rebuild both sides together.

In this fixture each CM5_PROBE_STEP reports the guest monotonic clock
in milliseconds. Compare timestamps only within one boot. The sequence
covers worker startup after exec and work-page checks, the CPU reference,
Vulkan instance and device creation, pipeline setup, fence completion,
then teardown and output verification. Reading the last checkpoint of a
killed probe helps locate an unfinished stage. Logging adds work inside
the unchanged deadline. The supervisor starts its own interval after
pidfd acquisition, which can race the child's first timestamp.

Use `make qualification-cm5-probe-replay GUEST_OS=none` for the
[stage and dispatch checks](../../docs/qualification/dec26/cm5-probe-stages/).
These logs are trusted test captures. The markers carry no shader input,
credentials or timing authority over other workers.

## One worker start per certificate and issuer epoch

For persistent Linux workers using signed list synchronization, the
optional [worker grant test](../../docs/qualification/dec28/cm5-worker-permit/)
uses the same authenticated etcd cluster as the coordinator. The keys
and credentials are separate. Use updated binaries and new workload
pins throughout. Keep the launcher, policy state, credentials and client
executable under operator control.

### Coordinator-bound starts (v2)

Legacy v2 Linux workers verify the
coordinator leaf selected by the issuer. The two-kernel race and
legacy host scenarios below retain v1 for compatibility.

1. Use the v1 provisioning steps below with these two substitutions.
   Replace the v1 marker with `$CM5_CRL_STATE/worker.quorum.v2`.
   Write exactly two lines, ID followed by SERVER, each terminated
   by LF. SERVER is the 64 lowercase hexadecimal digits of SHA-256
   over the coordinator's DER leaf. Obtain both certificates from
   the trusted enrollment records. Never enroll from the live peer.
2. Set the value at `cm5/worker/ID/grant` to
   `worker-v2-EPOCH-SERVER` without a newline. Keep the local permit
   file and etcd permissions unchanged. Both versions compare and
   consume the same worker start key for a given epoch.
3. See the [v2 coordinator binding run](../../docs/qualification/dec28/cm5-bind/).
   The current fleet binding target repeats this test with v3 grants.

The worker compares the full grant in etcd before probing. A subsequent
TLS pin mismatch spends the grant and prevents a worker hello. The
coordinator must still satisfy the existing CA, name, role, independent
key and revocation checks. A renewed certificate changes SERVER even if
its key stays the same. For rotation or downgrade, fence the old worker,
retain its revocation history, provision a single matching marker under
the updated trusted launcher, refresh binary pins and issue a fresh
epoch. Do not run old binaries against v2 state. They cannot enforce it.

### Legacy enrollment (v1)

1. Fence prior users of the certificate and device. Provision a new
   persistent worker directory as above. Let ID be the 64 lowercase hex
   digits of SHA-256 over the DER encoding of the worker leaf. Write
   exactly ID followed by LF to `$CM5_CRL_STATE/worker.quorum.v1` as an
   owned, single-link regular file with mode 0600. Sync the file and
   directory before starting. Keep the marker across restarts.
2. The issuer generates a fresh 16-byte epoch EPOCH in lowercase hex.
   Only the issuer writes `cm5/worker/ID/grant`, with value
   `worker-EPOCH` and no trailing newline. Substitute the actual ID and
   EPOCH throughout. Give the worker's dedicated etcd identity read
   access to that grant and read/write access to the exact
   `cm5/worker/ID/start/EPOCH` key. Never share issuer credentials,
   give prefix access or recycle epochs.
3. Set `CM5_WORKER_PERMIT_DIR` on that worker to a separate private
   directory with the same client file layout as the coordinator below.
   Its `grant` line uses ID in place of JOB. Use the worker's etcd
   client certificate and key. Leave `CM5_PERMIT_DIR` unset on workers.
   A marked state directory requires the worker permit and a supplied
   worker permit requires marked persistent state. Omitting both the
   state and permit settings selects a different profile. Enforce
   enrollment in the trusted launcher.

The supervisor checks policy, consumes the grant atomically if it is
current and unused, then probes and connects. A failed probe or failed
connection can therefore spend a grant. The local certificate claim
and directory lock still apply. A v1 grant does not select a coordinator.
Neither profile limits the number of tiles in a session.

Both worker and coordinator enforce a ten-second monotonic client
deadline. The supervisor kills and reaps a stalled client and rejects
late, partial or ambiguous responses. A blocked kernel operation can
delay cleanup. Treat every uncertain outcome as spent. Stop and fence
all prior owners and device access, reconcile policy and quorum history,
then issue a fresh epoch and update permissions and the local grant.
Never delete the old start key to make a retry succeed. No lease expiry
or change to the grant can stop a running supervisor.

The diagnostic `worker start already consumed` requires a complete
failed comparison with the requested grant still current. A client
timeout or ambiguous response remains an unconfirmed start. Either
outcome denies launch and requires operator reconciliation.

Run `make GUEST_OS=none qualification-cm5-worker-race` with an empty
private CM5_LAB and CM5_RACE_KERNEL pointing to a readable x86-64
Linux kernel. See the [prerequisites and logs](../../docs/qualification/dec28/cm5-worker-race/).
The test uses two KVM guests with identical disposable worker credentials
and restricted user networking. Only the winner may contact the pool
coordinator. Never reuse the test identity or distribute the initramfs.

### Mixed Linux finish checks (v4)

Use [the v4 fleet procedure](../../docs/qualification/dec28/cm5-mixed-confirm/)
for healthy and interrupted runs. The harness sets `CM5_FINISH_ACK=1`
on the coordinator and in each Linux initramfs, with fresh v4 grants
and a separate checkpoint directory. Check both the process exit and
the terminal masks. A zero map status with exit 3 leaves the slots in
`finish_unconfirmed` unresolved. Fence those workers before reuse.
Replaying the original initramfs cannot obtain a fresh start.

### Job-bound Linux fleet (v3)

The [mixed fleet targets](../../docs/qualification/dec28/cm5-fleet-scope/)
build both architectures with `CM5_FLEET_SCOPE`. Use the three-line
marker, launch settings and grant format in the [native v3 procedure](#native-gateway-job-and-launch-binding-v3).
Replace both binaries, refresh pins, issue new grants and start with
fresh job and policy directories provisioned at the current signed
revision. Fence prior participants first. Ordinary v1/v2 builds reject
the v3 marker. Never use the native gateway binary as a Linux compute
worker.

For Linux the hello program field is SHA-256 of the 32 raw bytes of
the shader digest followed by JOB and EPOCH in ASCII. Without a shader,
use the SHA-256 digest of the empty string as the first 32 bytes.
The worker verifies the 96-byte scope returned after the welcome
version. The coordinator saves the original program identity for
checkpoint comparison. A [bound Linux worker](../../docs/qualification/dec28/cm5-fleet-ready/)
probes compute readiness once, after validating the first signed policy
from the authenticated coordinator. It checks the session again before
acknowledging that policy. Allow for the probe within the existing
policy deadline. A TLS join alone gives no evidence of device readiness.
Launch scope does not attest a peer. The linked application also
[limits requests](../../docs/qualification/dec28/cm5-fleet-limits/)
in the Linux v3 supervisor. Implement `pool_profile` and
`pool_input_valid` from [pool.h](pool.h) for each new fleet app.
Return a zero count outside the finite map sequence. Each map must
use the declared stage, input presence, word format and exact ranges
from `partition`. Keep callbacks pure and independent of coordinator
state. A retry may move to another worker with the original range.
Validate the supplied map and absolute offset even for a partial tile.
The stencil reconstructs each 128-word block with at most six initial
neighbors on each side. Run `make GUEST_OS=none test-cm5-stencil-input`
to compare both profiles against every step of the whole-map computation.
Skipped maps remain possible on restore. Old executables lack this
enforcement, so refresh both pins and fence old sessions before use.

Run `qualification-cm5-fleet-cpu-limits` and
`qualification-cm5-fleet-vulkan-limits` with the matching fleet setup.
Only the separate `limit-coordinator` sends malformed requests.
Keep its credentials and executable confined to the test lab.

Run `qualification-cm5-fleet-scope` to reject mismatched jobs and
epochs and `qualification-cm5-fleet-shader` to reject a different
valid shader with the right scope. Both must stop before the first map.

Run `make GUEST_OS=none qualification-cm5-fleet-stale` with the Vulkan
fleet prerequisites and a fresh private CM5_LAB. Slot 2 restores
received revision 18. It must refuse revision 17 before its local probe.
The other five may probe but cannot start work. On an acknowledgement
failure the coordinator sends best-effort TLS closure to the remaining
peers. Keep their independent timeouts for lost connections.

Use `make GUEST_OS=none qualification-cm5-worker-fleet` to run the
CPU stencil with three AArch64 and three x86-64 Linux workers. Each
guest uses its own certificate and consumes its own start grant.
Follow the [mixed worker setup](../../docs/qualification/dec28/cm5-worker-fleet/)
for the ARM dependencies, versions and topology.

Use `qualification-cm5-fleet-vulkan` to check CPU and software Vulkan
maps on that topology. Use `qualification-cm5-fleet-no-icd` to remove
the Vulkan driver manifest on ARM slot 2 before boot. All six workers
join TLS, but the readiness barrier must fail before work starts. All starts are
single use even if driver initialization fails. Never retry with the
same grant. See the [setup and traces](../../docs/qualification/dec28/cm5-fleet-vulkan/).
The `qualification-cm5-fleet-replay` target checks the recorded
dispatches and five corruptions without booting guests.

Run `qualification-cm5-fleet-cut` for a lost x86 worker during the last
Vulkan map and `qualification-cm5-fleet-cpu-cut` during CPU step five.
Both kill a disposable QEMU instance and try its spent grant on reboot.
The CPU case requires denial before distributing step six policy.
It then kills two disposable etcd voters and boots the same worker
against the remaining follower. Expect an unconfirmed start. After
stopping the last voter and restarting all three from disk, expect
a definitive spent-grant denial. See the [recovery checks](../../docs/qualification/dec28/cm5-fleet-store/).
`qualification-cm5-fleet-cut-replay` checks the recorded Vulkan dispatches
and nine corruptions offline. See the [runbook and evidence](../../docs/qualification/dec28/cm5-fleet-cut/).

For a coordinator crash, use `qualification-cm5-fleet-restart-cpu`
or `qualification-cm5-fleet-restart-vulkan` with the same mixed fleet
setup. The lab kills the coordinator after the twelfth durable tile
of the selected stage, reaps the original guests, checks refusal of
the spent start and provisions six new guests under a fresh epoch.
Use `qualification-cm5-fleet-restart-damage` for deliberate corruption
of a disposable saved GPU tile. See the [recovery evidence](../../docs/qualification/dec29/cm5-fleet-restart/).

### Move a stopped v3 quorum job

The Linux host tool defaults to this two-map, six-worker profile.
Fence the coordinator and every worker first. Disable independent
restarts and confirm no other copy can be started. Retain the current
external policy floor, issuer, identities, executable pins and shader
separately. Use trusted, private paths owned by the operator. The
destination parent must already exist with mode 0700. Choose fresh
paths for the stream and destination outside the source directory.

```sh
set -euC
umask 077
make GUEST_OS=none build-cm5-checkpoint
tool=_build/cargo/debug/agentos-checkpoint
/usr/bin/timeout 30 "$tool" export "$job" "$source" >"$stream"
# Record the digest printed on stderr after a successful export.
# On the receiving end use that independently authenticated pin.
/usr/bin/timeout 30 "$tool" import "$job" "$pin" "$destination" <"$stream"
```

Use the enrolled 64-character lowercase hex job ID. Protect the stream
as workload data in transit and at rest. Bind the pin to this job and
recovery attempt via a trusted channel. A digest supplied alongside
untrusted bytes cannot authenticate their origin or freshness. Point
`CM5_CHECKPOINT` at the new directory, retain `CM5_CHECKPOINT_JOB` and
the latest independent `CM5_CRL_STATE`, and obtain fresh one-use grants
only after confirming fencing. Keep the original offline. If interrupted,
check for publication before retrying. Quarantine any abandoned hidden
staging directory. On an uncertain sync or start, keep both copies fenced
until storage and quorum records have been reconciled.

See [the cross-filesystem test](../../docs/qualification/dec29/cm5-checkpoint-stream/)
for the wire layout, limits and reproduction.
In deployment, confirm fencing of the old coordinator and workers
before issuing new grants. Never infer fencing from loss of contact.

### Move a stopped v4 quorum job

Follow the same fencing, pin delivery and private storage procedure as
[v3](#move-a-stopped-v3-quorum-job). Use the v4 option on **both** ends
for an existing two-map `members.quorum.v4` job.

```sh
set -euC
umask 077
make GUEST_OS=none build-cm5-checkpoint
tool=_build/cargo/debug/agentos-checkpoint
/usr/bin/timeout 30 "$tool" --v4 export "$job" "$source" >"$stream"
# Obtain the pin independently from the successful export.
/usr/bin/timeout 30 "$tool" --v4 import "$job" "$pin" "$destination" <"$stream"
```

The tool preserves the enrolled wire profile. A mismatched profile,
mixed directory or renamed roster fails closed. Do not use transfer
to upgrade or downgrade a job. Keep `CM5_FINISH_ACK=1` and
`CM5_CRL_SYNC=1` on the coordinator and workers and use fresh v4
grants for the same job. Retain the issuer's
[coordinator policy](#pin-the-signed-list-at-coordinator-admission)
and [worker policy](#pin-both-worker-lists) requirements.

Even when every tile is present, require a new completion exchange.
Check the coordinator process exit and masks. For six confirmed slots
expect exit 0, `finish_confirmed=63` and `finish_unconfirmed=0`.
With exit 3, preserve the results and reconcile the missing slots
before any regrant. Do not infer a stopped worker from a missing reply.
See the [v4 transfer tests](../../docs/qualification/dec29/cm5-confirm-transfer/).

### Move a stopped native six-map job

For the authenticated AArch64 seL4 stencil fixture, follow the same
[fencing and storage procedure](#move-a-stopped-v3-quorum-job). Select
`--native-v4` at **both** Linux gateway hosts for a v4 quorum job.

```sh
set -euC
umask 077
make GUEST_OS=none build-cm5-checkpoint
tool=_build/cargo/debug/agentos-checkpoint
timeout 30 "$tool" --native-v4 export "$job" "$source" >"$stream"
# Independently authenticate the successful export pin before import.
timeout 30 "$tool" --native-v4 import "$job" "$pin" "$destination" <"$stream"
```

Retain current policy independently. Reprovision the authenticated
links and issue fresh v4 permits after fencing. The roster name is
shared with two-map v4 jobs. Select the workload from trusted launch
configuration, since a roster alone cannot identify the tile layout.
Verify all six maps, coordinator exit and the completion masks,
including signed retirement for idle boards. See the
[native recovery tests](../../docs/qualification/dec29/cm5-native-transfer/).

### Deliver a fenced checkpoint over SSH

Use the same export and fencing procedure as above. The
[restricted receiver](../../docs/qualification/dec29/cm5-ssh/)
accepts `cm5-import-v1` for delivery and `cm5-verify-v1` for readback.
Both require a session without a terminal. The destination operator supplies the expected job, digest,
absolute new path and profile through a fixed server-side command.
Use the existing v3 default, `--v4` or `--native-v4` consistently.
Never substitute text from the SSH request into the forced command.

For example, in an isolated lab use an unprivileged account with one
restricted sender key, public-key authentication only, forwarding,
PTY and user rc disabled, and a private 0700 parent directory. Keep
this account independent of administrative SSH and cluster credentials.
Set the following forced command with literal, independently checked
values for JOB, SHA256 and the new destination. Use shell-safe absolute
paths. The receiver must already have the binary from
`make GUEST_OS=none build-cm5-checkpoint`.

```text
ForceCommand /usr/bin/timeout -k 2 30 /opt/agentos/agentos-checkpoint --native-v4 receive JOB SHA256 /srv/cm5/incoming/NEW_JOB
```

On the sender use a private key and a dedicated known-hosts file with
the destination public key verified independently. Set target to the
trusted account and host. Set receipt and expected to new private files.

```sh
set -euC
umask 077
printf 'cm5-stored-v1 %s %s\n' "$job" "$pin" >"$expected"
/usr/bin/timeout -k 3 45 /usr/bin/ssh -F /dev/null -T -oBatchMode=yes \
    -oIdentityAgent=none -oIdentitiesOnly=yes -i "$key" \
    -oStrictHostKeyChecking=yes -oGlobalKnownHostsFile=/dev/null \
    -oUserKnownHostsFile="$known" "$target" cm5-import-v1 <"$stream" >"$receipt"
cmp "$expected" "$receipt"
```

Require successful SSH exit and the exact receipt. The receiver sends
it after importing and syncing the destination. A disconnect or missing
receipt can follow a successful rename. Keep both copies fenced. On
the same pinned endpoint, use new private output files and an empty
request body to [check the published data](../../docs/qualification/dec29/cm5-reconcile/).

```sh
printf 'cm5-verified-v1 %s %s\n' "$job" "$pin" >"$check_expected"
timeout -k 2 40 ssh -T -F /dev/null -oBatchMode=yes -oIdentitiesOnly=yes \
    -oIdentityAgent=none -i "$key" -oStrictHostKeyChecking=yes \
    -oGlobalKnownHostsFile=/dev/null -oUserKnownHostsFile="$known" \
    "$target" cm5-verify-v1 </dev/null >"$check_receipt" &&
    cmp "$check_expected" "$check_receipt"
```

Require both commands to succeed. A match confirms the current export
under the receiver's lock. It cannot establish which attempt wrote it
or whether parent sync succeeded during import. A failure leaves the outcome unknown.
Never overwrite or automatically retry a
published checkpoint. Remove temporary receiver access before regrant.
The receipt proves neither source fencing nor authority to run the job.

### Sync after an interrupted checkpoint publication

If a connection died during publication and no storage error is known,
the destination operator can request [a fresh sync](../../docs/qualification/dec29/cm5-sync/).
Keep the job fenced and the directory tree private and stationary.
Disable the sender key. On the same unprivileged receiver account use
a separate recovery key with the same restrictions and replace the
forced command with the following, using the original pinned values.

```text
ForceCommand /usr/bin/timeout -k 2 30 /opt/agentos/agentos-checkpoint --native-v4 sync JOB SHA256 /srv/cm5/incoming/NEW_JOB
```

Allow enough open descriptors for every checkpoint file and two
directories in addition to stdin, stdout and stderr. Use fresh private
output paths and the pinned host key from the transfer.

```sh
set -euC
umask 077
printf 'cm5-synced-v1 %s %s\n' "$job" "$pin" >"$sync_expected"
/usr/bin/timeout -k 3 45 /usr/bin/ssh -T -F /dev/null -oBatchMode=yes \
    -oIdentitiesOnly=yes -oIdentityAgent=none -i "$recovery_key" \
    -oStrictHostKeyChecking=yes -oGlobalKnownHostsFile=/dev/null \
    -oUserKnownHostsFile="$known" "$target" cm5-sync-v1 </dev/null >"$sync_receipt"
cmp "$sync_expected" "$sync_receipt"
```

Require successful exit and exact receipt. This confirms a fresh
digest match and successful sync calls. It cannot establish the
outcome of the original call or repair prior writeback errors. If the
storage system reports an error, keep both copies fenced, investigate
the storage and recover from a known good copy on healthy media.
Revoke recovery access before issuing any new grant.

## Reserving six boards atomically

The optional [issuer tool](../../xtask/src/cm5_reservation.rs) prepares
one etcdctl v3 transaction for a **fresh** Linux v4 job with finish
confirmations and the same pinned CRL on all participants. Run
`make GUEST_OS=none build-cm5-reserve`. Use the existing v4 startup,
job scope, private credentials, worker profiles and policy checks.
Replace the seven individual issuer grant writes with this transaction.
All issuers sharing these resources must follow the same protocol.
Keep legacy grant writers and independently issued recovery grants
off this pool. An operator with direct write access can bypass it.

Use a private request following [this disposable example](../../docs/qualification/dec31/cm5-atomic/fixture/reservation.json).
Supply lowercase hex only. Use fresh issuer-generated 32-byte job and
16-byte epoch values. Tenant and stable inventory board IDs are 32 bytes
each. Coordinator and leaf values are SHA256 of the respective DER leaf
certificates. The crl field is SHA256 of the exact authenticated DER list.
Slots are ordered 0 through 5. Verify the CA, job, software, resources and
physical inventory independently before issuance. A logical board ID
must stay fixed through certificate rotation. The tool validates shape
and uniqueness. It cannot discover boards, authorize a tenant or
authenticate a manifest supplied by an untrusted scheduler.

Provision the following on a durable authenticated quorum using a
separate inventory administrator. Do not attach leases.

* `cm5/pool/inventory/BOARD` holds its approved worker leaf.
* `cm5/pool/quota/TENANT` holds the literal `six-v4` for one concurrent
  six-board allocation. Other or missing values refuse new requests.

The dedicated trusted issuer needs compare/read rights over its inputs,
grant keys, start keys and pool metadata. Give it writes to the seven
specific grant keys, the six `cm5/pool/board/BOARD` entries, the single
`cm5/pool/tenant/TENANT` entry and `cm5/pool/job/JOB`. Only a separate
fencing authority may write `cm5/pool/fence/JOB`. Grant that authority
read access to this exact fence and its corresponding `cm5/pool/job/JOB`
for the conditional assertion below. Never give the issuer
write access to inventory, quotas, fences or starts. Keep the existing
exact-key worker and coordinator permissions. Use a new private directory
and allocation-specific credentials. On the trusted issuer host, with
endpoint set to the approved HTTPS voter URL, run in Bash

```sh
set -euC
umask 077
tool=_build/cargo/debug/agentos-cm5-reserve
"$tool" id < request.json > allocation.id
"$tool" reserve < request.json > reserve.txn
timeout -k 2 12 env -i ETCDCTL_API=3 "$(command -v etcdctl)" \
    --endpoints="$endpoint" --command-timeout=6s --insecure-transport=false \
    --cacert=member.crt --cert=issuer.crt --key=issuer.key \
    txn < reserve.txn > reserve.reply
```

Check both exit status and the complete response. For etcdctl 3.5.16
a successful reservation returns SUCCESS followed by fifteen OK results.
A failed comparison can exit zero with FAILURE. Never interpret silence,
a partial reply or a timeout as permission to launch or retry. Stop
distribution and reconcile by a consistent quorum read of the job,
holds, grants and starts. Preserve the request and receipts. The tool
itself only generates text. Keep the input and transaction files immutable
through submission. Use fresh paths even after a failed command.

Reservation compares all inventory entries, quota, empty holds, grants,
starts, fence and unused job ID before writing the active job record,
six board holds, tenant hold and seven grants atomically. The allocation
ID binds every field in slot order. Existing workers still check their
own grant and consume a one-use start. An allocation does not make
seven processes start simultaneously.

* Before any start, `cancel` with the original request compares every
  hold and grant and all seven missing starts before releasing. A racing
  successful start blocks cancellation. An earlier cancellation removes
  the grants and prevents starts.
* After even one start, keep capacity occupied across timeouts, crashes
  and partitions. Stop new launches, revoke launch access and independently
  fence all seven participants and their writable resources. Maintain
  exclusion through retirement. Only then may the fencing authority
  [record the fence](#record-an-independent-fence).
  Use `retire` with the original request and issuer credentials. The
  recorded assertion cannot itself stop a process or a machine.
* Submit either release transaction as above with fresh files. Expect
  SUCCESS, one OK and fourteen deletion counts of one. Both operations
  leave a terminal job record and retain any starts. Keep the ledger
  intact. A changed hold, lost response, stale snapshot or ambiguous
  fence requires operator reconciliation. Never clear a hold on expiry.

[Mixed QEMU evidence](../../docs/qualification/dec31/cm5-atomic/) covers
one software pool. Whole-board admission does not enforce local CPU or
memory budgets, GPU isolation, board identity, or automatic recovery.

### Record an independent fence

After independently stopping all possible writers and blocking new launches,
use the fencing identity on the trusted operator host. Check the job and
allocation ID against the exclusion record. For the original allocation
use the original request. For a replacement use `record-fence-resumed`
and the exact committed handoff JSON, including all earlier transitions.
Keep exclusion in force throughout the next transfer or retirement.

```sh
set -eu
umask 077
attempt=$(mktemp -d)
"$tool" record-fence <request.json >"$attempt/fence.txn"
/usr/bin/timeout -k 2 12 env -i ETCDCTL_API=3 "$(command -v etcdctl)" \
    --endpoints="$endpoint" --command-timeout=6s --insecure-transport=false \
    --cacert=member.crt --cert=fencer.crt --key=fencer.key \
    txn <"$attempt/fence.txn" >"$attempt/reply"
printf 'SUCCESS\n\nOK\n' | cmp - "$attempt/reply"
```

The transaction requires the exact active ID. The original requires
an absent fence. Each successor requires its immediate predecessor's
ID in the fence. A repeat fails even if the first submission succeeded.
On any ambiguity keep dispatch stopped and reconcile both keys against
the authenticated quorum and independent exclusion record. Never delete
the fence or retry with a blind put. A delayed put could overwrite a
newer assertion. The trusted fencing identity still has direct write
access to that one key. Neither etcd nor this command enforces physical
exclusion. See the [mixed fleet checks](../../docs/qualification/jan02/cm5-fence/).

### Reconcile an uncertain fence submission

Keep dispatch stopped and independent exclusion in force. From the same
trusted operator environment, use a fresh directory, the same authenticated
quorum and the exact request submitted above. For a replacement, set
`suffix=-resumed` and `input=handoff.json` for the committed transition.

```sh
set -eu
umask 077
attempt=$(mktemp -d)
suffix=
input=request.json
"$tool" "inspect-fence$suffix" <"$input" >"$attempt/read.txn"
/usr/bin/timeout -k 2 12 env -i ETCDCTL_API=3 "$(command -v etcdctl)" \
    --endpoints="$endpoint" --command-timeout=6s --insecure-transport=false \
    --cacert=member.crt --cert=fencer.crt --key=fencer.key \
    txn <"$attempt/read.txn" >"$attempt/reply"
"$tool" "check-inspect-fence$suffix" "$attempt/reply" <"$input"
```

`observed-fence-record ID` means that one read-only snapshot matched both
the active job and the recorded assertion. Verify the ID against the
independent exclusion record. A saved reply alone cannot prove freshness,
who submitted the assertion or whether writers have stopped. Use the
existing conditional handoff or retirement transaction for any transition.
On any error keep the holds and fence intact and investigate. The check
uses the [existing fencer permissions](../../docs/qualification/jan02/cm5-inspect-fence/).

To rehearse [a lost write reply](../../docs/qualification/jan02/cm5-fence-cut/)
in a disposable mixed QEMU fleet, use
`make GUEST_OS=none qualification-cm5-fleet-fence-cut CM5_LAB="$(mktemp -d)"`
with the mixed-fleet prerequisites. The test interrupts only its private
client connection. It checks both the initial assertion and the eighth
successor against independent reads. Keep the test lab private.

### Check an uncertain reservation before any start

After a lost reply, keep dispatch stopped. Use the original immutable
request and an authenticated, linearizable read from the same quorum.
Use a new private directory for every attempt. The following assumes
the same tool, endpoint and certificates as above. Leave stderr separate.
Replace both `inspect` and `check-inspect` with `inspect-resumed` and
`check-inspect-resumed` for a transfer, using the original handoff JSON.

```sh
set -eu
umask 077
attempt=$(mktemp -d)
"$tool" inspect < request.json > "$attempt/query"
timeout -k 2 12 env -i ETCDCTL_API=3 "$(command -v etcdctl)" \
    --endpoints="$endpoint" --command-timeout=6s --insecure-transport=false \
    --cacert=member.crt --cert=issuer.crt --key=issuer.key \
    txn < "$attempt/query" > "$attempt/reply"
"$tool" check-inspect "$attempt/reply" < request.json
```

Both transaction branches read the job. The success branch requires its
active allocation ID, exact grants, board and tenant holds, enrolled
leaves, quota, fence and absence of all seven current starts. For a
transfer it also requires the source fence, seven original starts and
the exact recovery start history. A paused quota alone can cause FAILURE while the
same active ID is returned. Check the complete reply with the tool.

`observed-unstarted` reports one point in time. This check cannot
authenticate a saved reply, detect replay, prevent later starts or
establish fencing. Trust the operator, fresh files and authenticated
etcdctl invocation together. Any failure leaves the outcome unresolved.
Keep exclusion, reconcile conflicting or started jobs separately and
never infer permission to resubmit, free boards or launch from a saved
reply. See the [mixed fleet evidence](../../docs/qualification/dec31/cm5-inspect/).

### Recover the participant mask

Before moving the current fence, use the same private, authenticated
procedure above with `inspect-starts` and `check-inspect-starts` on the
original reservation. For a resumed allocation use `inspect-starts-resumed`
and `check-inspect-starts-resumed` on the exact committed handoff. Keep
the complete etcdctl 3.5.16 simple output in a fresh file. Stop on any
command failure. Never parse a job ID from the failure branch as success.

The issuer reads the seven start keys and job in one transaction. It
checks the active allocation and the same prerequisites as inspection,
allowing each current start to be absent or at version one. The checker
emits JSON with `allocation`, `epoch`, `started_coordinator` and
`started_workers`. Bit i represents slot i in the request (0 through 5).
A set bit records consumption of a one-use grant. It says nothing about
whether the process ran, finished or still owns anything. The query
does not expose nonce values or validate their contents.

Use the observation to prepare the prior step of a recovery request.
A later start can invalidate the mask. Independently exclude old owners,
verify the checkpoint and require the existing atomic transfer to match
all starts. A mismatch requires investigation. Never clear a start to
make a retry succeed. A saved reply cannot establish freshness or its
own origin. This assumes trusted storage administrators and no deletion
and recreation of start keys. See [mixed fleet results](../../docs/qualification/jan01/cm5-starts/).

### Lost cancellation reply

For an original reservation only, keep dispatch stopped. Repeat the
authenticated read procedure above with `inspect-cancelled` and
`check-inspect-cancelled` on the original request in a fresh private
directory. Only `observed-cancelled ID` confirms the cancelled job,
absent fence, seven absent starts, and all fourteen holds and grants
absent together. A matching cancelled ID on FAILURE is inconclusive,
including after board reuse. Preserve exclusion and investigate. Do
not replay the cancellation or clear another job's keys.

This snapshot cannot detect deleted starts or a rolled-back store.
It grants no permission to launch or reuse a job ID. A resumed job
requires fencing and retirement. See the
[cancellation trial](../../docs/qualification/jan01/cm5-cancel/).

### Lost retirement reply

For a lost `retire` reply, repeat the read-only procedure above with
`inspect-retired` and `check-inspect-retired`. For `retire-resumed` use
`inspect-retired-resumed` and `check-inspect-retired-resumed` with the
same final handoff JSON. Use a fresh private directory every time.

Only `observed-retired ID` confirms the matching retired job and fence
with all six board holds, the tenant hold and seven grants absent at
the inspection revision. Starts remain consumed. The check does not
validate inventory, quota or start history. A later allocation may
already hold a board. In that case even a matching retired ID comes
back on the FAILURE branch. Leave the outcome unresolved, preserve
exclusion and investigate through the operator. Never retry a release,
clear another allocation or authorize a launch from an inspection.
See the [quorum results](../../docs/qualification/jan01/cm5-terminal/).

### Fenced checkpoint handoff

A fresh allocation can resume on the same six boards and leaf
identities. Keep the allocation active. Follow the exclusion procedure
above for the source and preserve its fence. Verify the v4 signed exchanges,
roster, tile payloads and exact export digest through import before
issuing a new epoch. Preserve the original request under `source` in
the [handoff request](../../docs/qualification/dec31/cm5-handoff/fixture/handoff.json).
Supply a fresh 16-byte `epoch`, the SHA256 of the new authenticated DER
list in `crl` and the export SHA256 in `checkpoint`, all lowercase hex.
Workers retain the original local list and check the delivered list.

Generate `handoff-id` and `resume` with the same CLI and private files.
Submit the latter as a single issuer transaction as above. It compares
the source fence, active record, holds, grants, inventory, quota, all
original starts, the recorded recovery starts and seven absent target starts. SUCCESS replaces the
active ID, seven holds and seven grants in place. Verify the committed
ID and all grants before launching replacements. On FAILURE or a lost
reply inspect the quorum and preserve exclusion. Another retirement
or resume may have won. Never issue individual grants as a fallback.

After stopping and independently fencing the replacements, have the
fencing authority use `record-fence-resumed` with that handoff. Submit
`retire-resumed` using the same handoff request. Retain all epochs'
start records. See [the mixed restart trial](../../docs/qualification/dec31/cm5-handoff/).

#### A second or later coordinator loss

Keep `source` identical to the original reservation. Starting with the
last committed handoff request, append its top-level `epoch`, `crl` and
`checkpoint` as one object to the end of `previous` (an array in commit
order, empty or omitted at the first handoff). Replace those three
top-level fields with the new values. Use the same commands. See the
[second request](../../docs/qualification/dec31/cm5-repeat/final/repeat.json)
and [failure tests](../../docs/qualification/dec31/cm5-repeat/).

Fence the immediately preceding allocation using its own handoff ID.
Keep every earlier epoch excluded. Preserve the coordinator policy floor
independently of the checkpoint. Validate the delivered list against it
and the original local worker list separately. Require seven absent target
starts and all seven original starts. By default every recovery also
requires all seven starts before the next transfer.

If a replacement coordinator started but lost workers during startup,
fence all its processes and writable resources first. Read the six worker
start keys from the trusted quorum. Set `started_workers` on that entry
in `previous` to the sum of 1 << i for each started slot i (0 through 5).
Omitting the field means 63. See the [request with slots 0–2](../../docs/qualification/dec31/cm5-partial/final/repeat.json)
and [interrupted recovery](../../docs/qualification/dec31/cm5-partial/).
For a partial set, verify no new work and carry forward exactly the same
checkpoint bytes and digest. Preserve the mask on all later transfers.
The transaction requires version one for the coordinator and each observed
worker, zero for every other worker. Never create missing starts. If the
comparison fails, inspect the committed state and reconcile before retrying.
An earlier release can win the race. Partial original launches remain unsupported.

If a replacement was committed but **no participant started**, first
exclude any delayed coordinator, workers and writable resources, and
independently fence that allocation by its handoff ID. Verify no new
work, retain the exact input checkpoint and record both
`"started_coordinator": false` and `"started_workers": 0` in its
[history entry](../../docs/qualification/jan01/cm5-unstarted/final/unstarted.json).
Omitting the coordinator flag means true. False requires an explicit
zero worker mask. The transfer compares all seven starts to version zero
in the same transaction as the grant replacement. The successor ID
distinguishes this case from a started coordinator with zero workers.
Keep both fields on subsequent transfers. Key absence alone cannot
prove shutdown or protect against deletion or rollback of quorum state.

For this one case the issuer can generate the next request. After
confirming the committed predecessor, excluding delayed launches and
writable resources, and verifying the same checkpoint and still-current
revocation list, select a fresh 32-character lowercase hex epoch.
Use a new private output directory. Keep the original request.

    umask 077
    attempt=$(mktemp -d)
    "$tool" retry-unstarted "$epoch" < committed.json > "$attempt/next.json" &&
        "$tool" resume < "$attempt/next.json" > "$attempt/transfer.txn"

The command is offline. It cannot fence a predecessor or determine
whether any participant started. Submit only after the independent
fence is recorded. Require a successful transfer and fresh inspection
as above. Never treat a generated request as committed. If the list
has changed, use the reviewed handoff procedure with current policy.
Never infer a missing start from an unavailable quorum.

The issuer bounds the history at eight transfers per job to bound request
and transaction size. The [eight-transfer run](../../docs/qualification/jan01/cm5-eight/)
exercises seven unstarted replacements. Chains with active or partially
started replacements have live coverage through two transfers. At the
limit keep the reservation fenced until
retirement. Never shorten history to reuse a job or epoch.

## One start per issuer epoch on Linux

Use this optional profile when trusted coordinators with independent
checkpoint directories compete for the same job. See the
[loopback trial](../../docs/qualification/dec26/cm5-quorum/).
An independent issuer generates a unique random job ID (32 bytes) and
epoch (16 bytes), both encoded in lowercase hex. Never recycle either.
Provision an authenticated etcd 3.5 quorum with client certificate
authentication, RBAC and durable storage. Only the issuer may update
`cm5/JOB/grant`. Write the literal value `new-EPOCH` for first enrollment
or `resume-EPOCH` for a fenced restart, substituting the hex strings.
Give each contender read access to the exact grant and read/write
access to only its authorized `cm5/JOB/start/EPOCH` key. Keep admin
credentials off the coordinators.

Set CM5_PERMIT_DIR to an owned private directory (0700) provisioned by
a trusted operator. Install etcdctl (tested with 3.5.16) as
`./etcdctl` there, with server trust anchor member.crt and the
contender's client.crt and private client.key. Protect executable,
credentials and all ancestor directories from replacement. Write one
ASCII line to `grant` with JOB, EPOCH and IPv4:port separated by single
spaces and terminated by LF. The endpoint must match the server cert.
For transferred checkpoints use the optional policy binding below.
Use the existing signed CM5_CRL, independent CM5_CRL_STATE and
CM5_CHECKPOINT settings. Set CM5_CHECKPOINT_JOB to `new` initially
and the exact JOB on restart. Keep the members.quorum.v2 roster
(members.quorum.v3 with CM5_CRL_SYNC=1) with
the tiles. Other profiles cannot resume it.

Use the same list delivery mode on every restart. Each signed roster
name is also its checksum domain. An older deployment that used a v2
filename for a synchronized job lacks this distinction. Fence its
participants and enroll a fresh job with a new ID and empty directories.
Do not rename the old roster or reuse its tiles under a new profile.
The independent coordinator revision file stays named crl.v2.

#### Pin the signed list at coordinator admission

If the issuer requires an exact startup policy, append a single space
and the literal `crl` before LF in the coordinator's local grant file.
No digest is supplied by that file. Worker grants use a separate
[optional selector](#pin-both-worker-lists). Compute the lowercase SHA-256 hex digest H over
the exact signed DER bytes from the issuer's authoritative copy. Do
not accept the job archive or a contender's disk as the authority for H.
For the synchronized v3 profile the issuer writes `new-EPOCH-crl-H` or
`resume-EPOCH-crl-H` to `cm5/JOB/grant` without a trailing LF. For v4
append the same `-crl-H` suffix to the versioned coordinator value. For example,
prepare the values privately before provisioning with the existing
authenticated issuer and supervisor.

```sh
set -euC
umask 077
digest=$(sha256sum <"$signed_der")
digest=${digest%% *}
printf '%s %s %s crl\n' "$job" "$epoch" "$endpoint" >"$private/grant"
printf 'resume-%s-crl-%s' "$epoch" "$digest" >"$private/issuer-value"
```

These are two separate outputs for two destinations. Keep both in
sync. The coordinator appends the digest of its verified in-memory list
to the grant comparison in the one-use transaction. An older binary
rejects the extra field. Removing it cannot match the pinned quorum
value. Never issue a fallback grant for the same epoch.

Each contender still needs a separate trusted policy directory. A valid
newer signed list can advance that local floor before quorum rejects
the start. If the CA issued conflicting lists at one number, quarantine
that copy and obtain a higher authorized revision before retrying.
Keep the current revocation checks during execution. The grant covers
startup only. See the [v3 recovery test](../../docs/qualification/dec29/cm5-start-policy/).

Run `make GUEST_OS=none qualification-cm5-quorum CM5_LAB="$(mktemp -d)"`
with the [combined test prerequisites](../../docs/qualification/dec27/cm5-combined/)
to exercise both protocols.

Before listening the coordinator compares the issuer value and absence
of the start key in one transaction and writes a random nonce on success.
A missing response can mean the transaction committed. Preserve the key,
stop and independently fence every potential owner and its workers,
check the latest checkpoint and revocation state, then issue a fresh
epoch. If enrollment never finished, retire the job and start fresh.
Never delete a start key to retry. Changing the grant cannot stop an
existing process. A voter timeout, partition or elapsed time cannot
authorize failover. The fixed endpoint can deny service despite a
healthy majority elsewhere.

This assumes trusted binaries and operators, consistent provisioning
and intact quorum history. A malicious writer can delete a start key.
Restoring stale quorum data can also defeat exclusion. The profile
does not fence ongoing I/O, transfer a seL4 capability, coordinate CRL
replication or guarantee exactly-once side effects.

### Quorum admission before native QEMU boot

Run `make -j6 GUEST_OS=none qualification-cm5-native-quorum CM5_LAB="$(mktemp -d)"`
with the authenticated Ethernet prerequisites, etcd and etcdctl 3.5.16
on PATH and a filesystem supporting O_TMPFILE. Use a fresh directory
for each attempt. The qualification creates its own three local voters
and disposable identities. It races two authenticated launchers for a
new job using local signed revocation lists and six native Arm CPU
children. Only the admitted coordinator opens a listener. Its existing
30-second join window now includes board bootstrap. A slow boot can
spend the grant without completing enrollment.

The launcher and the coordinator share a trusted Linux host. The
launcher provisions the boards after reading the start and port from
its coordinator log. That log is local synchronization, never a remote
credential. The regular native fault tests still run independently
without a quorum. See the [trial and limits](../../docs/qualification/dec27/cm5-native-permit/).
Use `make GUEST_OS=none qualification-cm5-native-quorum-replay` to
check the recorded signed tile exchange and a substituted public key.
Replay does not run the election or restart a job.

### Native gateway job and launch binding (v3)

Use a fresh private CM5_LAB for each build. The native quorum and
restart targets [require launch configuration](../../docs/qualification/dec28/cm5-strict/)
for both roles. Each needs CM5_CRL, CM5_CRL_SYNC=1 and CM5_CRL_STATE.
Workers also need CM5_WORKER_PERMIT_DIR. Coordinators require CM5_PERMIT_DIR,
CM5_CHECKPOINT and CM5_CHECKPOINT_JOB. A missing or empty value aborts
before socket setup. Existing content and permission checks still apply.

The [bound gateway](../../docs/qualification/dec28/cm5-native-limits/)
uses the same workload contract as the Linux fleet with the smaller
native stencil dimensions. Refresh gateway pins before use. Run
`make GUEST_OS=none qualification-cm5-native-limits CM5_LAB="$(mktemp -d)"`
with the native quorum prerequisites in a private lab. Only the
separate limit-coordinator issues invalid requests. Keep this binary
and its credentials confined to that lab. Run
`make GUEST_OS=none qualification-cm5-native-limits-replay` to check
the recorded signed startup exchanges, refusals and corrupted copies.

The standalone signed diagnostic target builds a different gateway with
CM5_GATEWAY_DIAGNOSTIC. It can access a board without enrollment and
rejects permit and policy directory settings. Both targets write a file
named `native-auth/gateway`. Keep separate directories, verify the executable
against a trusted digest before launch and never supply operational
board sockets or credentials to diagnostics.

The [finish authorization test](../../docs/qualification/dec28/cm5-board-finish/)
pauses diagnostic gateway zero after receiving finish, then changes
its local policy. Run
`make GUEST_OS=none qualification-cm5-board-finish CM5_LAB="$(mktemp -d)"`
with the authenticated Arm QEMU prerequisites. The packet checker
expects the revoked link to end at the last tile reply. The other
five links must include a signed finish exchange. Use
`make GUEST_OS=none qualification-cm5-board-finish-replay` for the
archived comparison. Keep the pause-enabled binary in its private lab.

The Linux gateway shares each command's 30-second budget across input,
board socket I/O, replay checks and TLS delivery. Bound startup uses
the first policy deadline. Diagnostic startup has its own 30 seconds.
A stalled partial response expires even when bytes keep arriving. A full
send queue or short write ends the session immediately. Treat any lost
reply as an unknown execution outcome. Rebuild and repin gateways.
See the [board deadline experiment](../../docs/qualification/dec28/cm5-board-clock/).

On Arm virt, the linked parent waits up to two guest seconds for its
child to signal. A timeout ends that board's participation after local
teardown. Rebuild the board image and update its digest. Run
`make GUEST_OS=none qualification-cm5-tile-timeout CM5_LAB="$(mktemp -d)"`
to test the [signed failure and retry](../../docs/qualification/dec28/cm5-child-deadline/).
Keep the fault image private. The coordinator can retry pure work.
Do not infer exclusive storage ownership from a timeout.

The Arm virt Ethernet image now shares one 10 ms per second child
scheduling context across probes and replacement tiles on each board.
Keep each board in one trust domain and restrict its diagnostic serial
stream to the operator. Rebuild and repin the image and live verifier
together. Run `make GUEST_OS=none qualification-cm5-native-budget-replay`
to inspect the [budget experiment](../../docs/qualification/dec28/cm5-native-budget/).
The serial records are local evidence and carry no remote attestation.

The authenticated lab launcher waits for all six boards to finish
their probes and checks the owning QEMU process on each private
UART connection before issuing any board link keys. Keep QEMU in
the foreground as a direct child of the launcher. A supervisor that
forks a different listener will fail this Linux peer check.
Run `make GUEST_OS=none qualification-cm5-uart-identity CM5_LAB="$(mktemp -d)"`
to exercise [socket substitution, disappearance and interrupted delivery](../../docs/qualification/dec28/cm5-uart-identity/).
Discard the entire cohort after any provisioning failure.

Two private QEMU
fixtures deliberately give board 2 too much CPU. Run
`make GUEST_OS=none qualification-cm5-tile-startup CM5_LAB="$(mktemp -d)"`
to check refusal before provisioning. Use `qualification-cm5-tile-excess`
with a fresh lab to check a signed failure and retry during a job.
Never deploy either fault image. The [captures and replay](../../docs/qualification/dec28/cm5-budget-refusal/)
include the original partially provisioned run.

The [response checks](../../docs/qualification/dec28/cm5-response-revoke/)
cover an early completion and four corrupt header fields. Rebuild and
repin the Arm image. Run `make GUEST_OS=none qualification-cm5-tile-responses
CM5_LAB="$(mktemp -d)"` for five independent pairs of six-board jobs.
Use `make GUEST_OS=none qualification-cm5-tile-responses-replay` for
the public signed captures. Each failure stops the affected board
after revocation. The coordinator retries the pure tile on a peer.

The Ethernet gateway recomputes each stencil result before copying any
reply data. A mismatch ends that worker's session. Refresh gateway pins
after rebuilding. The [signed value test](../../docs/qualification/dec28/cm5-signed-value/)
uses a private diagnostic lab. Run
`make GUEST_OS=none qualification-cm5-signed-value CM5_LAB="$(mktemp -d)"`
with the authenticated Arm QEMU prerequisites. The fault image changes
one output byte before signing. Never use it for normal jobs. Replay
the saved pre-fix, control and retry captures with
`make GUEST_OS=none qualification-cm5-signed-value-replay`.

To exercise the same fault with one-use grants and checkpoint recovery,
run `make GUEST_OS=none qualification-cm5-native-barrier CM5_LAB="$(mktemp -d)"`.
This diagnostic target requires the native quorum prerequisites. It
must refuse map six before restarting with fresh grants. Replay the
[archived captures](../../docs/qualification/dec28/cm5-barrier/) with
`make GUEST_OS=none qualification-cm5-native-barrier-replay`.

### Quorum recovery with finish confirmation

For [wire v4](../../docs/qualification/dec28/cm5-quorum-confirm/), set
`CM5_FINISH_ACK=1` with signed policy synchronization on the coordinator
and all six scoped gateways. Provision fresh policy directories with a
single `worker.quorum.v4` marker using the same three lines as v3 below.
Use a fresh `members.quorum.v4` roster. Never rename a marker or roster
to upgrade. The trusted issuer writes the following values without LF.

| Key | Authorized value |
| --- | --- |
| `cm5/JOB/grant` | `new-v4-EPOCH` or `resume-v4-EPOCH` |
| `cm5/worker/ID/grant` | `worker-v4-EPOCH-SERVER-JOB` |

Keep the existing start keys and permissions. The epoch must be fresh
across wire versions. An unscoped worker permit cannot authorize v4.
For rollback, fence the job, restore the previous binaries and matching
policy and checkpoint directories, and issue fresh grants for that
version. A failed acknowledgement never renews a start.

Run `make GUEST_OS=none qualification-cm5-quorum-confirm CM5_LAB="$(mktemp -d)"`
with the native restart prerequisites. The same interruption controls
apply. Run only one fixture with this job ID at a time. With a final-map
cut, slots without remaining work refuse finish. The coordinator exits 3
when any slot is unconfirmed. The harness checks that exit and the
expected masks against the captured exchanges. A passing harness can
therefore include an intentionally incomplete shutdown.

### Quorum recovery with wire v3

The native quorum and restart targets provision six
[`worker.quorum.v3` profiles](../../docs/qualification/dec28/cm5-job-scope/).
Follow the v2 worker provisioning procedure with a single marker named
`$CM5_CRL_STATE/worker.quorum.v3`. Write ID, SERVER and JOB in order,
each exactly 64 lowercase hex digits followed by LF. JOB is the trusted
coordinator job ID. Issue `worker-v3-EPOCH-SERVER-JOB` without LF at
`cm5/worker/ID/grant`. Use the coordinator's 32-hex-digit epoch for all
six workers. Retain the existing per-worker start keys and permissions.
Fence old launches before upgrading, keep revocation state, replace old
markers, refresh executable pins and start a new epoch. Native one-use
starts reject v1 and v2 markers. The mixed Linux fleet also requires v3.

The TLS hello program field carries SHA-256 of the concatenated ASCII
JOB and EPOCH without separators. The gateway has no shader. The
coordinator independently derives the same scope from its own grant,
checks the digest and returns its 96 scope bytes after the four-byte
welcome version. The worker requires an exact match. A mismatch after
grant consumption requires a fresh epoch. Scope stays out of saved tile
identities so a freshly authorized restart can reuse completed work.

#### Pin both worker lists

For a scoped v3 worker, append a single space and `lists` before LF
in the local grant file. Use the enrollment ID and the endpoint from
the trusted supervisor. Keep the three-line enrollment marker unchanged.
At `cm5/worker/ID/grant` the issuer must require
`worker-v3-EPOCH-SERVER-JOB-lists-LOCAL-RECEIVED` without LF.
LOCAL and RECEIVED are 64 lowercase hex digits each. Hash the exact
signed DER bytes, first for the operator's current list and second
for the previously delivered list. The latter can be newer. Obtain
both from trusted policy history independently of the worker backup.
For a v4 enrollment use `worker-v4` in place of `worker-v3` and keep
the v4 completion and marker requirements. Keep the literal selector
and both digests. Use one version consistently across the job.

Prepare the local file and issuer value in a new private staging directory.
Use the existing authenticated issuer to authorize that value only
after fencing any earlier owner. Do not grant the worker write access
to the grant key.

```sh
set -euC
umask 077
local_hash=$(sha256sum <"$operator_der")
received_hash=$(sha256sum <"$received_der")
printf '%s %s %s lists\n' "$id" "$epoch" "$endpoint" >"$private/grant"
printf 'worker-v3-%s-%s-%s-lists-%s-%s' "$epoch" "$server" "$job" \
  "${local_hash%% *}" "${received_hash%% *}" >"$private/issuer-value"
```

The worker verifies the retained lists and current operator input
before deriving both digests. The one-use transaction requires the
exact issuer value even if someone removes the local selector. Keep
the [coordinator pin](#pin-the-signed-list-at-coordinator-admission)
and the per-map checks. A later list can supersede the startup snapshot.
On a mismatch reconcile both lists with the issuer. A timeout cannot
establish that the epoch is unused. Never retry on a weaker grant.
See [mixed Linux v3 evidence](../../docs/qualification/dec29/cm5-worker-lists/).

#### Gateway startup

Each gateway consumes its own grant,
authenticates the pinned coordinator over TLS and exchanges its hello.
After verifying the first signed policy, the gateway probes the board
and rechecks the session before acknowledging readiness. The three-second
hello and 30-second policy deadlines are unchanged. A
[pin mismatch](../../docs/qualification/dec28/cm5-native-peer/)
spends the grant without opening a board socket. Fence the failed
worker and issue a fresh epoch before retrying. Workers synchronize
signed revocation lists. The checkpoint includes `members.quorum.v3`. Resume
uses new grants for all six workers after local teardown. Run these
targets sequentially on one host because the fixture uses a fixed job
ID even with separate lab directories. Concurrent runs can fail with
an active job conflict. Use
`make GUEST_OS=none qualification-cm5-native-bind-replay` to check the
[bound capture](../../docs/qualification/dec28/cm5-native-bind/) and
mutations of epoch, slot and policy acknowledgements offline.

### Require v4 and pinned policy on the native gateway

Build the host-side authenticated Ethernet gateway in a fresh private
directory. This profile is for the QEMU Arm virt stencil lab.

```sh
set -eu
umask 077
lab=$(mktemp -d)
make GUEST_OS=none build-cm5-pinned-gateway CM5_AUTH=1 CM5_LAB="$lab"
sha256sum "$lab/native-auth/gateway-pinned"
```

Pin the approved executable in the supervisor. The gateway requires
`CM5_FINISH_ACK=1`, `CM5_CRL_SYNC=1` and the existing native quorum
configuration. Follow the [coordinator](#pin-the-signed-list-at-coordinator-admission)
and [worker](#pin-both-worker-lists) provisioning procedures. The
coordinator requires the literal selector `crl` and workers require
`lists`. The issuer must append the corresponding hashes to the v4
grant values. An older unpinned backup fails locally even if the
issuer has also been restored. Never give an older executable access
to current credentials. Isolate each launch's private working directory.
The gateway creates its first signed packet capture exclusively there.

The worker selector binds the operator list in effect at start and
the last successfully delivered list **before** the next distribution.
That delivered revision must cover the operator revision. Derive both
from independent trusted history. Do not grant an epoch using values
read only from the recovered machine. Reconcile ambiguous delivery
before regranting. Keep the coordinator and six executable pins stable
across recovery, since tile digests include that profile. For upgrades,
fence the old processes, retain authoritative policy history and start
a new job. Do not edit checkpoint digests.

Run `qualification-cm5-native-lists` with the
[rotation and recovery procedure](../../docs/qualification/dec29/cm5-native-lists/).
Only the lab coordinator named `coordinator-cut` injects the checkpoint
crash in this test. Keep it separate from the pinned worker build.

### Restart after a native tile save

With the same prerequisites and a fresh lab directory, run
`make -j6 GUEST_OS=none qualification-cm5-native-restart CM5_LAB="$(mktemp -d)"`.
This test build enables a coordinator crash immediately after the first
checkpoint publication. The launcher reaps the old processes before a
second coordinator tries the same job. The early attempt must fail.
After a fresh resume grant the replacement boots six new boards with
new link keys, verifies the saved result and distributes the 143
remaining tiles. Reusing the grant must also fail.

The [first trial](../../docs/qualification/dec27/cm5-native-restart/)
covers the default map-one interruption. Use
`make GUEST_OS=none qualification-cm5-native-restart-replay` to check
that trial offline.

Select `CM5_RESTART_MAP=1` through `6` and `CM5_RESTART_AFTER=1` through
`24` on the live Make command. Both default to 1. The coordinator
dies immediately after syncing that many tiles in the selected map.
The cut counts completed saves in arrival order. The local
test issuer checks every saved payload and its signed exchange before
granting restart. The launcher provisions the completed map count on
the private bootstrap UART. The worker still uses absolute signed map
numbers. Build launcher, gateways and board image together.

Run `make GUEST_OS=none qualification-cm5-native-later-replay` to
verify [all six captures](../../docs/qualification/dec27/cm5-later/)
and the wrong-map, wrong-slot and damaged-tile controls. This lab
exercises the first durable tile of each map.

To force a gap, use `CM5_RESTART_MAP=5 CM5_RESTART_AFTER=12`.
This case stops gateway 2 after a signed reply for offset 192 and
before TLS delivery. The replacement must compute that range again.
On map six, setting the count to 23 leaves one assignment. Setting
it to 24 leaves none. Unassigned boards in the final map are parked
and refuse a signed work probe and a finish probe. A fully saved job
still verifies all six maps before the coordinator reports success.
With finish confirmation enabled, the gateway follows the refused END
with a separate signed RETIRE control. Only an idle parked parent
can accept it. Rebuild and pin the gateway and board together, fence
older processes and issue fresh credentials. Run
`make GUEST_OS=none qualification-cm5-retire-replay` to check
[signed retirements](../../docs/qualification/dec28/cm5-retire/).
The historical v4 archive retains its original unconfirmed masks.
Use `make GUEST_OS=none qualification-cm5-native-sparse-replay` to check
the [partial and complete checkpoints](../../docs/qualification/dec27/cm5-sparse/).
These tests do not establish arbitrary interruption coverage or
physical fencing.

For a second coordinator failure in the same map, set
`CM5_RESTART_AGAIN` to a cumulative count above `CM5_RESTART_AFTER`
and at most 24. For example, add `CM5_RESTART_AGAIN=20` to the map-five
gap case. The second coordinator restores 12 tiles from that map,
saves eight more and dies. A third coordinator needs a new permit.
Run `make GUEST_OS=none qualification-cm5-native-twice-replay` with
jq to verify the [three signed histories](../../docs/qualification/dec27/cm5-twice/).
The live command requires a new private CM5_LAB for each run.

To lose the second coordinator in a later map, use a map number and
the number of saves in that map. For example, set `CM5_RESTART_MAP=5`,
`CM5_RESTART_AFTER=12` and `CM5_RESTART_AGAIN=6/4`. The replacement
must finish the other 12 tiles in map five and save four in map six
before the next crash. The third coordinator restores 124 tiles and
computes 20. Counts restart at one in each map. The slash form requires
a strictly later map. A bare count still selects the original map.

Run `make GUEST_OS=none qualification-cm5-native-cross-replay` to verify
the [three cross-map runs](../../docs/qualification/dec27/cm5-cross/)
and the wrong-map and short-tile controls offline.

Local Linux MPI qualification requires procfs with
`/proc/thread-self/children` in the current PID namespace. Run
`make GUEST_OS=none test-cm5-cleanup` to force a timeout with six
detached children. The local subreaper checks for remaining descendants
after launcher exit. It cannot recover remote ranks or survive SIGKILL.

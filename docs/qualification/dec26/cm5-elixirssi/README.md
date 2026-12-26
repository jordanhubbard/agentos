# What the ElixirSSI prototype establishes

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Upstream source at 49bf27f](https://github.com/jordanhubbard/ElixirSSI/tree/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi) ·
[agentOS pool](../../../../tools/cm5-pool/README.md)

## One job interface

The useful abstraction for six CM5s is an ordered parallel map. A client
submits an array or render region once. Individual transforms need only
their index and input. The scheduler owns placement, retry and assembly.
A sequential computation still occupies one machine.

| ElixirSSI observation | Decision for agentOS |
|---|---|
| [Sched](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/sched.ex) interleaves free slots by load and reevaluates capacity on dispatch. | Keep dynamic tiles. Require authenticated admission before any placement. Only eligible workers may run the requested transform. |
| A stopped peer can leave an item with an unknown outcome. The default retry budget is three. | Permit retry only for pure computations. Validate job, range and attempt before accepting output. Fence owners of writable state separately. |
| Membership and file names are location independent. The [store](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/store.ex) merges concurrent writes by timestamp. | A replicated name can resolve a file. A last-writer-wins entry alone cannot grant exclusive disk ownership. |
| A named counter restarts from application state. | Treat this as checkpoint recovery. Guest migration also needs CPU, RAM, clock, device and I/O state. |
| Each BEAM reports available CPUs and online schedulers. | Account once for each physical board, then subtract local reservations. Bound CPU, RAM and device queues independently. |

For a render job on Gigabit Ethernet, send tile coordinates and reusable
scene identifiers, keep intermediate buffers on each worker, and gather
the finished tiles by position. Six four-core boards would supply 24
physical cores before reservations. Six VideoCore devices would have
six independent memory and submission paths. The application can see
one result without requiring shared RAM or a single GPU address space.

## Hosted experiments

On one Linux x86-64 host, Elixir 1.20.5, Erlang/OTP 28.5.0.9, four
schedulers per BEAM, loopback distribution only. No target images or
upstream source edits. Use a disposable checkout of the revision above,
a fresh temporary HOME and TMPDIR per run, and a free private EPMD port.

    cd os/ssi
    export MIX_ENV=test ERL_EPMD_ADDRESS=127.0.0.1 ERL_EPMD_PORT=54369
    export ERL_FLAGS='+S 4:4 -kernel inet_dist_use_interface {127,0,0,1}'
    export HOME=$(mktemp -d)
    export TMPDIR="$HOME"
    epmd -address 127.0.0.1 -port "$ERL_EPMD_PORT" &
    pid=$!
    trap 'kill "$pid"' EXIT
    timeout -k 10 150 elixir --name ssi-test@127.0.0.1 -S mix test test/cluster_test.exs --seed 0 --trace

The [unrestricted run](ssi-full.log.gz) passed 8/8 tests. Three BEAM
instances returned 40 ordered squares using all three nodes. A fourth
joined for a different workload, completed work, then stopped. The
test observed 60 total completions. It does not assert a positive retry
count or unique execution. A named counter survived movement and loss
of its new owner. File replication and repair also passed.

With `taskset -c 20-23` before elixir the [first run](ssi-test.log.gz)
passed 7/8. The [test](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/test/cluster_test.exs#L18-L24)
expects 3 × 32 host logical CPUs. The [implementation](https://github.com/jordanhubbard/ElixirSSI/blob/49bf27f4d25fdaf5c148e79451c5ed0c6bafdb53/os/ssi/lib/ssi/cluster.ex#L70-L71)
reported 3 × 4 available CPUs. All three processes shared those same
four CPUs. Neither aggregate measures distinct physical capacity here.

Replacing the test path with test/quorum_test.exs under that affinity
[passed 4/4](ssi-quorum.log.gz). The tests insert absent roster entries
to exercise quorum policy. They do not split a physical network or
establish storage fencing.

## Independent agentOS regression

    VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json timeout -k 10 300 taskset -c 24-31 make qualification-cm5-network CM5_LAB="$(mktemp -d)"

[First build](map.log.gz) lacked spirv-as on PATH. With SPIRV-Tools
2026.1 on PATH [all 16 scenarios](map2.log.gz) passed, including
rejoin, pause, degraded operation, stale results, missing workers and
checkpoint corruption. This uses Linux processes and software Vulkan.
Separate evidence covers [emulated Arm Vulkan](../cm5-arm-vulkan/)
and [signed seL4 CPU work](../cm5-auth/). No physical CM5, VideoCore,
fabric throughput or unrestricted application migration was tested.

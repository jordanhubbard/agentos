# First CM5 worker admission on a cold start

[Issue 516](https://github.com/jordanhubbard/agentos/issues/516) ·
[Criteria](criteria.txt) · [Tools and sources](versions.txt)

The [hosted test](https://github.com/jordanhubbard/agentos/actions/runs/52172853042/job/161331805377)
stopped at the five-second log poll for the first identity denial.
The [coordinator](hosted-root.log) recorded only a port and the
[worker log](hosted-multi.log) was empty. The [same revision on retry](https://github.com/jordanhubbard/agentos/actions/runs/52172853042/job/161337005302)
passed. The original logs cannot identify what delayed the worker.

The [worker](../../../../tools/cm5-pool/network.c) starts TLS only
after the [compute probe](../../../../tools/cm5-pool/launch.c), which
has a 15 s execution limit. The five-second poll included both phases.
The coordinator logs the exact reason before closing a rejected connection.
The [test](../../../../tools/cm5-pool/test_network.c) now waits for the
worker's required exit status 2 and requires exactly one identity
denial and zero joins before starting the valid worker. Production
code, TLS checks, probe and hello deadlines, 30 s admission window
and 165 s test limit are unchanged.

## Tests

A six-second delay immediately before the first invalid worker's
exec reproduced the [same assertion](delay.log.gz), [port only](delay-root.log)
and [empty output](delay-multi.log) with the old test. With the fix
the [delayed suite](after.log.gz) passed all 12 cases including
[the correct rejection](after-root.log). Substituting an untrusted
leaf instead failed the [new assertion](wrong.log.gz) because the
[reason was authentication](wrong-root.log). These faults used
private source copies and the production pool-net. An earlier delay
in the injection-only probe did not exercise this production path.

[Run one](pass1.log.gz), [two](pass2.log.gz) and [three](pass3.log.gz)
each passed 12 cases with fresh credentials and shader caches. These
Linux tests used real TLS on loopback and Mesa software Vulkan.
They establish no VideoCore or physical CM5 result.

```sh
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
for n in 1 2 3
do
  d=$(mktemp -d)
  CM5_LAB="$d/lab" MESA_SHADER_CACHE_DIR="$d/cache" timeout -k 10 240 taskset -c 20-27 make test-cm5-members GUEST_OS=none
done
```

For the delay test, copy mk/qualification.mk and tools/cm5-pool
into a disposable directory preserving the tools subdirectory.
Use test_network.c from 8ef23587 for the baseline and this revision
for the fixed test. In both copies insert the following before the
line declaring int hardware in launch.

```c
if (!strcmp(label, "multi")) sleep(6);
```

Run the same command in each copy with make -f qualification.mk
and a new CM5_LAB. For the negative control start with a fresh
fixed copy and change only the multi launch credential from
many-worker to stranger. Expect exit 2 and reject authentication.

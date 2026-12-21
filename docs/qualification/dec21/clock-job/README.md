# Clock workload and HTTP callback scheduling

See [commands and counter definitions](../../receiver.md#guest-shell-counters-on-direct-migration)
and the [acceptance rules](../../acceptance.md#guest-shell-counters-during-direct-clock-transfers).
Linux test host with separate pairs of AArch64 QEMU virt-10.2 seL4
boards. Each pair transfers a 512 MiB Buildroot guest using a local
three-member quorum and independent storage replicas. Use private
scratch with TMPDIR=/var/tmp and timeout -k 15 530 for each move.
The groups ran concurrently on one host alongside an independent
soak. The sample does not control CPU placement or rejection counts.

[Versions](versions.txt) starts with the repository parent and cached
build base. The [initial overlay](inputs.sha256) covers the harness
used for the clock trials. The [replay checker](checker.sha256) and
[formatting update](format.sha256) supersede those paths for the final
host checks. The initial policy check rejected formatting in two
files. Make format corrected those files without changing behavior.

Receipts retain instance and cut identities, application timestamps,
guest counters and relay intervals. Raw consoles and packet samples
stay on the host. The checks trust controller records. No production
principal gains access to another guest's process counters.

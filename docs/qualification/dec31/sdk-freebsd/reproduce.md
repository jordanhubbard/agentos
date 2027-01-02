# FreeBSD 15.0 Arm serial test

Use Bash on Linux x86-64 with Clang 23.0.0git (f6e4e71f), LLD,
QEMU 10.2.1, libarchive, xorriso and Ubuntu AAVMF. See [identities](identities)
for the input media, firmware and observed binaries. Debug paths affect
binary hashes. Set iso, code and vars to the absolute DVD, AAVMF_CODE.fd
and pristine AAVMF_VARS.fd paths. Set src to the absolute Daemonarchy
checkout at 18113c341a622a1105dcb52f69864b170390fdf1. Compare [blobs](blobs.tsv)
with git hash-object for those files. No plugin object participates.

    set -e
    umask 077
    cd "$(mktemp -d)"
    mkdir root bin
    bsdtar -xf "$iso" -C root usr/include usr/lib lib
    CXX=(clang++ --target=aarch64-unknown-freebsd15.0 --sysroot="$PWD/root" -std=c++17 -pthread -I"$src")
    "${CXX[@]}" -c "$src"/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
    for f in system/visual/davisual_test system/visual/gfx_test sdk/visual/examples/sample_host; do
        "${CXX[@]}" -fuse-ld=lld -static *.o "$src/$f.cpp" -o bin/${f##*/}
    done
    file bin/*
    xorriso -as mkisofs -quiet -R -o tests.iso bin
    cp "$vars" vars4.fd
    /usr/bin/timeout --foreground -k 5 480 qemu-system-aarch64 -machine virt -cpu cortex-a72 -accel tcg -m 2048 -smp 2 \
        -drive if=pflash,format=raw,readonly=on,file="$code" \
        -drive if=pflash,format=raw,file=vars4.fd -nic none -display none -monitor none -serial stdio \
        -device virtio-scsi-pci,id=scsi \
        -drive file="$iso",if=none,id=dvd,media=cdrom,format=raw,readonly=on \
        -device scsi-cd,drive=dvd,bootindex=1 \
        -drive file=tests.iso,if=virtio,format=raw,readonly=on 2>&1|tee console4.log

Select vt100. The DVD installer received a tiny terminal and exited to
login in this run. Log in as root on this isolated live DVD, or use its
Shell option if available. Use sh. Wait for each prompt. The sample
switches input modes and can consume queued keystrokes.

    sh
    stty rows 24 cols 80
    uname -a
    mount -t cd9660 -o ro /dev/vtbd0 /mnt
    cd /mnt
    sha256 *
    ./davisual_test </dev/null; echo VISUAL=$?
    ./gfx_test </dev/null; echo GRAPHICS=$?
    before=$(stty -g); TERM=vt100 ./sample_host; echo PLAIN=$?
    test "$before" = "$(stty -g)"; echo RESTORE=$?
    TERM=xterm-256color ./sample_host; echo COLOR=$?

Press q once the scene appears. Then run the following on the disposable
serial console. Keep the entire timeout and recovery command on one line.

    test "$before" = "$(stty -g)"; echo COLOR_RESTORE=$?
    TERM=xterm-256color timeout -f -s TERM 1 ./sample_host; echo TERM_RC=$?; test "$before" = "$(stty -g)"; echo SAME=$?; stty "$before"; test "$before" = "$(stty -g)"; echo RECOVER=$?
    printf '\033[0m\033[?25h'
    cd /
    umount /mnt && shutdown -p now

Check the guest hashes against the host builds. Expect zero for both
suites, both normal sample exits and their restoration comparisons. The
interruption returned 124, comparison 1 and recovery 0. Check the serial
record for the actual verdicts even when tee exits successfully.

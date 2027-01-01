# Standalone, offline portability check. Only use trusted, local inputs.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -euo pipefail -c
.PHONY: check
check:
	@umask 077
	: "$${DAVISUAL:?}" "$${DVD:?}" "$${AAVMF:?}" "$${LAB:?}"
	here=$$PWD
	mkdir "$$LAB"
	cd "$$LAB"
	echo '{"passed":false}' >result.json
	mkdir -p src/system/visual src/sdk/visual/examples
	while read -r file hash; do
		cp "$$DAVISUAL/$$file" "src/$$file"
		test "$$(git hash-object "src/$$file")" = "$$hash" || { echo "mismatch $$file"; exit 1; }
	done <"$$here/../../dec31/usb-full/sdk/blobs.tsv"
	cp "$$AAVMF"/AAVMF_{CODE,VARS}.fd .
	sed -n 's|dep/usr/share/AAVMF/||p' "$$here/../../dec21/installer/firmware.sha256" | sha256sum --strict -c -
	echo "e9888362093d7d78911773340b39880657199cc69d955c59a0dfff40447d50d4  $$DVD" | sha256sum -c -
	mkdir sys
	xorriso -osirrox on -indev "$$DVD" -extract /usr/include sys/usr/include -extract /usr/lib sys/usr/lib -extract /lib sys/lib -extract /boot boot
	flags=(--target=aarch64-unknown-freebsd15.0 --sysroot="$$PWD/sys" -pthread)
	mkdir -p fs/{etc,tmp,dev,sbin} esp/EFI/BOOT esp/boot/kernel
	clang++ "$${flags[@]}" -std=c++17 -Isrc -O1 -c src/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
	for f in system/visual/davisual_test system/visual/gfx_test sdk/visual/examples/sample_host; do
		clang++ "$${flags[@]}" -std=c++17 -Isrc -O1 -static -fuse-ld=lld *.o "src/$$f.cpp" -o "fs/$${f##*/}"
	done
	sed 's|#include <pty.h>|#include <sys/types.h>\n#include <sys/ioctl.h>\n#include <libutil.h>|' "$$here/../../dec31/install-menu/terminal.c" >terminal.c
	clang "$${flags[@]}" -Wall -Werror -static -fuse-ld=lld terminal.c -lutil -o fs/terminal
	clang "$${flags[@]}" -Wall -Werror -static -fuse-ld=lld "$$here/init.c" -o fs/sbin/init
	chmod 755 fs fs/{dev,etc,sbin,*test,sample_host,terminal}
	echo '/dev/cd0 / cd9660 ro 0 0' >fs/etc/fstab
	cp boot/loader.efi esp/EFI/BOOT/BOOTAA64.EFI
	cp -r boot/{defaults,lua,loader.rc,device.hints} esp/boot/
	cp boot/kernel/kernel esp/boot/kernel/
	printf '%s\n' 'console="efi,comconsole"' 'autoboot_delay="-1"' 'vfs.root.mountfrom="cd9660:/dev/cd0"' >esp/boot/loader.conf
	truncate -s 128M boot.raw
	mformat -i boot.raw -F ::
	mcopy -s -i boot.raw esp/* ::/
	xorriso -as mkisofs -R -V SDKTEST -o test.iso fs
	sha256sum boot/kernel/kernel fs/{sbin/init,*test,sample_host,terminal} >programs.sha256
	timeout -k 5 100 qemu-system-aarch64 -machine virt,accel=tcg -cpu cortex-a72 -m 1536 \
	  -display none -monitor none -serial stdio -nic none -no-reboot \
	  -drive if=pflash,format=raw,readonly=on,file=AAVMF_CODE.fd \
	  -drive if=pflash,format=raw,snapshot=on,file=AAVMF_VARS.fd \
	  -device virtio-scsi-pci,id=h -drive if=none,id=d,readonly=on,format=raw,file=test.iso \
	  -device scsi-cd,drive=d -drive if=none,id=boot,format=raw,file=boot.raw,snapshot=on \
	  -device virtio-blk-pci,drive=boot,bootindex=1 </dev/null >serial.log 2>&1
	tr -d '\r' <serial.log >lines
	grep -Fx 'FreeBSD 15.0-RELEASE releng/15.0-n280995-7aedc8de6446 GENERIC arm64' lines
	for f in davisual_test gfx_test sample_host terminal; do
		grep -Fx "SDK /$$f uid=65534" lines
		grep -Fx "SDK /$$f status=0" lines
	done
	grep -Fx 'davisual_test: all passed' lines
	grep -Fx 'gfx_test: all passed' lines
	grep -Fx 'plain matches 74 bytes' lines
	grep -Ex 'bytes=[1-9][0-9]{2,} sent=1 status=0 restored=1' lines
	grep -Fx 'SDK suite PASS' lines
	echo '{"passed":true,"os":"FreeBSD 15.0","arch":"arm64","physical":false}' >result.json

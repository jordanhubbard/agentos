# Run only in a new private scratch directory created by xtask.
here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
firmware := https://raw.githubusercontent.com/raspberrypi/firmware/65b6a5a78b5b8e9e9f1832ade0bb8749bca72c98/boot
fetch := curl -fsSL --max-time 300 --retry 2
export SOURCE_DATE_EPOCH := 1720396800
export CROSS_COMPILE := aarch64-linux-gnu-
.PHONY: all
all:
	mkdir fw
ifdef ARM_INPUTS
	cp "$(ARM_INPUTS)/sdk.tar.gz" "$(ARM_INPUTS)/boot.tar.gz" .
	set -e; for f in LICENCE.broadcom bcm2712-rpi-5-b.dtb fixup4.dat start4.elf; do cp "$(ARM_INPUTS)/fw/$$f" fw/; done
else
	$(fetch) https://github.com/seL4/microkit/releases/download/2.3.1/microkit-sdk-2.3.1-linux-x86-64.tar.gz -o sdk.tar.gz
	$(fetch) https://codeload.github.com/u-boot/u-boot/tar.gz/refs/tags/v2024.07 -o boot.tar.gz
	set -e; for f in LICENCE.broadcom bcm2712-rpi-5-b.dtb fixup4.dat start4.elf; do $(fetch) "$(firmware)/$$f" -o "fw/$$f"; done
endif
	sha256sum -c $(here)inputs.sha256
	tar xf sdk.tar.gz
	tar xf boot.tar.gz
	$(MAKE) -C u-boot-2024.07 rpi_arm64_defconfig
	cd u-boot-2024.07 && scripts/config -e USE_BOOTCOMMAND --set-str BOOTCOMMAND 'if fatload mmc 0:1 0x10000000 agentos.img; then go 0x10000000; fi' -d TOOLS_MKEFICAPSULE -d TOOLS_LIBCRYPTO -d TOOLS_PYLIBFDT
	$(MAKE) -C u-boot-2024.07 olddefconfig
	$(MAKE) -C u-boot-2024.07 -j4
	@set -e; for t in rpi5b_2gb qemu_virt_aarch64; do \
	  $(MAKE) -f $(here)probe.mk SDK=$(CURDIR)/microkit-sdk-2.3.1 TARGET=$$t OUT=$(CURDIR)/$$t; \
	done
	cp u-boot-2024.07/u-boot.bin rpi5b_2gb/agentos.img $(here)config.txt fw/
	test -f fw/agentos.img && test -s fw/u-boot.bin
	test ! -e pi.raw && test ! -L pi.raw && truncate -s 96M pi.raw
	printf 'label: dos\nlabel-id: 0x414f5335\nstart=2048, type=c, bootable\n' | sfdisk pi.raw
	mformat -i pi.raw@@1048576 -F -v AGENTOS -H 2048 -N 0x414f5335 ::
	mcopy -i pi.raw@@1048576 fw/* ::
	sfdisk --verify pi.raw
	mkdir readback
	set -e; for f in fw/*; do n=$${f#fw/}; mcopy -i pi.raw@@1048576 "::$$n" "readback/$$n"; done
	diff -r fw readback
	tail -c +1048577 pi.raw > fat.bin
	fsck.fat -n fat.bin
	sha256sum fw/* microkit-sdk-2.3.1/board/rpi5b_2gb/debug/elf/sel4.elf microkit-sdk-2.3.1/board/qemu_virt_aarch64/debug/elf/sel4.elf > inputs-built.sha256

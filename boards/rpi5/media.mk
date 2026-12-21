# Run only in a new private scratch directory created by xtask.
here := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))
firmware := https://raw.githubusercontent.com/raspberrypi/firmware/65b6a5a78b5b8e9e9f1832ade0bb8749bca72c98/boot
fetch := curl -fsSL --max-time 300 --retry 2
export SOURCE_DATE_EPOCH := 1720396800
export CROSS_COMPILE := aarch64-linux-gnu-
# Build the default command from the exact image for this board. Read
# one extra byte so a valid prefix with an appended suffix is rejected.
# Args: source dir, payload dir, interface, load address, prelude, delay.
define configure_loader
	set -eu; image=$(2)/agentos.img; test -s $$image; \
	size=$$(stat -c %s $$image); test $$size -le 16777216; \
	length=$$(printf %x $$size); limit=$$(printf %x $$((size+1))); \
	sum=$$(sha256sum $$image); digest=$${sum%% *}; \
	jump='go $(4)'; \
	if test "$(3)" = mmc; then \
	  grep -Fx CONFIG_ENV_VARS_UBOOT_RUNTIME_CONFIG=y $(1)/.config; \
	  jump='if test x$$board_rev_scheme:$$board_rev = x1:0x17; then echo AOS Pi 5B selected; go $(4); else echo AOS board refused; fi'; \
	fi; \
	cmd='$(5)if fatload $(3) 0:1 $(4) agentos.img '$$limit'; then if test x$$filesize = x'$$length'; then if hash -v sha256 $(4) $$filesize '$$digest'; then echo AOS payload matched; '"$$jump"'; else echo AOS hash refused; fi; else echo AOS length refused; fi; else echo AOS FAT load refused; fi'; \
	cd $(1); scripts/config -e USE_BOOTCOMMAND --set-str BOOTCOMMAND "$$cmd" \
		-e CMD_HASH -e SHA256 -e HASH_VERIFY --set-val BOOTDELAY $(6) \
		-d ENV_IS_IN_FAT -d ENV_IS_IN_FLASH -e ENV_IS_NOWHERE -d USE_PREBOOT \
		-d TOOLS_MKEFICAPSULE -d TOOLS_LIBCRYPTO -d TOOLS_PYLIBFDT; \
	$(MAKE) olddefconfig; grep -Fx "CONFIG_BOOTCOMMAND=\"$$cmd\"" .config; \
	for opt in CMD_HASH SHA256 HASH_VERIFY ENV_IS_NOWHERE; do grep -Fx "CONFIG_$$opt=y" .config; done; \
	grep -Fx '# CONFIG_USE_PREBOOT is not set' .config
endef
.DEFAULT_GOAL := all
.PHONY: all admission
admission: all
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
	@set -e; for t in rpi5b_2gb qemu_virt_aarch64; do \
	  $(MAKE) -f $(here)$(if $(filter admission,$(MAKECMDGOALS)),admission,probe).mk SDK=$(CURDIR)/microkit-sdk-2.3.1 TARGET=$$t OUT=$(CURDIR)/$$t; \
	done
	$(MAKE) -C u-boot-2024.07 rpi_arm64_defconfig
	$(call configure_loader,u-boot-2024.07,rpi5b_2gb,mmc,0x10000000,,2)
	$(MAKE) -C u-boot-2024.07 -j4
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
	# Exercise the partition and FAT loader on virt. Keep the firmware
	# and disposable test disks separate from the Pi handoff.
	mkdir virtboot
	tar xf boot.tar.gz -C virtboot --strip-components=1
	$(MAKE) -C virtboot qemu_arm64_defconfig
	$(call configure_loader,virtboot,qemu_virt_aarch64,virtio,0x70000000,virtio scan; ,-2)
	$(MAKE) -C virtboot -j4

# Only after the ordinary FAT checks. The original U-Boot has already
# been copied to evidence. Rebuild the virt loader for the port payload.
.PHONY: port-boot
port-boot:
	$(call configure_loader,virtboot,port,virtio,0x70000000,virtio scan; ,-2)
	$(MAKE) -C virtboot -j4

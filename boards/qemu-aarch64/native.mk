# Only in fresh private scratch. QEMU virt, never a Pi firmware image.
export SOURCE_DATE_EPOCH := 1720396800
export CROSS_COMPILE := aarch64-linux-gnu-
image := 0ca9e54050190c6075ea4e3eb70eca87149f1324073a1f380383d065d94b69e3
loader := 31c2f873a748ef6cc2937867191c9afc8ecc832fbe0c59c1d2aa5b30d3afde09
archive := b7f6137acc89e4a939075600de3a04cc3a8602fa936194c27bd9a14005bc61fd
# Read one extra byte to detect suffixes. Sizes are hexadecimal.
check = if fatload virtio 0:1 $(1) $(2) $(3); then if test x$$filesize = x$(4); then if hash -v sha256 $(1) $$filesize $(5); then echo AOS $(2) matched;
refuse := else echo AOS hash refused; fi; else echo AOS size refused; fi; else echo AOS load refused; fi
ifeq ($(managed),1)
# The local managed build supplies both hashes. Only PCI is bootable.
image := $(managed_image)
loader := $(managed_loader)
isize := $(managed_isize)
imax := $(managed_imax)
lsize := $(managed_lsize)
lmax := $(managed_lmax)
isolate := -d VIRTIO_MMIO
else
isize := 6f1d18
imax := 6f1d19
lsize := 15b80
lmax := 15b81
endif
boot = virtio scan; $(call check,0x48000000,native.img,$(imax),$(isize),$(image)) $(call check,0x50000000,loader.elf,$(lmax),$(lsize),$(loader)) setenv autostart yes; bootelf -p 0x50000000; $(refuse); $(refuse)

all:
	printf '%s  %s\n' $(image) agentos.img $(loader) loader.elf $(archive) boot.tar.gz | sha256sum -c -
	mkdir virtboot
	tar xf boot.tar.gz -C virtboot --strip-components=1
	$(MAKE) -C virtboot qemu_arm64_defconfig
	set -eu; cmd='$(boot)'; cd virtboot; \
	scripts/config -e USE_BOOTCOMMAND --set-str BOOTCOMMAND "$$cmd" \
	  -e CMD_HASH -e SHA256 -e HASH_VERIFY --set-val BOOTDELAY -2 \
	  -d ENV_IS_IN_FAT -d ENV_IS_IN_FLASH -e ENV_IS_NOWHERE -d USE_PREBOOT \
	  -d TOOLS_MKEFICAPSULE -d TOOLS_LIBCRYPTO -d TOOLS_PYLIBFDT $(isolate); \
	$(MAKE) olddefconfig; grep -Fx "CONFIG_BOOTCOMMAND=\"$$cmd\"" .config; \
	grep -Fx CONFIG_ENV_IS_NOWHERE=y .config
	$(MAKE) -C virtboot -j4
ifeq ($(managed),1)
	grep -Fx '# CONFIG_VIRTIO_MMIO is not set' virtboot/.config
endif
	cp virtboot/u-boot.bin armvirt.bin
	test ! -e armvirt.raw && test ! -L armvirt.raw && truncate -s 96M armvirt.raw
	printf 'label: dos\nlabel-id: 0x414f5341\nstart=2048, type=c, bootable\n' | sfdisk armvirt.raw
	mformat -i armvirt.raw@@1048576 -F -v AOSVIRT -H 2048 -N 0x414f5341 ::
	mcopy -i armvirt.raw@@1048576 loader.elf ::loader.elf
	mcopy -i armvirt.raw@@1048576 agentos.img ::native.img
	sfdisk --verify armvirt.raw

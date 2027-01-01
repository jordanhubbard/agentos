# Private diagnostic source kit. Run from a fresh, verified extraction.
.PHONY: rebuild
rebuild:
	@set -eu; umask 077; test -z "$${AGENTOS_BUNDLE_SIGNING_KEY-}$${AGENTOS_MOK_SIGNING_KEY-}"; \
	sha256sum --strict --quiet -c inputs.sha256; \
	mkdir build cargo-home; git -C src init -q --template=; \
	export CARGO_HOME="$$PWD/cargo-home" CARGO_NET_OFFLINE=true; \
	export MICROKIT_SDK="$$PWD/sdk" SEL4_SDK="$$PWD/sdk"; \
	$(MAKE) -C src build TARGET_ARCH=x86_64 GUEST_OS=none AGENTOS_REMAP_PATHS=1 AGENTOS_PC99_MARKER=1 PC99_ADMIT_SKIP=0 PC99_ADMIT=0 PC99_IPC=1 PC99_RECYCLE=0 PC99_SURVIVE=1 PC99_REVOKE=1; \
	grep -Fx '#define AOS_BOOT_MANIFEST_DEV_SIGNED 1' src/_build/x86_64_generic/boot_manifest_pubkey.h; \
	mkdir -p build/boot/grub; \
	cp sdk/board/x86_64_generic/release/elf/sel4_32.elf build/boot/; \
	llvm-objcopy --strip-debug src/_build/x86_64_generic/root_task.elf build/boot/root_task.elf; \
	sed 's/set gfxpayload=1024x768x32,auto/set gfxpayload=1920x1080x32,1024x768x32,auto/' src/boot/iso/boot/grub/grub.cfg >build/boot/grub/grub.cfg; \
	cd build; export TZ=UTC SOURCE_DATE_EPOCH=1720396800; \
	grub-mkstandalone -O x86_64-efi --locales= --fonts= -o agentos-pc99.efi \
		boot/grub/grub.cfg=boot/grub/grub.cfg boot/sel4_32.elf=boot/sel4_32.elf boot/root_task.elf=boot/root_task.elf; \
	truncate -s 66M agentos-pc99.raw; \
	sgdisk -n 1:2048:+64M -t 1:ef00 -U 101e2307-5510-42d4-8f80-bcaddd0479d2 \
		-u 1:b821a989-3b23-43f7-aea8-7a8c90957033 agentos-pc99.raw; \
	esp=agentos-pc99.raw@@1048576; \
	mformat -i "$$esp" -N 0x414f5335 -T 131072 -F ::; \
	mmd -i "$$esp" ::/EFI ::/EFI/BOOT; \
	mcopy -i "$$esp" agentos-pc99.efi ::/EFI/BOOT/BOOTX64.EFI; \
	sgdisk -v agentos-pc99.raw; \
	dd if=agentos-pc99.raw of=esp.fat bs=1M skip=1 count=64 status=none; \
	sha256sum --strict -c ../pc-rebuild.sha256

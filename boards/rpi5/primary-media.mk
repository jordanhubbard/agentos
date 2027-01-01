# SPDX-License-Identifier: BSD-2-Clause
# Run only inside the fresh primary lab. No changes to the source kit.
include $(REPO)/boards/rpi5/media.mk
.PHONY: primary-media
primary-media:
	cp "$(ARM_LINK_BUILD)/boot.tar.gz" .
	grep '  boot.tar.gz$$' "$(here)inputs.sha256" | sha256sum --strict -c -
	mkdir virtboot
	tar xf boot.tar.gz -C virtboot --strip-components=1
	$(MAKE) -C virtboot qemu_arm64_defconfig
	$(call configure_loader,virtboot,qemu_virt_aarch64,virtio,0x70000000,virtio scan; ,-2)
	$(MAKE) -C virtboot -j4
	tar xf boot.tar.gz
	$(MAKE) -C u-boot-2024.07 rpi_arm64_defconfig
	$(call configure_loader,u-boot-2024.07,rpi5b_2gb,mmc,0x10000000,,-2)
	$(MAKE) -C u-boot-2024.07 -j4
	@set -eu; export TZ=UTC; \
	for board in qemu_virt_aarch64 rpi5b_2gb; do \
	  disk=$$board.raw; cp "$(ARM_LINK_BUILD)/pi.raw" "$$disk"; \
	  grep '  pi.raw$$' "$(here)rebuild.sha256" | sed "s/  pi.raw$$/  $$disk/" | sha256sum --strict -c -; \
	  volume="$$disk@@1048576"; mdel -i "$$volume" ::agentos.img; \
	  mcopy -i "$$volume" "$$board/agentos.img" ::agentos.img; \
	  if test "$$board" = rpi5b_2gb; then \
	    mcopy -o -i "$$volume" u-boot-2024.07/u-boot.bin ::u-boot.bin; \
	    mcopy -i "$$volume" ::u-boot.bin "$$board/installed.bin"; \
	    cmp u-boot-2024.07/u-boot.bin "$$board/installed.bin"; \
	  fi; \
	  mcopy -i "$$volume" ::agentos.img "$$board/installed.img"; \
	  cmp "$$board/agentos.img" "$$board/installed.img"; \
	  tail -c +1048577 "$$disk" >"$$board/fat.bin"; fsck.fat -n "$$board/fat.bin"; \
	done; \
	cp qemu_virt_aarch64.raw bad.raw; cp qemu_virt_aarch64/agentos.img bad.img; \
	printf BAD! | dd of=bad.img conv=notrunc status=none; \
	! cmp -s bad.img qemu_virt_aarch64/agentos.img || exit 1; \
	mcopy -o -i bad.raw@@1048576 bad.img ::agentos.img
	sha256sum qemu_virt_aarch64.raw rpi5b_2gb.raw bad.raw virtboot/u-boot.bin u-boot-2024.07/u-boot.bin */agentos.img >media.sha256

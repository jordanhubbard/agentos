# SPDX-License-Identifier: BSD-2-Clause
# Pi and QEMU source build in private scratch. Reuse the pinned loader policy.
include boards/rpi5/media.mk
.PHONY: source-disk
source-disk:
	@set -eu; for board in admission virt; do \
	  report=$$board/report.txt; \
	  test "$$(grep -cx '# CNode Details' "$$report")" = 1; \
	  test "$$(grep -cx '# Architecture Specific Details' "$$report")" = 1; \
	  sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$$report" > "$$board.caps"; \
	  cmp boards/rpi5/admission.caps "$$board.caps"; \
	done
	tar xf boot.tar.gz
	$(MAKE) -C u-boot-2024.07 rpi_arm64_defconfig
	$(call configure_loader,u-boot-2024.07,admission,mmc,0x10000000,,2)
	$(MAKE) -C u-boot-2024.07 -j4
	cp u-boot-2024.07/u-boot.bin admission/agentos.img boards/rpi5/config.txt fw/
	test ! -e pi.raw && test ! -L pi.raw && truncate -s 96M pi.raw
	printf 'label: dos\nlabel-id: 0x414f5335\nstart=2048, type=c, bootable\n' | sfdisk pi.raw
	# The published FAT records SOURCE_DATE_EPOCH in UTC-07 local time.
	TZ=UTC7 mformat -i pi.raw@@1048576 -F -v AGENTOS -H 2048 -N 0x414f5335 ::
	TZ=UTC7 mcopy -i pi.raw@@1048576 fw/* ::
	sfdisk --verify pi.raw
	mkdir readback
	mcopy -i pi.raw@@1048576 '::*' readback/
	diff -r fw readback
	tail -c +1048577 pi.raw > fat.bin
	fsck.fat -n fat.bin
	# Sibling reader used by the preparation host, never copied into pi.raw.
	mkdir virtboot
	tar xf boot.tar.gz -C virtboot --strip-components=1
	$(MAKE) -C virtboot qemu_arm64_defconfig
	$(call configure_loader,virtboot,virt,virtio,0x70000000,virtio scan; ,-2)
	$(MAKE) -C virtboot -j4

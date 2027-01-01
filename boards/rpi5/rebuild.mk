# SPDX-License-Identifier: BSD-2-Clause
# Standalone entry point for the verified private Pi source archive.
.DEFAULT_GOAL := rebuild
.PHONY: check-inputs rebuild
check-inputs:
	sha256sum --strict -c sources.sha256
	cd inputs && sha256sum --strict -c ../boards/rpi5/inputs.sha256

rebuild: check-inputs
	@mkdir -m 700 build
	/usr/bin/timeout -k 10 900 $(MAKE) -C build -f "$(CURDIR)/boards/rpi5/media.mk" ARM_INPUTS="$(CURDIR)/inputs" admission
	cd build && sha256sum --strict -c ../boards/rpi5/rebuild.sha256
	@set -eu; for board in rpi5b_2gb qemu_virt_aarch64; do \
		report=build/$$board/report.txt; \
		test "$$(grep -cx '# CNode Details' "$$report")" = 1; \
		test "$$(grep -cx '# Architecture Specific Details' "$$report")" = 1; \
		sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$$report" > build/$$board.caps; \
		cmp boards/rpi5/admission.caps build/$$board.caps; \
	done
	@printf '%s\n' '{"passed":true,"pi_boot":false,"cnodes_checked":2}' > build/result.json

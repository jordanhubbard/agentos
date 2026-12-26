SDK_CANDIDATE_BOARDS := qemu_virt_aarch64
SDK_CANDIDATE_VERSION := 2.3.1-agentos-e60776ac-cr2
build-lab:
	@test ! -e "$(SDK_CANDIDATE_DIR)" || \
		{ echo 'SDK_CANDIDATE_DIR must be a fresh directory; previous results are preserved'; exit 1; }
	@mkdir -p "$$(dirname "$(SDK_CANDIDATE_DIR)")"
	@mkdir "$(SDK_CANDIDATE_DIR)"
	git clone --no-hardlinks --no-checkout -- "$(SDK_CANDIDATE_MICROKIT_SOURCE)" "$(SDK_CANDIDATE_DIR)/microkit"
	git -C "$(SDK_CANDIDATE_DIR)/microkit" checkout --detach ec86afdcd662b5976d11d4994acf1b11a2979882
	git clone --no-hardlinks --no-checkout -- "$(SDK_CANDIDATE_SEL4_SOURCE)" "$(SDK_CANDIDATE_DIR)/sel4"
	git -C "$(SDK_CANDIDATE_DIR)/sel4" checkout --detach e60776acc31097ca063806c257f07a3ec05eacf8
	git -C "$(SDK_CANDIDATE_DIR)/sel4" apply "$(SDK_CANDIDATE_REPO)/tools/sdk/patches/sel4-e60776ac-cr2.patch"
	@for board in $(SDK_CANDIDATE_BOARDS); do \
		cache="$(SDK_CANDIDATE_DIR)/microkit/build/$$board/release/sel4/build"; \
		mkdir -p "$$cache" || exit 1; \
		printf '%s\n' 'KernelVerificationBuild:BOOL=OFF' 'KernelDebugBuild:BOOL=OFF' \
			'KernelPrinting:BOOL=OFF' 'KernelIRQReporting:BOOL=OFF' \
			'KernelWcetScale:STRING=$(WCET)' 'KernelColourPrinting:BOOL=OFF' > "$$cache/CMakeCache.txt" || exit 1; \
	done
	cd "$(SDK_CANDIDATE_DIR)/microkit" && "$(SDK_CANDIDATE_PYTHON)" build_sdk.py \
		--sel4 ../sel4 --boards qemu_virt_aarch64 \
		--configs release --gcc-toolchain-prefix-aarch64 aarch64-linux-gnu \
		--skip-tool --skip-initialiser --skip-docs --skip-tar --version $(SDK_CANDIDATE_VERSION)

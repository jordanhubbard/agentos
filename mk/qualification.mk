.PHONY: qualification-pair
qualification-pair:
	cargo xtask qualify pair

.PHONY: qualification-media
qualification-media:
	cargo xtask qualify media

.PHONY: qualification-handoff
qualification-handoff:
	cargo xtask qualify handoff

.PHONY: qualification-failures
qualification-failures:
	cargo xtask qualify interrupted
	cargo xtask qualify partition
	cargo xtask qualify recovery
	cargo xtask qualify storage

.PHONY: qualification-log-cost
qualification-log-cost:
	@mkdir -p $(BUILD_TMP_DIR)
	@$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Iplatform/include tests/platform/log_cost.c -o $(BUILD_TMP_DIR)/log-cost
	@$(BUILD_TMP_DIR)/log-cost

.PHONY: qualification-log-boundaries
qualification-log-boundaries:
	@mkdir -p $(BUILD_TMP_DIR)
	@$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Iplatform/include tests/platform/log_boundaries.c -o $(BUILD_TMP_DIR)/log-boundaries
	@$(BUILD_TMP_DIR)/log-boundaries

.PHONY: qualification-cluster
qualification-cluster:
	cargo xtask qualify cluster

.PHONY: qualification-fast qualification-integration qualification-soak qualification-hardware qualification-nixos qualification-nixos-pci qualification-nixos-load qualification-nixos-hour qualification-rocky-load qualification-rocky-hour qualification-rocky
qualification-fast qualification-integration qualification-soak qualification-hardware qualification-nixos qualification-nixos-pci qualification-nixos-load qualification-nixos-hour qualification-rocky-load qualification-rocky-hour qualification-rocky:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-arm
.PHONY: qualification-rocky-deny
qualification-rocky-deny:
	cargo xtask qualify rocky-deny

.PHONY: qualification-arm-fence
qualification-arm-fence:
	cargo xtask qualify arm-fence

.PHONY: qualification-arm-reconcile
qualification-arm-reconcile:
	cargo xtask qualify arm-reconcile

.PHONY: qualification-arm-authority
qualification-arm-authority:
	cargo xtask qualify arm-authority

.PHONY: qualification-arm-admission
qualification-arm-admission:
	cargo xtask qualify arm-admission

qualification-arm:
	cargo xtask qualify arm

.PHONY: qualification-pi-sdk
qualification-pi-sdk:
	@set -eu; : "$${ARM_INPUTS:?set ARM_INPUTS to the pinned Pi inputs}"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	cp "$$ARM_INPUTS/sdk.tar.gz" "$$tmp/"; \
	grep '  sdk\.tar\.gz$$' boards/rpi5/inputs.sha256 >"$$tmp/sdk.sha256"; \
	(cd "$$tmp" && sha256sum --strict -c sdk.sha256 && tar xf sdk.tar.gz); \
	sdk="$$tmp/microkit-sdk-2.3.1"; \
	for recipe in probe admission; do \
		for board in rpi5b_2gb qemu_virt_aarch64; do \
			out="$$tmp/$$recipe-$$board"; \
			env -u MICROKIT_SDK $(MAKE) -f boards/rpi5/$$recipe.mk SDK="$$sdk" TARGET="$$board" OUT="$$out"; \
			MICROKIT_SDK="$$tmp/unrelated" $(MAKE) -f boards/rpi5/$$recipe.mk SDK="$$sdk" TARGET="$$board" OUT="$$out-conflict"; \
			test -s "$$out/agentos.img"; cmp "$$out/agentos.img" "$$out-conflict/agentos.img"; \
			sha256sum "$$out/agentos.img"; \
		done; \
		if MICROKIT_SDK="$$sdk" $(MAKE) -f boards/rpi5/$$recipe.mk SDK= TARGET=rpi5b_2gb OUT="$$tmp/empty" >"$$tmp/error" 2>&1; then exit 1; fi; \
		grep -F 'Set SDK to the extracted ARM Microkit SDK' "$$tmp/error"; \
		test ! -e "$$tmp/empty"; \
	done

CHECKPOINT_PROBES := qualification-checkpoint qualification-checkpoint-idle \
    qualification-checkpoint-fp-stock qualification-checkpoint-fp-mismatch qualification-checkpoint-fp-move qualification-checkpoint-fp-pair qualification-checkpoint-fp-fault qualification-checkpoint-fp-spare qualification-checkpoint-fp-exhaust \
    qualification-checkpoint-fp-board qualification-checkpoint-fp-damage qualification-checkpoint-fp-guest qualification-checkpoint-fp-reject qualification-checkpoint-fp-abort \
    qualification-checkpoint-spare-disk qualification-checkpoint-disk-after-commit \
    qualification-checkpoint-disk-precopy qualification-checkpoint-disk-budget \
    qualification-checkpoint-replica qualification-checkpoint-replica-lost qualification-checkpoint-replica-cut qualification-checkpoint-replica-slow \
    qualification-checkpoint-ram-precopy qualification-checkpoint-ram-reject qualification-checkpoint-ram-late \
    qualification-checkpoint-disk-recovery qualification-checkpoint-disk-uncertain \
    qualification-checkpoint-warm-writes-recovery qualification-checkpoint-warm-writes-spare qualification-checkpoint-spare-corrupt qualification-checkpoint-ram-loss \
    qualification-checkpoint-volume-move qualification-checkpoint-volume qualification-checkpoint-supervisor qualification-checkpoint-controller-restart qualification-checkpoint-readback-outage qualification-checkpoint-claim-timeout qualification-checkpoint-controller-loss \
    qualification-checkpoint-abort qualification-checkpoint-import qualification-checkpoint-execute \
    qualification-checkpoint-execute-quorum qualification-checkpoint-execute-loss \
    qualification-checkpoint-warm-writes-abort qualification-checkpoint-warm-writes-retry qualification-checkpoint-warm-writes-loss \
    qualification-checkpoint-warm qualification-checkpoint-warm-writes qualification-checkpoint-warm-loss qualification-checkpoint-warm-abort qualification-checkpoint-warm-retry \
    qualification-checkpoint-quorum qualification-checkpoint-loss \
    qualification-checkpoint-recovery

.PHONY: $(CHECKPOINT_PROBES) qualification-checkpoint-load
$(CHECKPOINT_PROBES) qualification-checkpoint-load:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-large-initrd qualification-pi5-capture
qualification-large-initrd qualification-pi5-capture:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-trace-series
qualification-trace-series:
	cargo xtask qualify trace-series

.PHONY: qualification-trace-adjacent
qualification-trace-adjacent:
	AOS_TRACE_PAIRED=adjacent cargo xtask qualify trace-series

.PHONY: qualification-trace-paired
qualification-trace-paired:
	AOS_TRACE_PAIRED=1 cargo xtask qualify trace-series

# Reproduce a failed cost campaign. Only the replay flag and the run's
# wall time may differ. A different failure must fail this check.
.PHONY: qualification-trace-call-series-replay qualification-trace-span-call-series-replay
qualification-trace-call-series-replay: private TRACE_CALL_SERIES := $(CURDIR)/docs/qualification/dec28/trace-call-series/series
qualification-trace-call-series-replay: private TRACE_BUDGET := call
qualification-trace-span-call-series-replay: private TRACE_BUDGET := span-call
qualification-trace-span-call-series-replay: private TRACE_CALL_SERIES := $(CURDIR)/docs/qualification/dec28/trace-span-call-series/series
.PHONY: qualification-trace-bounded-replay
qualification-trace-bounded-replay: private TRACE_CALL_SERIES := $(CURDIR)/docs/qualification/dec29/trace-bounded/series
qualification-trace-call-series-replay qualification-trace-span-call-series-replay qualification-trace-bounded-replay:
	@set -eu; src="$(TRACE_CALL_SERIES)"; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	for n in $$(seq 1 30); do \
		cp "$$src/$$n.rc" "$$tmp/"; \
		gzip -dc "$$src/$$n.log.gz" >"$$tmp/$$n.log"; \
	done; \
	rc=0; AOS_TRACE_REPLAY="$$tmp" AOS_TRACE_PAIRED=1 timeout -k 5 300 cargo xtask qualify trace-series >"$$tmp/run.log" 2>&1 || rc=$$?; \
	cat "$$tmp/run.log"; test "$$rc" = 1; \
	grep -Fxq 'Error: M3 cost exceeded, see timings.json' "$$tmp/run.log"; \
	run=$$(sed -n 's/^Qualification evidence: //p' "$$tmp/run.log"); test -d "$$run"; \
	for report in authority summaries images before-publication post-return ipc-ceiling costs; do \
		cmp "$$src/$$report.json" "$$run/$$report.json"; \
	done; \
	if test "$@" = qualification-trace-bounded-replay; then \
		cmp docs/qualification/dec31/trace-deep-sporadic/bounded.json "$$run/service-cut.json"; \
		for report in direct-budget minimum-generations delivery recurrence tails order; do \
			cmp "$$src/$$report.json" "$$run/$$report.json"; \
		done; \
	else \
		cmp "docs/qualification/dec28/trace-words/$(TRACE_BUDGET).json" "$$run/direct-budget.json"; \
		cmp "docs/qualification/dec28/trace-collector-refills/$(TRACE_BUDGET).json" "$$run/minimum-generations.json"; \
	fi; \
	sed 's/^  "replay": false,/  "replay": true,/' "$$src/timings.json" >"$$tmp/expected"; \
	cmp "$$tmp/expected" "$$run/timings.json"; \
	sed '/^  "elapsed_ms":/d' "$$src/result.json" >"$$tmp/result"; \
	sed '/^  "elapsed_ms":/d' "$$run/result.json" | cmp "$$tmp/result" -; \
	echo 'Matched 30 archived boots including the M3 cost failure'; \
	if test "$@" = qualification-trace-bounded-replay; then \
		sed 's/^total=2$$/total=3/' "$$tmp/1.log" >"$$tmp/altered"; \
		mv "$$tmp/altered" "$$tmp/1.log"; \
		rc=0; AOS_TRACE_REPLAY="$$tmp" AOS_TRACE_PAIRED=1 timeout -k 5 300 cargo xtask qualify trace-series >"$$tmp/challenge.log" 2>&1 || rc=$$?; \
		cat "$$tmp/challenge.log"; test "$$rc" = 1; \
		grep -Fxq 'Error: unverified child authority or pressure, see authority.json' "$$tmp/challenge.log"; \
		echo 'Rejected altered endowment count before cost assessment'; \
	fi

.PHONY: qualification-cluster-claim-revision
qualification-cluster-claim-revision:
	cargo xtask qualify cluster-claim-revision

.PHONY: qualification-cluster-readback
qualification-cluster-readback:
	cargo xtask qualify cluster-readback

.PHONY: qualification-cluster-cooldown
qualification-cluster-cooldown:
	cargo xtask qualify cluster-cooldown

.PHONY: qualification-cluster-restart
qualification-cluster-restart:
	cargo xtask qualify cluster-restart

.PHONY: qualification-vnet-rollback
qualification-vnet-rollback:
	@test -n "$(AOS_PRIOR_ROOT)" && test -n "$(AOS_PRIOR_IMAGE_SHA256)" && test -n "$(AOS_PRIOR_LOADER_SHA256)" || { echo "Set AOS_PRIOR_ROOT, AOS_PRIOR_IMAGE_SHA256 and AOS_PRIOR_LOADER_SHA256"; exit 2; }
	$(MAKE) test-vnet-two-guest AOS_VNET_ROLLBACK=1

.PHONY: qualification-cluster-roles
qualification-cluster-roles:
	cargo xtask qualify cluster-roles

.PHONY: qualification-cluster-notifications
qualification-cluster-notifications:
	cargo xtask qualify cluster-notifications

AOS_NOTIFY_MODE ?= live
.PHONY: qualification-custody-notifications
qualification-custody-notifications:
	AOS_NOTIFY_MODE=$(AOS_NOTIFY_MODE) AOS_CUSTODY_LOSS=before AOS_SUPERVISOR_PHASE=recovering cargo xtask qualify checkpoint-supervisor

.PHONY: qualification-notification-failover
qualification-notification-failover:
	cargo xtask qualify notification-failover

.PHONY: qualification-compact-kit
qualification-compact-kit:
	AOS_PI_PROFILE=compact-admission AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p PC99_BYTES=8000000000 PI5B_BYTES=16000000000 cargo xtask qualify boot-kit

.PHONY: qualification-rebuild-compact
qualification-rebuild-compact:
	@test -n "$$PAIR_INPUT" || { echo 'set PAIR_INPUT to compact admission pair evidence' >&2; exit 1; }
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p PC99_BYTES=8000000000 PI5B_BYTES=16000000000 AOS_EFI_PROVISION=rebuild-compact cargo xtask qualify provision

.PHONY: qualification-provision-pi-control
qualification-provision-pi-control:
	AOS_PI_CONTROL=1 cargo xtask qualify provision

.PHONY: qualification-provision
qualification-provision:
	cargo xtask qualify provision

.PHONY: qualification-readback
qualification-readback:
	cargo xtask qualify readback

.PHONY: qualification-arm-cleanup
qualification-arm-cleanup:
	cargo xtask qualify arm-cleanup

.PHONY: qualification-cleanup
qualification-cleanup:
	cargo xtask qualify cleanup

.PHONY: qualification-check-ram-pressure
qualification-check-ram-pressure:
	@set -f; cargo xtask check-ram-pressure -- $$RAM_RUNS

.PHONY: qualification-check-fp-cancel
qualification-check-fp-cancel:
	@cargo xtask check-fp-cancel -- "$$FP_CANCEL_RUN"

.PHONY: qualification-check-fp-loss
qualification-check-fp-loss:
	@test -n "$$FP_LOSS"
	cargo xtask check-fp-loss -- "$$FP_LOSS"

.PHONY: qualification-check-fp-series
qualification-check-fp-series:
	@set -f; cargo xtask check-fp-series -- $$FP_RUNS

.PHONY: qualification-receiver-series
qualification-receiver-series:
	cargo xtask qualify receiver-series

.PHONY: qualification-fp-reuse
qualification-fp-reuse:
	@cargo xtask qemu-test --board qemu_virt_aarch64 --guest-os buildroot --timeout-secs 240 --assert-emulated-console --assert-managed-guest --ssh-port 0

.PHONY: qualification-rehearse
qualification-rehearse:
	cargo xtask qualify rehearse

.PHONY: qualification-pc99-ipc
qualification-pc99-ipc:
	cargo xtask qualify pc99-ipc

.PHONY: qualification-witness-series
qualification-witness-series:
	cargo xtask qualify witness-series

.PHONY: qualification-storage-epoch qualification-storage-tools qualification-checkpoint-fp-fenced
qualification-storage-tools:
	@mkdir -p $(BUILD_TMP_DIR)
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC tests/platform/epoch_provider.c -lcrypto -o $(BUILD_TMP_DIR)/epoch-provider.so
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -pthread tests/platform/epoch_probe.c -lnbd -lcrypto -o $(BUILD_TMP_DIR)/epoch-probe

.PHONY: test-epoch-owner
test-epoch-owner:
	@set -eu; name=cmd_test::qualification::handoff::checkpoint::volume::epoch::owner_compare_exchange_survives_local_reopen; \
	report=$$(cargo test --locked -p xtask --lib -- --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: test-epoch-identity
test-epoch-identity: qualification-storage-tools
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tests/platform/test_epoch_identity.c -lnbd -o $(BUILD_TMP_DIR)/test-epoch-identity
	timeout -k 5 90 "$(abspath $(BUILD_TMP_DIR))/test-epoch-identity" "$(abspath $(BUILD_TMP_DIR))/epoch-provider.so"

qualification-checkpoint-fp-fenced: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" AOS_FP_STORAGE="$${AOS_FP_STORAGE:-transfer}" cargo xtask qualify checkpoint-fp-move

.PHONY: qualification-checkpoint-fp-precopy
qualification-checkpoint-fp-precopy: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" AOS_FP_STORAGE="$${AOS_FP_STORAGE:-transfer}" AOS_FP_PRECOPY="$${AOS_FP_PRECOPY:-copy}" cargo xtask qualify checkpoint-fp-move

.PHONY: qualification-live-migration
qualification-live-migration: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" AOS_LIVE_MIGRATION=pages \
	AOS_FP_SOURCE_RAM=file AOS_RECEIVER_PERIOD="$${AOS_LIVE_PERIOD:-seven-refill}" AOS_RECEIVER_IPC=1 \
	AOS_FP_VERIFY=parallel AOS_FP_STORAGE=transfer AOS_FP_PRECOPY=copy \
	AOS_FP_JOB=background-plain AOS_FP_WORKLOAD=clock AOS_FP_STAGE=stop-read \
	AOS_FP_BACKOFF="$${AOS_LIVE_BACKOFF:-context}" AOS_FP_TARGET_SCAN="$${AOS_FP_TARGET_SCAN:-planned-parallel}" \
	$(live_runner) qualify checkpoint-fp-move

.PHONY: qualification-check-live-migration
qualification-check-live-migration:
	@set -f; AOS_REQUIRE_LIVE=1 cargo xtask check-fp-series -- $$FP_RUNS

.PHONY: qualification-check-live-fence
qualification-check-live-fence:
	@set -f; cargo xtask check-live-fence -- $$FENCE_PAIRS

.PHONY: qualification-compare-live-tcg qualification-compare-live-block50
qualification-compare-live-tcg qualification-compare-live-block50:
	@set -eu -f; set -- $$CONTROL_PAIRS; test "$$#" -eq 6; \
	  set -- $$CANDIDATE_PAIRS; test "$$#" -eq 6; \
	  cargo xtask check-live-fence --compare-$(patsubst qualification-compare-live-%,%,$@) -- $$CONTROL_PAIRS $$CANDIDATE_PAIRS

# Offline replay only. Live runs require the isolated management lab.
.PHONY: qualification-check-live-net36
qualification-check-live-net36:
	cargo test -p xtask --test live_fence
	@set -eu; pairs=; for n in 1 2 3; do \
	  d=docs/qualification/dec24/guest-period/b$$n; \
	  pairs="$$pairs $$d $$d/guest"; \
	done; FENCE_PAIRS="$$pairs" $(MAKE) qualification-check-live-fence

.PHONY: qualification-check-soak
qualification-check-soak:
	@test -n "$$SOAK_RUN" && test -n "$$SOAK_REVISION" || { echo "set SOAK_RUN and SOAK_REVISION"; exit 1; }
	cargo xtask check-soak -- "$$SOAK_RUN" "$$SOAK_REVISION"

.PHONY: qualification-check-recovery-deadline
qualification-check-recovery-deadline:
	@set -f; cargo xtask check-recovery-deadline -- $$RECOVERY_RUNS

.PHONY: qualification-recovery-integrity
qualification-recovery-integrity: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" cargo xtask qualify recovery-integrity

.PHONY: qualification-fp-recovery
qualification-fp-recovery: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" AOS_FP_STORAGE=transfer AOS_SUPERVISOR_PHASE=storage AOS_FP_RECOVER="$${AOS_FP_RECOVER:-granted}" cargo xtask qualify checkpoint-supervisor

qualification-storage-epoch: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" cargo xtask qualify checkpoint-storage-epoch

.PHONY: qualification-cluster-nodes
qualification-cluster-nodes:
	cargo xtask qualify cluster-nodes

.PHONY: qualification-cluster-gateways
qualification-cluster-gateways:
	cargo xtask qualify cluster-gateways

.PHONY: qualification-cluster-guest
qualification-cluster-guest:
	cargo xtask qualify cluster-guest

.PHONY: qualification-cluster-guest-io
qualification-cluster-guest-io:
	cargo xtask qualify cluster-guest-io

.PHONY: qualification-cluster-guest-recover
qualification-cluster-guest-recover:
	cargo xtask qualify cluster-guest-recover

.PHONY: qualification-pc99-revoke
qualification-pc99-revoke:
	cargo xtask qualify pc99-revoke

.PHONY: qualification-pc99-pressure
qualification-pc99-pressure: export PC99_PRESSURE := 1
qualification-pc99-pressure:
	cargo xtask qualify pc99-admit

.PHONY: qualification-pc99-survive
qualification-pc99-survive:
	cargo xtask qualify pc99-survive

.PHONY: qualification-boot-kit
qualification-boot-kit:
	AOS_PC99_IPC=survive cargo xtask qualify boot-kit

.PHONY: qualification-pc99-recycle
qualification-pc99-recycle:
	cargo xtask qualify pc99-recycle

.PHONY: qualification-desktop-kit
qualification-desktop-kit:
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p cargo xtask qualify boot-kit

.PHONY: qualification-admission-disks
qualification-admission-disks:
	@test -n "$$ADMISSION_ARCHIVE" || { echo "set ADMISSION_ARCHIVE to the reviewed admission tar"; exit 1; }
	@test -z "$$BOOT_KIT_EXPORT" || { echo "unset BOOT_KIT_EXPORT"; exit 1; }
	BOOT_KIT_EXPORT=admission AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p cargo xtask qualify rehearse

.PHONY: qualification-admission-kit
qualification-admission-kit:
	AOS_PI_PROFILE=admission AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p cargo xtask qualify boot-kit

.PHONY: qualification-desktop-write
qualification-desktop-write:
	cargo test --offline -p xtask identical_sata_write -- --ignored --nocapture

.PHONY: qualification-compact-inputs qualification-compact-publication
qualification-compact-inputs:
	@test "$$(uname -s)" = Linux || { echo "compact quorum requires Linux"; exit 1; }
	@test -n "$$BOOT_KIT" && test -n "$$ARMVIRT_BOOT_DIR" || { echo "set BOOT_KIT and ARMVIRT_BOOT_DIR"; exit 1; }
	@test -z "$${PC99_INSTALLED+x}$${PC99_INSTALLED_SHA256+x}$${PAIR_INPUT+x}$${AOS_PORTABLE_LAB+x}" || { echo "conflicting compact media selectors"; exit 1; }

qualification-compact-publication: qualification-compact-inputs
	cargo test --offline -p xtask --test compact_publication -- --ignored --nocapture --test-threads=2

.PHONY: qualification-installed-compact qualification-installed-compact-guest-io
qualification-installed-compact qualification-installed-compact-guest-io: qualification-compact-inputs
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p AOS_INSTALLED_COMPACT=1 PC99_INSTALLED="$$BOOT_KIT" cargo xtask qualify $(if $(filter qualification-installed-compact,$@),cluster-nodes,cluster-guest-io)

installed_suites := qualification-installed-cold qualification-installed-service qualification-installed-agents \
    qualification-installed-nodes qualification-installed-gateways \
	qualification-installed-guest-io qualification-installed-guest-recover
.PHONY: $(installed_suites)
$(installed_suites):
	@test -n "$$PC99_INSTALLED" || { echo "set PC99_INSTALLED to the expanded desktop raw file"; exit 1; }
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p cargo xtask qualify $(subst qualification-installed-,cluster-,$@)

# Pack only the reviewed emulator profiles. Never collect live disks or keys.
.PHONY: qualification-portable-kit qualification-portable-cluster-kit
qualification-portable-cluster-kit:
	@test -n "$$LAB_ARM_MEDIA" || { echo 'Set LAB_ARM_MEDIA to the arm-admission evidence directory' >&2; exit 1; }
	@$(MAKE) qualification-portable-kit LAB_INCLUDE_ADMISSION=1

.PHONY: qualification-portable-admission
qualification-portable-kit qualification-portable-admission:
	CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --locked --offline -p xtask --features $(if $(filter qualification-portable-admission,$@),admission-lab,packaged-lab) --bin agentos-lab --target-dir _build/$(if $(filter qualification-portable-admission,$@),admission-cargo,cargo)
	@set -eu; umask 077; mkdir -p _build/evidence; \
	out=$$(mktemp -d _build/evidence/portable-XXXXXX); echo "Portable evidence: $$out"; \
	base=$${LAB_MEDIA_ROOT:-_build/evidence}; kit=$$out/agentos-lab; \
	mkdir -p "$$kit/guest-profiles" "$$kit/empty" "$$kit/managed"; \
	install -m 700 _build/$(if $(filter qualification-portable-admission,$@),admission-cargo,cargo)/debug/agentos-lab "$$kit/agentos-lab"; strip --strip-debug "$$kit/agentos-lab"; \
	cp LICENSE boards/qemu-aarch64/LAB.md "$$kit/"; \
	cp guest-profiles/buildroot.toml guest-profiles/linux-base.toml "$$kit/guest-profiles/"; \
	copy_media() { test -f "$$1" && test ! -L "$$1" || exit 1; install -m 600 "$$1" "$$2"; }; \
	if test "$@" = qualification-portable-admission; then \
	  copy_media "$$ADMISSION_ARCHIVE" "$$kit/agentos-hp-pi5b-admission.tar"; \
	  cp docs/qualification/dec21/admission-kit/archive.sha256 "$$kit/MEDIA.sha256"; \
	  grep -v '  pc99\.raw\.zst$$' boards/qemu-aarch64/lab.sha256 >> "$$kit/MEDIA.sha256"; \
	else \
	  copy_media "$$base/desktop-kit-jDGMGk/boot-kit/agentos-pc99.raw.zst" "$$kit/pc99.raw.zst"; \
	  cp boards/qemu-aarch64/lab.sha256 "$$kit/MEDIA.sha256"; \
	fi; \
	copy_media "$$base/armvirt-managed-NBWfvm/boot.tar.gz" "$$kit/boot.tar.gz"; \
	for profile in managed empty; do \
	  case $$profile in managed) src=armvirt-managed-NBWfvm;; empty) src=armvirt-zpq2Mm;; esac; \
	  for file in armvirt.raw armvirt.bin armvirt.config loader.elf agentos.img native.mk; do \
	    copy_media "$$base/$$src/$$file" "$$kit/$$profile/$$file"; \
	  done; \
	done; \
	if test "$@" = qualification-portable-admission || test "$${LAB_INCLUDE_ADMISSION:-0}" = 1; then \
	  test -n "$$LAB_ARM_MEDIA" && test -d "$$LAB_ARM_MEDIA" && test ! -L "$$LAB_ARM_MEDIA" || exit 1; \
	  mkdir "$$kit/admission"; \
	  for file in port.raw port-boot.bin; do copy_media "$$LAB_ARM_MEDIA/$$file" "$$kit/admission/$$file"; done; \
	  cat boards/qemu-aarch64/admission.sha256 >> "$$kit/MEDIA.sha256"; \
	fi; \
	(cd "$$kit"; sha256sum --strict -c MEDIA.sha256; \
	  sha256sum agentos-lab LICENSE LAB.md guest-profiles/*.toml MEDIA.sha256 > SHA256SUMS); \
	cd "$$out"; \
	tar --sort=name --owner=0 --group=0 --numeric-owner --mtime=@1720396800 \
	  -I 'zstd -T2' -cf kit.partial agentos-lab; \
	mv kit.partial agentos-lab.tar.zst; sha256sum agentos-lab.tar.zst > archive.sha256; cat archive.sha256

.PHONY: qualification-efi-verify
qualification-efi-verify:
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p BOOT_KIT_EXPORT=verify cargo xtask qualify rehearse

.PHONY: qualification-efi-install
qualification-efi-install:
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p BOOT_KIT_EXPORT=efi cargo xtask qualify rehearse

.PHONY: qualification-efi-sized
qualification-efi-sized:
	AOS_PC99_IPC=survive AOS_PC99_DISPLAY=1080p AOS_EFI_PROVISION=1 cargo xtask qualify provision

.PHONY: qualification-efi-inventory
qualification-efi-inventory:
	BOOT_KIT_EXPORT=inventory cargo xtask qualify rehearse

.PHONY: qualification-efi-body
qualification-efi-body:
	@test -f "$$GNU_EFI_INC/efi.h" || { echo "set GNU_EFI_INC to GNU-EFI 4.0.0 inc/"; exit 1; }
	@set -eu; work=$$(mktemp -d); trap 'rm -f "$$work/body"; rmdir "$$work"' EXIT; \
	clang -std=c11 -O2 -Wall -Werror -fshort-wchar -I"$$GNU_EFI_INC" -I"$$GNU_EFI_INC/x86_64" \
	    tests/platform/test_efi_body.c -o "$$work/body"; "$$work/body"

.PHONY: management-image qualification-management
management-image:
	$(MAKE) -C tools/management image
.PHONY: qualification-compact-preflight
qualification-compact-preflight:
	timeout -k 10 300 cargo test --locked --offline -p xtask --test compact_media -- --include-ignored --nocapture

.PHONY: test-management-node
test-management-node:
	@set -eu; dir=$$(mktemp -d); trap 'rm -f "$$dir/test-node"; rmdir "$$dir"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Ikernel/agentos-root-task/include/contracts tools/management/test_node.c -o "$$dir/test-node"; \
	(cd "$$dir" && ./test-node); \
	pins=docs/qualification/jan02/arm-service-progress/frames.sha256; \
	sha256sum --strict --quiet -c "$$pins"; \
	while read -r sha frame; do cat "$$frame"; done <"$$pins" | "$$dir/test-node" --frames

.PHONY: test-management-reboot
test-management-reboot:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management reboot::restart_boundary -- --exact reboot::late_framing reboot::fragment_archive reboot::counters::replay

qualification-management qualification-arm-installed: test-management-reboot
qualification-management: test-management-uart test-management-node
	timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact management management_reenrollment --nocapture
.PHONY: management-uart test-management-uart
management-uart:
	@cargo run --locked --offline -q -p xtask --bin agentos-uart

test-management-uart:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management uart::serial_input_guards -- --exact


.PHONY: management-run management-read management-watch management-audit
management-audit:
	@cargo run --locked --offline -q -p xtask --bin agentos-console -- --audit

management-read:
	@cargo run --locked --offline -q -p xtask --bin agentos-console

management-watch:
	@cargo run --locked --offline -q -p xtask --bin agentos-console -- --watch

management-run:
	cargo run --offline -p xtask --bin agentos-management

.PHONY: qualification-nixos-disk qualification-nixos-root qualification-nixos-efi qualification-nixos-efi-session qualification-nixos-session qualification-rocky-disk qualification-rocky-root qualification-rocky-efi qualification-rocky-efi-session qualification-rocky-session
qualification-nixos-disk qualification-nixos-root qualification-nixos-efi qualification-nixos-efi-session qualification-nixos-session qualification-rocky-disk qualification-rocky-root qualification-rocky-efi qualification-rocky-efi-session qualification-rocky-session:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-remote-fence
qualification-remote-fence:
	@test -n "$$MGMT_DEPS" || { echo "set MGMT_DEPS to the pinned management dependencies"; exit 1; }
	cargo xtask qualify cluster-remote-fence

.PHONY: qualification-resource-fence
qualification-resource-fence:
	@test -n "$$MGMT_DEPS"
	AOS_RESOURCE_FENCE=1 cargo xtask qualify cluster-remote-fence

.PHONY: qualification-arm-efi-timers
qualification-arm-efi-timers:
	timeout -k 10 400 cargo test --offline -p xtask --test arm_efi_timers -- --ignored --nocapture

.PHONY: qualification-trace-interval-cpu-replay
qualification-trace-interval-cpu-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-interval-cpu
qualification-trace-interval-cpu-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::interval_wait::replay_cpu_intervals) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-dual-wait-replay
qualification-trace-dual-wait-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-dual-wait
qualification-trace-dual-wait-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::interval_wait::dual_wait::replay) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-dual-wait-probe
qualification-trace-dual-wait-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	patch --batch --fuzz=0 -o "$$SCHED_WORK/probe.c" docs/qualification/dec29/trace-interval-wait/probe.c <docs/qualification/dec31/trace-dual-wait/probe.patch
	$(CC) -DAOS_INTERVAL_DUAL -DAOS_INTERVAL_CPU -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" \
		-Idocs/qualification/dec29/trace-interval-wait -Idocs/qualification/dec31/trace-dual-wait \
		$$(pkg-config --cflags glib-2.0) "$$SCHED_WORK/probe.c" -o "$$SCHED_WORK/dual.so"

.PHONY: qualification-trace-return-replay
qualification-trace-return-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-return-irq
qualification-trace-return-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::interval_wait::replay_return_irq) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-return-probe
qualification-trace-return-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	patch --batch --fuzz=0 -o "$$SCHED_WORK/return.c" docs/qualification/dec29/trace-interval-wait/probe.c <docs/qualification/dec31/trace-return-irq/probe.patch
	$(CC) -DAOS_INTERVAL_CPU -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" \
		-Idocs/qualification/dec29/trace-interval-wait -Idocs/qualification/dec31/trace-return-irq \
		$$(pkg-config --cflags glib-2.0) "$$SCHED_WORK/return.c" -o "$$SCHED_WORK/return.so"

.PHONY: qualification-trace-interval-cpu-probe qualification-trace-interval-park-probe
qualification-trace-interval-cpu-probe qualification-trace-interval-park-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	$(CC) -DAOS_INTERVAL_CPU $(if $(filter %-park-probe,$@),-DAOS_INTERVAL_PARK) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		docs/qualification/dec29/trace-interval-wait/probe.c -o "$$SCHED_WORK/$(if $(filter %-park-probe,$@),park,cpu).so"

.PHONY: qualification-trace-interval-replay
qualification-trace-interval-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-interval-wait
qualification-trace-interval-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::interval_wait::replay_intervals) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-interval-probe
qualification-trace-interval-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		docs/qualification/dec29/trace-interval-wait/probe.c -o "$$SCHED_WORK/interval.so"

.PHONY: qualification-trace-scheduler-probe
qualification-trace-scheduler-probe:
	@test -n "$$SCHED_WORK" && test -n "$$SEL4_SDK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	pkg-config --exists glib-2.0
	$(CC) -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		docs/qualification/dec24/trace-scheduler/probe.c -o "$$SCHED_WORK/probe.so"

.PHONY: qualification-trace-scheduler-replay
qualification-trace-scheduler-replay:
	@test -n "$$SCHED_WORK"
	cargo test --locked --offline -p xtask --test trace_scheduler -- --include-ignored --skip attribute_new_boots

.PHONY: qualification-resource-loss
qualification-resource-loss:
	@test -n "$$MGMT_DEPS"
	AOS_RESOURCE_FENCE=loss cargo xtask qualify cluster-remote-fence

.PHONY: qualification-trace-identity-probe qualification-trace-identity-replay
qualification-trace-identity-probe:
	@test -n "$$SCHED_WORK" && test -n "$$SEL4_SDK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	pkg-config --exists glib-2.0
	$(CC) -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		docs/qualification/dec24/trace-identity/probe.c -o "$$SCHED_WORK/probe.so"

qualification-trace-identity-replay:
	@test -n "$$SCHED_WORK"
	cargo test --locked --offline -p xtask --test trace_scheduler -- --ignored --exact attribute_new_boots

.PHONY: qualification-guest-fence
qualification-guest-fence:
	@test -n "$$MGMT_DEPS" && test -n "$$AOS_MANAGED_DIR"
	AOS_RESOURCE_FENCE=guest cargo xtask qualify cluster-remote-fence

.PHONY: qualification-guest-fence-loss
qualification-guest-fence-loss:
	@test -n "$$MGMT_DEPS" && test -n "$$AOS_MANAGED_DIR"
	AOS_RESOURCE_FENCE=guest AOS_GUEST_LAUNCHER_LOSS=1 cargo xtask qualify cluster-remote-fence

.PHONY: qualification-replica-tools test-epoch-replica qualification-live-fence
qualification-replica-tools: qualification-storage-tools
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -pthread -DAOS_LIVE_REPLICA tests/platform/epoch_provider.c -lnbd -lcrypto -o $(BUILD_TMP_DIR)/remote-provider.so

.PHONY: epoch-replica-clients test-epoch-lost-ack
epoch-replica-clients: qualification-replica-tools
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC tests/platform/epoch_late_filter.c -o $(BUILD_TMP_DIR)/epoch-late.so
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tests/platform/test_epoch_replica.c -lnbd -o $(BUILD_TMP_DIR)/test-epoch-replica

test-epoch-lost-ack: epoch-replica-clients
	@set -eu; name=cmd_test::qualification::handoff::checkpoint::volume::epoch::lost_ack_blocks_owner; \
	report=$$(AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" cargo test --locked -p xtask --lib -- --ignored --exact "$$name" --nocapture) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

test-epoch-replica: epoch-replica-clients
	@set -eu; d=$$(mktemp -d /var/tmp/aos-replica.XXXXXXXX); trap 'rm -rf -- "$$d"' EXIT; \
		cd "$$d"; timeout -k 5 90 "$(abspath $(BUILD_TMP_DIR))/test-epoch-replica" "$(abspath $(BUILD_TMP_DIR))/remote-provider.so" "$(abspath $(BUILD_TMP_DIR))/epoch-provider.so" "$(abspath $(BUILD_TMP_DIR))/epoch-late.so"

# The series spawns make again for each resource controller. Select the
# same profile there so its pinned guest worker is measured too.
LIVE_RUNNER_PROFILE ?= dev
export LIVE_RUNNER_PROFILE
ifeq ($(LIVE_RUNNER_PROFILE),release)
override live_runner = cargo run --locked --release -p xtask --
else ifeq ($(LIVE_RUNNER_PROFILE),dev)
override live_runner = cargo xtask
else
override live_runner = $(error LIVE_RUNNER_PROFILE must be dev or release)
endif

qualification-live-fence: qualification-replica-tools
	@test -n "$$MGMT_DEPS"
	AOS_LIVE_PERIOD="$${AOS_LIVE_PERIOD:-seven-net20}" AOS_RECEIVER_CPU="$${AOS_RECEIVER_CPU:-1}" AOS_RESOURCE_FENCE=live AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" $(live_runner) qualify cluster-remote-fence

.PHONY: qualification-live-arbiter-exit
qualification-live-arbiter-exit:
	@set -eu; for first in storage network; do \
		AOS_FENCE_FIRST=$$first AOS_RESOURCE_INTERRUPT=observe \
		timeout -k 20 1050 $(MAKE) qualification-live-fence; \
	done

.PHONY: qualification-live-partial
qualification-live-partial:
	@set -eu; for first in storage network; do \
		AOS_FENCE_FIRST=$$first AOS_RESOURCE_INTERRUPT=partial \
		timeout -k 20 1050 $(MAKE) qualification-live-fence; \
	done

.PHONY: qualification-live-retirement
qualification-live-retirement:
	@set -eu; for first in storage network; do \
		AOS_FENCE_FIRST=$$first AOS_RESOURCE_INTERRUPT=retire \
		timeout -k 20 1050 $(MAKE) qualification-live-fence; \
	done

.PHONY: qualification-live-quarantine
qualification-live-quarantine:
	@set -eu; for first in storage network; do \
		AOS_FENCE_FIRST=$$first AOS_RESOURCE_INTERRUPT=volume \
		timeout -k 20 1050 $(MAKE) qualification-live-fence; \
	done

.PHONY: qualification-live-fence-series
qualification-live-fence-series:
	@timeout -k 30 3300 $(live_runner) qualify cluster-live-series

.PHONY: qualification-trace-fpu-probe
qualification-trace-fpu-probe: TRACE_PROBE_FLAGS := -DAOS_BATCH_OBSERVER=1 -DAOS_FPU_OBSERVER=1
qualification-trace-fpu-probe: qualification-trace-wait-probe

.PHONY: qualification-trace-wait-batch-probe
qualification-trace-wait-batch-probe: TRACE_PROBE_FLAGS := -DAOS_BATCH_OBSERVER=1
qualification-trace-wait-batch-probe: qualification-trace-wait-probe

.PHONY: qualification-trace-path-probe
qualification-trace-path-probe: TRACE_PROBE_SOURCE := docs/qualification/dec24/trace-roundtrip/path.c
qualification-trace-path-probe: qualification-trace-wait-probe

TRACE_PROBE_SOURCE := docs/qualification/dec24/trace-wait/probe.c
.PHONY: qualification-trace-oneway-probe
qualification-trace-oneway-probe: TRACE_PROBE_SOURCE := docs/qualification/dec31/trace-deep-irq/oneway/final/probe.c
qualification-trace-oneway-probe: qualification-trace-wait-probe

.PHONY: qualification-trace-wait-probe
qualification-trace-wait-probe:
	@test -n "$$SCHED_WORK" && test -n "$$SEL4_SDK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	pkg-config --exists glib-2.0
	$(CC) -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		$(TRACE_PROBE_FLAGS) $(TRACE_PROBE_SOURCE) -o "$$SCHED_WORK/probe.so"

.PHONY: qualification-trace-batch-budget-probe qualification-trace-batch-budget-replay
qualification-trace-batch-budget-probe: TRACE_PROBE_SOURCE := docs/qualification/dec25/trace-batch-budget/probe.c
qualification-trace-batch-budget-probe: qualification-trace-wait-probe

.PHONY: qualification-trace-coupled-replay
qualification-trace-coupled-replay:
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --nocapture cmd_test::qualification::trace_series::calls::batch_budget::coupled_batch_transfers) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	test "$$(printf "%s\n" "$$report" | grep -c '^BUDGET ')" = 6

.PHONY: qualification-trace-batch-end-replay
.PHONY: qualification-trace-donor-replay
.PHONY: qualification-trace-pressure-entry-replay
.PHONY: qualification-trace-residency-replay
.PHONY: qualification-trace-fixed-replay
qualification-trace-fixed-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-fixed
qualification-trace-fixed-replay: BATCH_REPLAY := budget::residency::admission::release::replay_fixed
.PHONY: qualification-trace-idle-replay
qualification-trace-idle-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-idle
qualification-trace-idle-replay: BATCH_REPLAY := budget::residency::admission::release::replay_idle
.PHONY: qualification-trace-dense-replay
qualification-trace-dense-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-dense
qualification-trace-dense-replay: BATCH_REPLAY := budget::residency::admission::release::replay_dense
.PHONY: qualification-trace-merged-replay
qualification-trace-merged-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-merged
qualification-trace-merged-replay: BATCH_REPLAY := budget::residency::admission::release::replay_merged
.PHONY: qualification-trace-exact-replay
qualification-trace-exact-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-exact
qualification-trace-exact-replay: BATCH_REPLAY := budget::residency::admission::release::replay_exact
.PHONY: qualification-trace-direct-phases
qualification-trace-direct-phases:
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::replay_direct_phases) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx 'test cmd_test::qualification::trace_series::replay_direct_phases ... ok'

.PHONY: qualification-trace-rx-adjacent-replay
qualification-trace-rx-adjacent-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-rx-adjacent
qualification-trace-rx-adjacent-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::rx_adjacent::replay; \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-trace-park-poll-replay
qualification-trace-park-poll-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-park-poll
qualification-trace-park-poll-replay: BATCH_REPLAY := budget::residency::admission::release::rx_adjacent::space::park_poll

.PHONY: qualification-serial-child-replay
qualification-serial-child-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/serial-child
qualification-serial-child-replay: BATCH_REPLAY := budget::residency::admission::release::rx_adjacent::space::serial_child_recovery

.PHONY: qualification-trace-yield-window-replay qualification-trace-yield-window-screen
qualification-trace-yield-window-replay qualification-trace-yield-window-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-yield-window
qualification-trace-yield-window-replay: BATCH_REPLAY := budget::residency::admission::release::rx_adjacent::space::yield_window
qualification-trace-yield-window-screen: BATCH_REPLAY := budget::residency::admission::release::rx_adjacent::space::yield_window_screen

.PHONY: qualification-trace-rx-space-replay
qualification-trace-rx-space-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-rx-space
qualification-trace-rx-space-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::rx_adjacent::space::replay; \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: test-trace-drain-credit
test-trace-drain-credit: private credit_dir := docs/qualification/dec28/trace-drain-credit
test-trace-drain-credit:
	@mkdir -p "$(BUILD_TMP_DIR)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include \
		$(credit_dir)/stale.c -o "$(BUILD_TMP_DIR)/test-drain-credit"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-drain-credit"
	$(MAKE) test-trace-pair-span BUILD_TMP_DIR="$(BUILD_TMP_DIR)/credit" \
		span_flags="-std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include -DTEST_PAIR_SPAN -include $(credit_dir)/host.h"

.PHONY: test-trace-even-span
test-trace-even-span:
	$(MAKE) test-trace-pair-span BUILD_TMP_DIR="$(BUILD_TMP_DIR)/even" \
		span_flags="-std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include -DTEST_PAIR_SPAN -include docs/qualification/dec29/trace-even-span/even.h"
	$(MAKE) test-trace-pair-span BUILD_TMP_DIR="$(BUILD_TMP_DIR)/peel" \
		span_flags="-std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include -DTEST_PAIR_SPAN -include docs/qualification/dec29/trace-even-span/peel.h"

.PHONY: test-trace-pair-span
test-trace-pair-span: private span_flags = -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include -DTEST_PAIR_SPAN -include docs/qualification/dec28/trace-pair-span/span.h
test-trace-pair-span:
	@mkdir -p "$(BUILD_TMP_DIR)"
	$(CC) $(span_flags) docs/qualification/dec28/trace-pair-space/check.c -o "$(BUILD_TMP_DIR)/test-pair-span"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-pair-span"
	$(CC) $(span_flags) -pthread -DTEST_PAIR_SPACE tests/platform/test_log_handoff.c -o "$(BUILD_TMP_DIR)/test-span-handoff"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-span-handoff"
	$(CC) $(span_flags) -Wno-unused-function -fno-strict-aliasing -pthread \
		-DAGENTOS_TEST_HOST -DTEST_CONFIGURED_RINGS -DTEST_PAIR_SPACE \
		-iquote kernel/agentos-root-task/include -iquote tests/platform -iquote services/log-drain \
		tests/platform/test_log_serial.c tests/platform/log_serial_driver.c -o "$(BUILD_TMP_DIR)/test-span-drain"
	timeout -k 2 30 "$(BUILD_TMP_DIR)/test-span-drain"

.PHONY: test-trace-pair-space
test-trace-pair-space:
	@mkdir -p "$(BUILD_TMP_DIR)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -Iplatform/include \
		docs/qualification/dec28/trace-pair-space/check.c -o "$(BUILD_TMP_DIR)/test-pair-space"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-pair-space"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -pthread -Iplatform/include \
		-DTEST_PAIR_SPACE -include docs/qualification/dec28/trace-pair-space/pair_space.h \
		tests/platform/test_log_handoff.c -o "$(BUILD_TMP_DIR)/test-pair-handoff"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-pair-handoff"

.PHONY: qualification-trace-kernel-clock-probe qualification-trace-kernel-clock-replay
qualification-trace-kernel-clock-probe:
	@test -n "$$SCHED_WORK"
	patch --batch --fuzz=0 -o "$$SCHED_WORK/kernel-clock.c" docs/qualification/dec24/trace-service-budget/probe.c \
		<docs/qualification/dec28/trace-kernel-clock/probe.patch
	$(MAKE) qualification-trace-wait-probe TRACE_PROBE_SOURCE="$$SCHED_WORK/kernel-clock.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN

.PHONY: qualification-trace-all-wakes-probe qualification-trace-all-wakes-replay
qualification-trace-all-wakes-probe: qualification-trace-retry-clock-probe
	patch --batch --fuzz=0 -o "$$SCHED_WORK/all.c" "$$SCHED_WORK/retry.c" \
		<docs/qualification/dec28/trace-all-wakes/probe.patch
	$(MAKE) qualification-trace-wait-probe TRACE_PROBE_SOURCE="$$SCHED_WORK/all.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN

.PHONY: qualification-trace-retry-clock-probe qualification-trace-retry-clock-replay
qualification-trace-retry-clock-probe:
	@test -n "$$SCHED_WORK"
	patch --batch --fuzz=0 -o "$$SCHED_WORK/kernel-clock.c" docs/qualification/dec24/trace-service-budget/probe.c \
		<docs/qualification/dec28/trace-kernel-clock/probe.patch
	patch --batch --fuzz=0 -o "$$SCHED_WORK/retry.c" "$$SCHED_WORK/kernel-clock.c" \
		<docs/qualification/dec28/trace-retry-clock/probe.patch
	$(MAKE) qualification-trace-wait-probe TRACE_PROBE_SOURCE="$$SCHED_WORK/retry.c" TRACE_PROBE_FLAGS=-DVERIFY_RETURN

.PHONY: test-trace-idle-call-host
test-trace-idle-call-host:
	@set -eu; d=$$(mktemp -d); trap 'rm -rf "$$d"' EXIT; \
	data=docs/qualification/dec28/trace-idle-call; inc=kernel/agentos-root-task/include; \
	mkdir -p "$$d/kernel/agentos-root-task" "$$d/tests/child-spawn"; \
	cp -R "$$inc" "$$d/kernel/agentos-root-task/"; \
	cp tests/child-spawn/parent_pd.c "$$d/tests/child-spawn/"; \
	gzip -dc "$$data/candidate.patch.gz" > "$$d/trial.patch"; \
	patch --batch --fuzz=0 -d "$$d" -p1 < "$$d/trial.patch"; \
	$(CC) -std=c11 -O2 -UNDEBUG -Wall -Wextra -Werror -iquote "$$d/$$inc" \
	    "$$data/expected.c" -o "$$d/expected"; \
	timeout 10 "$$d/expected"

.PHONY: qualification-trace-request20-replay
qualification-trace-request20-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-request20
qualification-trace-request20-replay: private clock_reader := replay_request20
qualification-trace-retry-clock-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-retry-clock
qualification-trace-retry-clock-replay: private clock_reader := replay_retry
.PHONY: qualification-trace-dual-eight-replay
qualification-trace-dual-eight-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-dual-eight
qualification-trace-dual-eight-replay: private clock_reader := replay_dual
.PHONY: qualification-trace-position-phases-replay
qualification-trace-position-phases-replay: private clock_reader := position_phases::replay
qualification-trace-kernel-clock-replay: private clock_reader := replay
qualification-trace-kernel-clock-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-kernel-clock
qualification-trace-all-wakes-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-all-wakes
qualification-trace-all-wakes-replay: private clock_reader := replay_all_wakes
qualification-trace-position-phases-replay \
qualification-trace-all-wakes-replay \
qualification-trace-kernel-clock-replay qualification-trace-dual-eight-replay \
qualification-trace-retry-clock-replay qualification-trace-request20-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::service_clock::kernel_clock::$(clock_reader); \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-trace-service-clock-replay
qualification-trace-service-clock-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-service-clock
qualification-trace-service-clock-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::service_clock::replay; \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: test-trace-endpoints
test-trace-endpoints: test-trace-pair-space test-log-ring-host
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	mkdir -p "$$dir/tests/platform" "$$dir/services/log-drain"; \
	cp tests/platform/test_log_serial.c "$$dir/tests/platform/"; \
	gzip -dc docs/qualification/dec28/trace-both-ends/experiment.patch.gz >"$$dir/all.patch"; \
	sed '/^diff --git a\/tests\//,$$d' "$$dir/all.patch" >"$$dir/collector.patch"; \
	patch --batch --fuzz=0 -o "$$dir/services/log-drain/log_drain.c" \
		services/log-drain/log_drain.c <"$$dir/collector.patch"; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-function -fno-strict-aliasing \
		-DAGENTOS_TEST_HOST -DTEST_CONFIGURED_RINGS -DTEST_COLLECTOR_PAIR -DTEST_PAIR_SPACE \
		-include docs/qualification/dec28/trace-pair-space/pair_space.h \
		-iquote kernel/agentos-root-task/include -iquote tests/platform -iquote services/log-drain \
		-I platform/include -pthread "$$dir/tests/platform/test_log_serial.c" \
		tests/platform/log_serial_driver.c -o "$$dir/test"; \
	timeout -k 2 30 "$$dir/test"

.PHONY: qualification-trace-endpoints-replay
qualification-trace-endpoints-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-both-ends
qualification-trace-endpoints-replay: test-trace-endpoints
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::replay_endpoints; \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-trace-pair-space-replay qualification-trace-pair-span-replay
qualification-trace-pair-span-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-pair-span
qualification-trace-pair-span-replay: test-trace-pair-span
qualification-trace-pair-space-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-pair-space
qualification-trace-pair-space-replay: test-trace-pair-space
qualification-trace-pair-span-replay: private pair_reader := replay_pair_span
qualification-trace-pair-space-replay: private pair_reader := replay_pair_space
qualification-trace-pair-space-replay qualification-trace-pair-span-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::$(pair_reader); \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-trace-quad-replay
qualification-trace-quad-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-quad
qualification-trace-quad-replay:
	@set -eu; name=cmd_test::qualification::trace_series::calls::budget::residency::admission::release::replay_quad; \
	report=$$(cargo test $(if $(wildcard Cargo.lock),--locked) -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: test-trace-yield-words qualification-trace-yield-words-replay
.PHONY: test-trace-lanes
test-trace-lanes: private WRITER_TRIAL := dec31/trace-lanes
.PHONY: test-trace-carry test-trace-scalar
test-trace-yield-words: private WRITER_TRIAL := dec29/trace-yield-words
test-trace-carry: private WRITER_TRIAL := dec30/trace-carry
test-trace-scalar: private WRITER_TRIAL := dec30/trace-carry/scalar
test-trace-scalar test-trace-carry: private COUNT_CARRY := -DCOUNT_CARRY
test-trace-lanes test-trace-yield-words test-trace-carry test-trace-scalar:
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	mkdir "$$dir/platform"; \
	gzip -dc docs/qualification/$(WRITER_TRIAL)/trial.patch.gz >"$$dir/all.patch"; \
	sed '/^diff --git a\/tests\//,$$d' "$$dir/all.patch" >"$$dir/writer.patch"; \
	patch --batch --fuzz=0 -o "$$dir/platform/log_ring.h" platform/include/platform/log_ring.h <"$$dir/writer.patch"; \
	for inc in platform/include "$$dir"; do \
		echo "ring include $$inc"; \
		for test in test_log_ring test_log_handoff; do \
			$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -pthread -I"$$inc" -Iplatform/include \
				tests/platform/$$test.c -o "$$dir/$$test"; \
			timeout -k 2 45 "$$dir/$$test"; \
		done; \
	done; \
	sed -i '1i static unsigned word_copies;' "$$dir/platform/log_ring.h"; \
	sed -i 's/static inline uint32_t aos_log_ring_append/static inline __attribute__((always_inline)) uint32_t aos_log_ring_append/' "$$dir/platform/log_ring.h"; \
	sed -i '/if (__builtin_constant_p(len).*len == 19u/a ++word_copies;' "$$dir/platform/log_ring.h"; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG -DCOUNT_DIRECT_WORDS $(COUNT_CARRY) -I"$$dir" \
		tests/platform/test_log_ring.c -o "$$dir/count"; \
	timeout -k 2 45 "$$dir/count"

.PHONY: qualification-trace-request100-replay qualification-trace-request100-screen
qualification-trace-request100-screen: export REQUEST100_SCREEN := 1
qualification-trace-request100-replay qualification-trace-request100-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-request100
qualification-trace-request100-replay qualification-trace-request100-screen: BATCH_REPLAY := budget::residency::admission::release::request100
.PHONY: qualification-trace-request-depth-replay qualification-trace-request-depth-screen
qualification-trace-request-depth-screen: export REQUEST_DEPTH_SCREEN := 1
qualification-trace-request-depth-replay qualification-trace-request-depth-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-request-depth
qualification-trace-request-depth-replay qualification-trace-request-depth-screen: BATCH_REPLAY := budget::residency::admission::release::request_depth

.PHONY: qualification-trace-endpoint-replay qualification-trace-endpoint-sender qualification-trace-endpoint-server qualification-trace-endpoint-phases
qualification-trace-endpoint-sender: export ENDPOINT_SCREEN := sender
qualification-trace-endpoint-server: export ENDPOINT_SCREEN := server
qualification-trace-endpoint-replay qualification-trace-endpoint-sender qualification-trace-endpoint-server qualification-trace-endpoint-phases: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-endpoint-share
qualification-trace-endpoint-replay qualification-trace-endpoint-sender qualification-trace-endpoint-server: BATCH_REPLAY := budget::residency::admission::release::endpoint::comparison
qualification-trace-endpoint-phases: BATCH_REPLAY := budget::residency::admission::release::endpoint::phases

.PHONY: qualification-trace-deep-sporadic-replay qualification-trace-deep-sporadic-screen
qualification-trace-deep-sporadic-screen: export DEEP_SPORADIC_SCREEN := 1
.PHONY: qualification-trace-oneway-replay qualification-trace-oneway-screen
qualification-trace-oneway-screen: export ONEWAY_SCREEN := 1
qualification-trace-oneway-replay qualification-trace-oneway-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-deep-irq
qualification-trace-oneway-replay qualification-trace-oneway-screen: BATCH_REPLAY := budget::residency::admission::release::oneway::replay

.PHONY: qualification-trace-long-serial-replay qualification-trace-long-serial-screen
qualification-trace-long-serial-screen: export LONG_SERIAL_SCREEN := 1
qualification-trace-long-serial-replay qualification-trace-long-serial-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-long-serial
qualification-trace-long-serial-replay qualification-trace-long-serial-screen: BATCH_REPLAY := budget::residency::admission::release::long_serial
.PHONY: qualification-trace-offset-replay qualification-trace-offset-screen
qualification-trace-offset-screen: export OFFSET_SCREEN := 1
qualification-trace-offset-replay qualification-trace-offset-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-offset
qualification-trace-offset-replay qualification-trace-offset-screen: BATCH_REPLAY := budget::residency::admission::release::offset_serial
.PHONY: qualification-trace-lanes-replay qualification-trace-lanes-screen
qualification-trace-lanes-screen: export LANES_SCREEN := 1
qualification-trace-lanes-replay qualification-trace-lanes-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-lanes
qualification-trace-lanes-replay qualification-trace-lanes-screen: BATCH_REPLAY := budget::residency::admission::release::lanes
qualification-trace-lanes-replay qualification-trace-lanes-screen: test-trace-lanes
.PHONY: test-trace-group
test-trace-group:
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	mkdir -p "$$dir/tests/platform" "$$dir/services/log-drain"; \
	gzip -dc docs/qualification/dec31/trace-group/trial.patch.gz >"$$dir/change"; \
	patch --batch --fuzz=0 -o "$$dir/services/log-drain/log_drain.c" services/log-drain/log_drain.c <"$$dir/change"; \
	gzip -dc docs/qualification/dec28/trace-twin/paired-counts.patch.gz >"$$dir/counts"; \
	patch --batch --fuzz=0 -o "$$dir/tests/platform/test_log_serial.c" tests/platform/test_log_serial.c <"$$dir/counts"; \
	for variant in '' -DTEST_CONFIGURED_RINGS; do \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-function -Wno-unused-parameter -UNDEBUG -fno-strict-aliasing \
			-DAGENTOS_TEST_HOST $$variant -DTEST_COLLECTOR_PAIR \
			-iquote kernel/agentos-root-task/include -iquote tests/platform -iquote services/log-drain \
			-I platform/include -pthread "$$dir/tests/platform/test_log_serial.c" \
			tests/platform/log_serial_driver.c -o "$$dir/test"; \
		timeout -k 2 60 "$$dir/test"; \
	done

.PHONY: qualification-trace-group-replay qualification-trace-group-screen
qualification-trace-group-screen: export GROUP_SCREEN := 1
qualification-trace-group-replay qualification-trace-group-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-group
qualification-trace-group-replay qualification-trace-group-screen: BATCH_REPLAY := budget::residency::admission::release::group
qualification-trace-group-replay qualification-trace-group-screen: test-trace-group
.PHONY: qualification-trace-joined-replay qualification-trace-joined-screen
qualification-trace-joined-screen: export JOINED_SCREEN := 1
qualification-trace-joined-replay qualification-trace-joined-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-joined
qualification-trace-joined-replay qualification-trace-joined-screen: BATCH_REPLAY := budget::residency::admission::release::joined
qualification-trace-joined-replay qualification-trace-joined-screen: test-trace-group test-trace-lanes
.PHONY: qualification-trace-deep-group-replay qualification-trace-deep-group-screen
qualification-trace-deep-group-screen: export DEEP_GROUP_SCREEN := 1
qualification-trace-deep-group-replay qualification-trace-deep-group-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-deep-group
qualification-trace-deep-group-replay qualification-trace-deep-group-screen: BATCH_REPLAY := budget::residency::admission::release::deep_group
qualification-trace-deep-group-replay qualification-trace-deep-group-screen: test-trace-group

.PHONY: qualification-trace-deep-phases-replay
qualification-trace-deep-phases-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-deep-phases
qualification-trace-deep-phases-replay: BATCH_REPLAY := budget::residency::admission::release::deep_phases
qualification-trace-deep-phases-replay: test-trace-group
.PHONY: qualification-trace-serial20-replay qualification-trace-serial20-screen
qualification-trace-serial20-screen: export SERIAL20_SCREEN := 1
qualification-trace-serial20-replay qualification-trace-serial20-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-serial20
qualification-trace-serial20-replay qualification-trace-serial20-screen: BATCH_REPLAY := budget::residency::admission::release::serial20::replay
qualification-trace-serial20-replay qualification-trace-serial20-screen: test-trace-group

.PHONY: qualification-trace-asymmetric-replay qualification-trace-asymmetric-screen
qualification-trace-asymmetric-screen: export ASYMMETRIC_SCREEN := 1
qualification-trace-asymmetric-replay qualification-trace-asymmetric-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-asymmetric
qualification-trace-asymmetric-replay qualification-trace-asymmetric-screen: BATCH_REPLAY := budget::residency::admission::release::asymmetric

.PHONY: qualification-trace-deep-irq-replay qualification-trace-deep-irq-screen
qualification-trace-deep-irq-screen: export DEEP_IRQ_SCREEN := 1
qualification-trace-deep-irq-replay qualification-trace-deep-irq-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-deep-irq
qualification-trace-deep-irq-replay qualification-trace-deep-irq-screen: BATCH_REPLAY := budget::residency::admission::release::deep_irq

qualification-trace-deep-sporadic-replay qualification-trace-deep-sporadic-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-deep-sporadic
qualification-trace-deep-sporadic-replay qualification-trace-deep-sporadic-screen: BATCH_REPLAY := budget::residency::admission::release::deep_sporadic

.PHONY: qualification-trace-cross-order-replay
qualification-trace-cross-order-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-cross-order
qualification-trace-cross-order-replay: BATCH_REPLAY := budget::residency::admission::release::invert::cross_order

.PHONY: qualification-trace-invert-replay
qualification-trace-invert-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-invert
qualification-trace-invert-replay: BATCH_REPLAY := budget::residency::admission::release::invert::replay

.PHONY: qualification-trace-short-pair-replay qualification-trace-short-pair-screen
qualification-trace-short-pair-screen: export SHORT_PAIR_SCREEN := 1
qualification-trace-short-pair-replay qualification-trace-short-pair-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-short-pair
qualification-trace-short-pair-replay qualification-trace-short-pair-screen: BATCH_REPLAY := budget::residency::admission::release::short_pair

.PHONY: qualification-trace-short-refill-replay qualification-trace-short-refill-screen
qualification-trace-short-refill-screen: export SHORT_REFILL_SCREEN := 1
qualification-trace-short-refill-replay qualification-trace-short-refill-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-short-refill
qualification-trace-short-refill-replay qualification-trace-short-refill-screen: BATCH_REPLAY := budget::residency::admission::release::short_refill::replay

.PHONY: qualification-trace-host-placement-replay qualification-trace-host-placement-screen
qualification-trace-host-placement-screen: export HOST_PLACEMENT_SCREEN := 1
qualification-trace-host-placement-replay qualification-trace-host-placement-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-host-placement
qualification-trace-host-placement-replay qualification-trace-host-placement-screen: BATCH_REPLAY := budget::residency::admission::release::host_placement::replay

.PHONY: qualification-trace-serial-period-replay qualification-trace-serial-period-screen
qualification-trace-serial-period-screen: export SERIAL_PERIOD_SCREEN := 1
qualification-trace-serial-period-replay qualification-trace-serial-period-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-serial-period
qualification-trace-serial-period-replay qualification-trace-serial-period-screen: BATCH_REPLAY := budget::residency::admission::release::serial_period

.PHONY: qualification-trace-dual-period-replay qualification-trace-dual-period-screen
qualification-trace-dual-period-screen: export DUAL_PERIOD_SCREEN := 1
qualification-trace-dual-period-replay qualification-trace-dual-period-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-dual-period
qualification-trace-dual-period-replay qualification-trace-dual-period-screen: BATCH_REPLAY := budget::residency::admission::release::dual_period

# Private QEMU experiments only. Refuse any dirty lab or reused output.
.PHONY: qualification-trace-frame-group-live qualification-trace-group37-live qualification-trace-serial37-live qualification-trace-four-live qualification-trace-inline-live qualification-trace-prefix-live qualification-trace-pair-words-live qualification-trace-status-frame-live qualification-trace-status-scalar-live
qualification-trace-frame-group-live qualification-trace-group37-live qualification-trace-serial37-live qualification-trace-four-live qualification-trace-inline-live qualification-trace-prefix-live qualification-trace-pair-words-live qualification-trace-status-frame-live qualification-trace-status-scalar-live:
	@set -eu; umask 077; test -n "$(TRACE_FRAME_LAB)" && test -n "$(SCHED_WORK)" || exit 2; \
	src="$(CURDIR)/docs/qualification/dec31/trace-status-frame"; \
	base=$$(cat "$$src/base"); out=$$(realpath -m "$(SCHED_WORK)"); faults="fault dirty"; links=0; \
	case "$@" in \
	*-frame-group-live) src="$(CURDIR)/docs/qualification/dec31/trace-frame-group"; base=$$(cat "$$src/base"); runs="framegroup-1 frame-1 group-1 frame-2 group-2 framegroup-2 group-3 framegroup-3 frame-3"; links=1;; \
	*-group37-live) src="$(CURDIR)/docs/qualification/dec31/trace-group37"; base=$$(cat "$$src/base"); runs="group37-1 serial37-1 group-1 serial37-2 group-2 group37-2 group-3 group37-3 serial37-3"; faults=; links=1;; \
	*-serial37-live) src="$(CURDIR)/docs/qualification/dec31/trace-serial37"; base=$$(cat "$$src/base"); runs="serial37-1 asym-1 stock-1 asym-2 stock-2 serial37-2 stock-3 serial37-3 asym-3"; faults=; links=1;; \
	*-four-live) src="$(CURDIR)/docs/qualification/dec31/trace-four"; base=$$(cat "$$src/base"); runs="four-1 inline-1 stock-1 inline-2 stock-2 four-2 stock-3 four-3 inline-3"; faults=; links=1;; \
	*-inline-live) src="$(CURDIR)/docs/qualification/dec31/trace-inline"; base=$$(cat "$$src/base"); runs="inline-1 prefix-1 stock-1 prefix-2 stock-2 inline-2 stock-3 inline-3 prefix-3"; faults=; links=1;; \
	*-prefix-live) src="$(CURDIR)/docs/qualification/dec31/trace-prefix"; base=$$(cat "$$src/base"); runs="prefix-1 group-1 stock-1 group-2 stock-2 prefix-2 stock-3 prefix-3 group-3"; faults=; links=1;; \
	*-pair-words-live) src="$(CURDIR)/docs/qualification/dec31/trace-pair-words"; base=$$(cat "$$src/base"); runs='trial-1 stock-1 scalar-1 stock-2 scalar-2 trial-2 scalar-3 trial-3 stock-3';; \
	*-scalar-live) src="$$src/scalar"; runs='trial-1 stock-1 stock-2 trial-2 trial-3 stock-3';; \
	*) runs='trial-1 stock-1 chain-1 stock-2 chain-2 trial-2 chain-3 trial-3 stock-3';; esac; \
	cd "$(TRACE_FRAME_LAB)"; exec 9<.; flock -n 9; \
	test "$$(git rev-parse HEAD)" = "$$base"; test -z "$$(git status --porcelain)"; \
	test "$$(pwd -P)" = "$$(git rev-parse --show-toplevel)"; \
	mkdir "$$out"; mkdir "$$out/paired"; applied=; \
	restore() { if test -n "$$applied"; then git apply -R "$$applied" || exit 2; applied=; fi; }; \
	trap restore EXIT; trap 'exit 130' INT TERM HUP; \
	unset SCHED_WORK MAKEFLAGS MAKELEVEL MFLAGS MAKEOVERRIDES; \
	for n in $$runs rx $$faults restored; do \
		test -z "$$(git status --porcelain)"; target=test-trace-paired; expected=0; \
		case "$$n" in stock-*|restored) v=;; group-*) v=group;; scalar-*) v=scalar;; chain-*) v=chain;; rx) v=trial; target=test-serial-rx-pressure;; \
		fault|dirty) v=$$n; expected=2;; *) v=trial;; esac; \
		if test -n "$$v"; then \
			archive="$$src/$$v.patch.gz"; if test "$$v" = group; then archive="$$src/../trace-group/trial.patch.gz"; fi; \
			if test "$@" = qualification-trace-frame-group-live; then case "$$n" in frame-*) archive="$$src/../trace-status-frame/trial.patch.gz";; esac; fi; \
			if test "$@" = qualification-trace-group37-live; then case "$$n" in serial37-*) archive="$$src/../trace-serial37/trial.patch.gz";; esac; fi; \
			if test "$@" = qualification-trace-serial37-live; then case "$$n" in asym-*) archive="$$src/../trace-asymmetric/asym.patch.gz";; esac; fi; \
			if test "$@" = qualification-trace-four-live; then case "$$n" in inline-*) archive="$$src/../trace-inline/trial.patch.gz";; esac; fi; \
			if test "$@" = qualification-trace-inline-live; then case "$$n" in prefix-*) archive="$$src/../trace-prefix/trial.patch.gz";; esac; fi; \
			gzip -dc "$$archive" >"$$out/$$v.patch"; \
			git apply "$$out/$$v.patch"; applied="$$out/$$v.patch"; \
		fi; \
		echo "$$n $$(date -u +%FT%TZ)" | tee -a "$$out/order"; f="$$out/paired/$$n"; rc=0; \
		timeout -k 10 580 make -j4 "$$target" QEMU_TEST_TIMEOUT=300 >"$$f.log" 2>&1 || rc=$$?; \
		restore; echo "$$rc" >"$$f.rc"; gzip -n "$$f.log"; \
		test -z "$$(git status --porcelain)"; test "$$rc" = "$$expected"; \
		if test "$$expected" = 2; then \
			case "$$n" in dirty) reason='noncanonical serial status reply';; *) reason='unexpected idle slot status';; esac; \
			zgrep -Fxq "FAIL [board=qemu_virt_aarch64]: [child-spawn-parent] FAIL $$reason" "$$f.log.gz"; \
		fi; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$f.sha256"; \
		if test "$$links" = 1; then sha256sum _build/qemu_virt_aarch64/child_spawn_parent.elf _build/qemu_virt_aarch64/log_drain.elf >"$$f.elf"; fi; \
		if test "$@" = qualification-trace-frame-group-live; then sha256sum _build/qemu_virt_aarch64/serial_pd.elf >>"$$f.elf"; fi; \
		if test "$$n" = "$${runs%% *}"; then \
			llvm-objdump -d --disassemble-symbols=serial_pd_main _build/qemu_virt_aarch64/serial_pd.elf >"$$out/service.asm"; \
			llvm-objdump -d --disassemble-symbols=run_generation _build/qemu_virt_aarch64/child_spawn_parent.elf >"$$out/requester.asm"; \
			gzip -n "$$out/"*.asm; \
		fi; \
	done

.PHONY: qualification-trace-status-scalar-replay qualification-trace-status-scalar-screen
qualification-trace-status-scalar-screen: export STATUS_SCALAR_SCREEN := 1
qualification-trace-status-scalar-replay qualification-trace-status-scalar-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-status-frame/scalar
qualification-trace-status-scalar-replay qualification-trace-status-scalar-screen: BATCH_REPLAY := budget::residency::admission::release::status_scalar

.PHONY: qualification-trace-status-frame-replay qualification-trace-status-frame-screen
qualification-trace-status-frame-screen: export STATUS_FRAME_SCREEN := 1
qualification-trace-status-frame-replay qualification-trace-status-frame-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-status-frame
qualification-trace-status-frame-replay qualification-trace-status-frame-screen: BATCH_REPLAY := budget::residency::admission::release::status_frame

.PHONY: qualification-trace-status-chain-replay qualification-trace-status-chain-screen
qualification-trace-status-chain-screen: export STATUS_CHAIN_SCREEN := 1
qualification-trace-status-chain-replay qualification-trace-status-chain-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-status-chain
qualification-trace-status-chain-replay qualification-trace-status-chain-screen: BATCH_REPLAY := budget::residency::admission::release::status_chain

.PHONY: qualification-trace-repeat-status-replay qualification-trace-repeat-status-screen
qualification-trace-repeat-status-screen: export REPEAT_STATUS_SCREEN := 1
qualification-trace-repeat-status-replay qualification-trace-repeat-status-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-repeat-status
qualification-trace-repeat-status-replay qualification-trace-repeat-status-screen: BATCH_REPLAY := budget::residency::admission::release::repeat_status

.PHONY: qualification-trace-asym-drain-replay
qualification-trace-asym-drain-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-asym-drain
qualification-trace-asym-drain-replay: BATCH_REPLAY := budget::residency::admission::release::turn::ready_drain::unequal_periods

.PHONY: qualification-trace-ready-drain-replay
.PHONY: qualification-trace-ready-spans-replay
qualification-trace-ready-drain-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-ready-drain
qualification-trace-ready-spans-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-ready-spans
qualification-trace-ready-drain-replay: BATCH_REPLAY := budget::residency::admission::release::turn::ready_drain::replay
qualification-trace-ready-spans-replay: BATCH_REPLAY := budget::residency::admission::release::turn::ready_spans::replay

.PHONY: qualification-trace-ready-irq-replay qualification-trace-ready-irq-screen
qualification-trace-ready-irq-screen: export TRACE_IRQ_EIGHT_SCREEN := 1
qualification-trace-ready-irq-replay qualification-trace-ready-irq-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-ready-irq
qualification-trace-ready-irq-replay qualification-trace-ready-irq-screen: BATCH_REPLAY := budget::residency::admission::release::turn::ready_irq

.PHONY: qualification-trace-irq-eight-replay qualification-trace-irq-eight-screen
qualification-trace-irq-eight-screen: export TRACE_IRQ_EIGHT_SCREEN := 1
qualification-trace-irq-eight-replay qualification-trace-irq-eight-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-irq-eight
qualification-trace-irq-eight-replay qualification-trace-irq-eight-screen: BATCH_REPLAY := budget::residency::admission::release::turn::irq_eight

.PHONY: qualification-trace-carry-replay qualification-trace-carry-screen
qualification-trace-carry-replay qualification-trace-carry-screen: test-trace-carry test-trace-scalar
qualification-trace-carry-screen: export CARRY_SCREEN := 1
qualification-trace-carry-replay qualification-trace-carry-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-carry
qualification-trace-carry-replay qualification-trace-carry-screen: BATCH_REPLAY := budget::residency::admission::release::turn::carry

qualification-trace-yield-words-replay: test-trace-yield-words
qualification-trace-yield-words-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-yield-words
qualification-trace-yield-words-replay: BATCH_REPLAY := budget::residency::admission::release::turn::yield_words

.PHONY: test-trace-turn-tag qualification-trace-turn-tag-replay
test-trace-turn-tag:
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	mkdir -p "$$dir/tests/platform" "$$dir/services/log-drain"; \
	cp tests/platform/test_log_serial.c "$$dir/tests/platform/"; \
	src=services/log-drain/log_drain.c; \
	gzip -dc docs/qualification/dec29/trace-turn-tag/collector.patch.gz >"$$dir/trial.patch"; \
	patch --batch --fuzz=0 -o "$$dir/trial.c" "$$src" <"$$dir/trial.patch"; \
	for variant in STOCK TRIAL; do \
		if test "$$variant" = TRIAL; then src="$$dir/trial.c"; fi; \
		sed '/^static uint32_t uart_tag(/i static unsigned label_calls;' "$$src" | \
			sed '/^static uint32_t uart_tag(/{n;s/^{/{ ++label_calls;/;}' >"$$dir/services/log-drain/log_drain.c"; \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Wno-unused-function -UNDEBUG -fno-strict-aliasing \
			-DAGENTOS_TEST_HOST -DTEST_CONFIGURED_RINGS -DTEST_LABEL_$$variant \
			-iquote kernel/agentos-root-task/include -iquote tests/platform -iquote services/log-drain \
			-I platform/include -pthread "$$dir/tests/platform/test_log_serial.c" \
			tests/platform/log_serial_driver.c -o "$$dir/test"; \
		echo "$$variant"; timeout -k 2 30 "$$dir/test"; \
	done

qualification-trace-turn-tag-replay: test-trace-turn-tag
qualification-trace-turn-tag-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-turn-tag
qualification-trace-turn-tag-replay: BATCH_REPLAY := budget::residency::admission::release::turn::replay_turn_tag

.PHONY: qualification-trace-frozen-child-replay
qualification-trace-frozen-child-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-frozen-child
qualification-trace-frozen-child-replay: BATCH_REPLAY := budget::residency::admission::release::turn::frozen_child

.PHONY: qualification-trace-irq-turn-replay
qualification-trace-irq-turn-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-irq-turn
qualification-trace-irq-turn-replay: BATCH_REPLAY := budget::residency::admission::release::turn::irq_turn

.PHONY: qualification-trace-turn-replay
qualification-trace-turn-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-admission
qualification-trace-turn-replay: BATCH_REPLAY := budget::residency::admission::release::turn::replay

.PHONY: qualification-trace-phase-replay qualification-trace-phase-screen
qualification-trace-phase-replay qualification-trace-phase-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-phase
qualification-trace-phase-replay: BATCH_REPLAY := budget::residency::admission::release::phase::replay
qualification-trace-phase-screen: BATCH_REPLAY := budget::residency::admission::release::phase::screen

.PHONY: qualification-trace-requester-cross-replay qualification-trace-requester-cross-screen
qualification-trace-requester-cross-replay qualification-trace-requester-cross-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-requester-cross
qualification-trace-requester-cross-replay: BATCH_REPLAY := budget::residency::admission::release::replay_requester_cross
qualification-trace-requester-cross-screen: BATCH_REPLAY := budget::residency::admission::release::screen_requester_cross

.PHONY: qualification-trace-collector-refills-replay
qualification-trace-collector-refills-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-collector-refills
qualification-trace-collector-refills-replay: BATCH_REPLAY := budget::residency::admission::release::replay_collector_refills

.PHONY: qualification-trace-credit-replay
qualification-trace-credit-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-drain-credit
qualification-trace-credit-replay: BATCH_REPLAY := budget::residency::admission::release::replay_credit
qualification-trace-credit-replay: test-trace-drain-credit

.PHONY: qualification-trace-words-replay
qualification-trace-words-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-words
qualification-trace-words-replay: BATCH_REPLAY := budget::residency::admission::release::replay_words

.PHONY: qualification-trace-context-reuse-replay
.PHONY: qualification-trace-quarter-replay qualification-trace-quarter-screen
qualification-trace-quarter-screen: export QUARTER_SCREEN := 1
qualification-trace-quarter-replay qualification-trace-quarter-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec30/trace-quarter
qualification-trace-quarter-replay qualification-trace-quarter-screen: BATCH_REPLAY := budget::residency::admission::release::replay_quarter

.PHONY: qualification-trace-retained-burst-replay qualification-trace-retained-burst-screen
qualification-trace-retained-burst-screen: export RETAINED_BURST_SCREEN := 1
qualification-trace-retained-burst-replay qualification-trace-retained-burst-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-retained-burst
qualification-trace-retained-burst-replay qualification-trace-retained-burst-screen: BATCH_REPLAY := budget::residency::admission::release::replay_retained_burst

.PHONY: qualification-child-timeout-replay
qualification-child-timeout-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-child-timeout
qualification-child-timeout-replay: BATCH_REPLAY := budget::residency::admission::release::replay_timeout
qualification-trace-context-reuse-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-context-reuse
qualification-trace-context-reuse-replay: BATCH_REPLAY := budget::residency::admission::release::replay_retained

.PHONY: qualification-trace-child-budget-replay
qualification-trace-child-budget-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-child-budget
qualification-trace-child-budget-replay: BATCH_REPLAY := budget::residency::admission::release::child_budget::replay

.PHONY: qualification-trace-yield-space-replay
qualification-trace-yield-space-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-yield-space
qualification-trace-yield-space-replay: BATCH_REPLAY := budget::residency::admission::release::replay_yield_space

.PHONY: qualification-trace-idle-call-replay
qualification-trace-idle-call-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-idle-call
qualification-trace-idle-call-replay: BATCH_REPLAY := budget::residency::admission::release::replay_idle_call
.PHONY: qualification-trace-tagfast-replay
qualification-trace-tagfast-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-tagfast
qualification-trace-tagfast-replay: BATCH_REPLAY := budget::residency::admission::release::replay_tagfast

.PHONY: qualification-trace-twin-replay
qualification-trace-twin-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-twin
qualification-trace-twin-replay: BATCH_REPLAY := budget::residency::admission::release::replay_twin

.PHONY: qualification-trace-chunk-replay
qualification-trace-chunk-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-chunk
qualification-trace-chunk-replay: BATCH_REPLAY := budget::residency::admission::release::replay_chunk

.PHONY: qualification-trace-yield-call-replay
qualification-trace-yield-call-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-yield-call
qualification-trace-yield-call-replay: BATCH_REPLAY := budget::residency::admission::release::replay_yield_call

.PHONY: qualification-trace-short-span-replay
qualification-trace-short-span-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-short-span
qualification-trace-short-span-replay: BATCH_REPLAY := budget::residency::admission::release::replay_short_span

.PHONY: qualification-trace-unswitch-replay
qualification-trace-unswitch-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-unswitch
qualification-trace-unswitch-replay: BATCH_REPLAY := budget::residency::admission::release::replay_unswitch

.PHONY: qualification-trace-request40-replay
qualification-trace-request40-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-request40
qualification-trace-request40-replay: BATCH_REPLAY := budget::residency::admission::release::replay_request40

.PHONY: qualification-trace-yield-peel-replay qualification-trace-yield-peel-screen
qualification-trace-yield-peel-replay qualification-trace-yield-peel-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-yield-peel
qualification-trace-yield-peel-replay: BATCH_REPLAY := budget::residency::admission::release::cursor::replay_yield_peel
qualification-trace-yield-peel-screen: BATCH_REPLAY := budget::residency::admission::release::cursor::screen_yield_peel

.PHONY: qualification-trace-cursor-replay qualification-trace-cursor-screen
qualification-trace-cursor-replay qualification-trace-cursor-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-even-span
qualification-trace-cursor-replay: BATCH_REPLAY := budget::residency::admission::release::cursor::replay_cursor
qualification-trace-cursor-screen: BATCH_REPLAY := budget::residency::admission::release::cursor::screen_cursor

.PHONY: qualification-trace-mask-check qualification-trace-mask-replay qualification-trace-mask-screen
qualification-trace-mask-check:
	@set -eu; d=docs/qualification/dec28/trace-decision-mask; \
		work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
		gzip -dc "$$d/mask.patch.gz" >"$$work/mask.patch"; \
		sed -n '/^+.*BEGIN decision mask/,/^+.*END decision mask/s/^+//p' "$$work/mask.patch" >"$$work/mask.h"; \
		gzip -dc "$$d/aligned.patch.gz" >"$$work/aligned.patch"; \
		sed -n '/^+.*BEGIN decision mask/,/^+.*END decision mask/s/^+//p' "$$work/aligned.patch" >"$$work/aligned.h"; \
		cmp "$$work/mask.h" "$$work/aligned.h"; \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror -I"$$work" "$$d/check.c" -o "$$work/check"; \
		"$$work/check"
qualification-trace-mask-replay qualification-trace-mask-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-decision-mask
qualification-trace-mask-replay: BATCH_REPLAY := budget::residency::admission::release::replay_mask
qualification-trace-mask-screen: BATCH_REPLAY := budget::residency::admission::release::screen_mask

.PHONY: qualification-trace-span-fit-replay
qualification-trace-span-fit-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-span-fit
qualification-trace-span-fit-replay: BATCH_REPLAY := budget::residency::admission::release::replay_span_fit

.PHONY: qualification-trace-call-spans-replay
qualification-trace-call-spans-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-call-spans
qualification-trace-call-spans-replay: BATCH_REPLAY := budget::residency::admission::release::replay_call_spans

.PHONY: qualification-trace-wake-bounds-replay
qualification-trace-wake-bounds-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-wake-bounds
qualification-trace-wake-bounds-replay: BATCH_REPLAY := budget::residency::admission::release::replay_wake_bounds

.PHONY: qualification-trace-status-words-replay
qualification-trace-status-words-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-status-words
qualification-trace-status-words-replay: BATCH_REPLAY := budget::residency::admission::release::replay_status_words
.PHONY: qualification-trace-short-call-replay
qualification-trace-short-call-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-short-call
qualification-trace-short-call-replay: BATCH_REPLAY := budget::residency::admission::release::replay_short_call

.PHONY: qualification-trace-mr-call-replay
qualification-trace-mr-call-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec28/trace-mr-call
qualification-trace-mr-call-replay: BATCH_REPLAY := budget::residency::admission::release::replay_mr_call

.PHONY: qualification-trace-compact-replay
qualification-trace-compact-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec27/trace-compact
qualification-trace-compact-replay: BATCH_REPLAY := budget::residency::admission::release::replay_compact

.PHONY: qualification-trace-call-replay
qualification-trace-call-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec27/trace-call
qualification-trace-call-replay: BATCH_REPLAY := budget::residency::admission::release::replay_call

.PHONY: qualification-trace-outline-replay
qualification-trace-outline-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-outline
qualification-trace-outline-replay: BATCH_REPLAY := budget::residency::admission::release::replay_outline

.PHONY: qualification-trace-window-replay
qualification-trace-window-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-window
qualification-trace-window-replay: BATCH_REPLAY := budget::residency::admission::release::replay_window

.PHONY: qualification-trace-split-replay
qualification-trace-split-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-budget
qualification-trace-split-replay: BATCH_REPLAY := budget::residency::admission::release::replay_split

.PHONY: qualification-trace-short-direct-replay
qualification-trace-short-direct-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-short-direct
qualification-trace-short-direct-replay: BATCH_REPLAY := budget::residency::admission::release::replay_short_direct
.PHONY: qualification-trace-sporadic-irq-replay
qualification-trace-sporadic-irq-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-sporadic-irq
qualification-trace-sporadic-irq-replay: BATCH_REPLAY := budget::residency::admission::release::replay_sporadic_irq
.PHONY: qualification-trace-encoded-replay
qualification-trace-encoded-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-encoded
qualification-trace-encoded-replay: BATCH_REPLAY := budget::residency::admission::release::replay_encoded
.PHONY: qualification-trace-quick-replay
qualification-trace-quick-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-quick
qualification-trace-quick-replay: BATCH_REPLAY := budget::residency::admission::release::replay_quick
.PHONY: qualification-trace-mid-replay
qualification-trace-mid-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-mid
qualification-trace-mid-replay: BATCH_REPLAY := budget::residency::admission::release::replay_mid
.PHONY: qualification-trace-duo-replay
.PHONY: qualification-trace-blend-replay
qualification-trace-duo-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-duo
qualification-trace-blend-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-blend
qualification-trace-duo-replay: BATCH_REPLAY := budget::residency::admission::release::replay_duo
qualification-trace-blend-replay: BATCH_REPLAY := budget::residency::admission::release::replay_blend

.PHONY: qualification-trace-tags-replay
qualification-trace-tags-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-tags
qualification-trace-tags-replay: BATCH_REPLAY := budget::residency::admission::release::replay_tags

.PHONY: qualification-trace-scan-replay
qualification-trace-scan-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-scan
qualification-trace-scan-replay: BATCH_REPLAY := budget::residency::admission::release::replay_scan
.PHONY: qualification-trace-joint-replay
qualification-trace-joint-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-joint
qualification-trace-joint-replay: BATCH_REPLAY := budget::residency::admission::release::replay_joint
.PHONY: qualification-trace-edges-replay
qualification-trace-edges-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-edges
qualification-trace-edges-replay: BATCH_REPLAY := budget::residency::admission::release::replay_edges
.PHONY: qualification-trace-pack-replay
qualification-trace-pack-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-pack
qualification-trace-pack-replay: BATCH_REPLAY := budget::residency::admission::release::replay_pack
.PHONY: qualification-trace-blocks-replay
qualification-trace-blocks-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-blocks
qualification-trace-blocks-replay: BATCH_REPLAY := budget::residency::admission::release::replay_blocks
.PHONY: qualification-trace-tune-replay
qualification-trace-tune-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec26/trace-tune
qualification-trace-tune-replay: BATCH_REPLAY := budget::residency::admission::release::replay_tune
.PHONY: qualification-trace-reset-replay
qualification-trace-reset-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec25/trace-reset
qualification-trace-reset-replay: BATCH_REPLAY := budget::residency::admission::release::replay_reset
.PHONY: qualification-trace-release-replay
qualification-trace-release-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec25/trace-release
qualification-trace-release-replay: BATCH_REPLAY := budget::residency::admission::release::replay_release

.PHONY: qualification-trace-service-period-replay
qualification-trace-service-period-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec25/trace-service-period
qualification-trace-service-period-replay: BATCH_REPLAY := budget::residency::admission::replay_periods

.PHONY: qualification-trace-admission-replay
qualification-trace-admission-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec25/trace-scaled
qualification-trace-admission-replay: BATCH_REPLAY := budget::residency::admission::replay_admission
qualification-trace-residency-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec25/trace-resident
qualification-trace-residency-replay: BATCH_REPLAY := budget::residency::replay_residency
qualification-trace-pressure-entry-replay: BATCH_REPLAY := budget::pressure_entry::new_pressure_entry
qualification-trace-donor-replay: BATCH_REPLAY := batch_budget::batch_end::donor::new_donor
qualification-trace-batch-end-replay: BATCH_REPLAY := batch_budget::batch_end::new_batch_end
qualification-trace-batch-budget-replay: BATCH_REPLAY := batch_budget::new_batch_transfers
qualification-trace-park-poll-replay qualification-serial-child-replay qualification-trace-yield-window-replay qualification-trace-yield-window-screen \
qualification-trace-yield-peel-replay qualification-trace-yield-peel-screen \
qualification-trace-cursor-replay qualification-trace-cursor-screen \
qualification-trace-mask-replay qualification-trace-mask-screen \
qualification-trace-span-fit-replay \
qualification-trace-phase-replay qualification-trace-phase-screen \
qualification-trace-requester-cross-replay qualification-trace-requester-cross-screen \
qualification-trace-collector-refills-replay qualification-trace-credit-replay \
qualification-trace-quarter-replay qualification-trace-quarter-screen \
qualification-trace-retained-burst-replay qualification-trace-retained-burst-screen \
qualification-trace-request100-replay qualification-trace-request100-screen \
qualification-trace-request-depth-replay qualification-trace-request-depth-screen \
qualification-trace-cross-order-replay \
qualification-trace-invert-replay \
qualification-trace-oneway-replay qualification-trace-oneway-screen \
qualification-trace-long-serial-replay qualification-trace-long-serial-screen \
qualification-trace-offset-replay qualification-trace-offset-screen \
qualification-trace-lanes-replay qualification-trace-lanes-screen \
qualification-trace-group-replay qualification-trace-group-screen \
qualification-trace-joined-replay qualification-trace-joined-screen \
qualification-trace-prefix-replay qualification-trace-prefix-screen \
qualification-trace-inline-replay qualification-trace-inline-screen \
qualification-trace-four-replay qualification-trace-four-screen \
qualification-trace-frame-flip-replay \
qualification-trace-fifo32-replay qualification-trace-fifo32-screen \
qualification-trace-fifo15-replay qualification-trace-fifo15-screen \
qualification-trace-fifo3-replay qualification-trace-fifo3-screen \
qualification-trace-fifo28-replay qualification-trace-fifo28-screen \
qualification-trace-fifohalf-replay qualification-trace-fifohalf-screen \
qualification-trace-fifo25-replay qualification-trace-fifo25-screen \
qualification-trace-rq20-replay qualification-trace-rq20-screen \
qualification-trace-serial32-replay qualification-trace-serial32-screen \
qualification-trace-serial17-replay qualification-trace-serial17-screen \
qualification-trace-midcarry-replay qualification-trace-midcarry-screen \
qualification-trace-midfifo-replay qualification-trace-midfifo-screen \
qualification-trace-all25-replay qualification-trace-all25-screen \
qualification-trace-frame-mid-replay qualification-trace-frame-mid-screen \
qualification-trace-frame-five-replay qualification-trace-frame-five-screen \
qualification-trace-fifo16-replay qualification-trace-fifo16-screen \
qualification-trace-serial-half-replay qualification-trace-serial-half-screen \
qualification-trace-batch-register-replay qualification-trace-batch-register-screen \
qualification-trace-requester-half-replay qualification-trace-requester-half-screen \
qualification-trace-trio-replay qualification-trace-trio-screen \
qualification-trace-frame-period-replay qualification-trace-frame-period-screen \
qualification-trace-frame-phases-replay qualification-trace-fifo-slices-replay qualification-trace-fifo-drain-replay \
qualification-trace-frame-group-replay qualification-trace-frame-group-screen \
qualification-trace-group37-replay qualification-trace-group37-screen \
qualification-trace-serial37-replay qualification-trace-serial37-screen \
qualification-trace-deep-group-replay qualification-trace-deep-group-screen \
qualification-trace-serial20-replay qualification-trace-serial20-screen \
qualification-trace-unblock-replay qualification-trace-unblock-screen \
qualification-trace-refill-pair-replay qualification-trace-refill-pair-screen \
qualification-trace-serial10-replay qualification-trace-serial10-screen \
qualification-trace-status-edges-replay \
qualification-trace-queue-edges-replay \
qualification-trace-budget-edges-replay \
qualification-trace-retry-ranks-replay \
qualification-trace-deep-phases-replay \
qualification-trace-asymmetric-replay qualification-trace-asymmetric-screen \
qualification-trace-deep-irq-replay qualification-trace-deep-irq-screen \
qualification-trace-short-pair-replay qualification-trace-short-pair-screen \
qualification-trace-short-refill-replay qualification-trace-short-refill-screen \
qualification-trace-serial-period-replay qualification-trace-serial-period-screen \
qualification-trace-host-placement-replay qualification-trace-host-placement-screen \
qualification-trace-dual-period-replay qualification-trace-dual-period-screen \
qualification-trace-deep-sporadic-replay qualification-trace-deep-sporadic-screen \
qualification-trace-endpoint-replay qualification-trace-endpoint-sender qualification-trace-endpoint-server qualification-trace-endpoint-phases \
qualification-trace-status-scalar-replay qualification-trace-status-scalar-screen \
qualification-trace-pair-words-replay qualification-trace-pair-words-screen \
qualification-trace-status-frame-replay qualification-trace-status-frame-screen \
qualification-trace-status-chain-replay qualification-trace-status-chain-screen \
qualification-trace-repeat-status-replay qualification-trace-repeat-status-screen \
qualification-trace-asym-drain-replay \
qualification-trace-ready-drain-replay \
qualification-trace-ready-spans-replay \
qualification-trace-ready-irq-replay qualification-trace-ready-irq-screen \
qualification-trace-irq-eight-replay qualification-trace-irq-eight-screen \
qualification-trace-fold-replay qualification-trace-fold-screen \
qualification-trace-carry-replay qualification-trace-carry-screen \
qualification-trace-yield-words-replay qualification-trace-turn-tag-replay qualification-trace-frozen-child-replay qualification-trace-irq-turn-replay qualification-child-timeout-replay qualification-trace-turn-replay qualification-trace-words-replay qualification-trace-context-reuse-replay qualification-trace-child-budget-replay qualification-trace-yield-space-replay qualification-trace-idle-call-replay \
qualification-trace-tagfast-replay qualification-trace-request40-replay qualification-trace-call-spans-replay qualification-trace-twin-replay qualification-trace-chunk-replay qualification-trace-yield-call-replay qualification-trace-short-span-replay qualification-trace-unswitch-replay qualification-trace-wake-bounds-replay qualification-trace-status-words-replay qualification-trace-batch-budget-replay qualification-trace-batch-end-replay qualification-trace-donor-replay qualification-trace-pressure-entry-replay qualification-trace-residency-replay qualification-trace-admission-replay qualification-trace-service-period-replay qualification-trace-release-replay qualification-trace-reset-replay qualification-trace-tune-replay qualification-trace-blocks-replay qualification-trace-pack-replay qualification-trace-edges-replay qualification-trace-joint-replay qualification-trace-scan-replay qualification-trace-tags-replay qualification-trace-blend-replay qualification-trace-duo-replay qualification-trace-mid-replay qualification-trace-quick-replay qualification-trace-encoded-replay qualification-trace-window-replay qualification-trace-compact-replay qualification-trace-mr-call-replay qualification-trace-short-call-replay qualification-trace-call-replay qualification-trace-outline-replay qualification-trace-split-replay qualification-trace-short-direct-replay qualification-trace-sporadic-irq-replay qualification-trace-exact-replay qualification-trace-merged-replay qualification-trace-dense-replay qualification-trace-idle-replay qualification-trace-fixed-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::calls::$(BATCH_REPLAY)) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-host-wait-replay
qualification-trace-host-wait-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec29/trace-host-wait
qualification-trace-host-wait-replay:
	@test -n "$$SCHED_WORK"
	@report=$$(cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::trace_series::host_wait::replay_host_wait) || { printf "%s\n" "$$report"; exit 1; }; \
	printf "%s\n" "$$report"; \
	printf "%s\n" "$$report" | grep -Fq "test result: ok. 1 passed; 0 failed"

.PHONY: qualification-trace-wait-replay
qualification-trace-wait-replay:
	@test -n "$$SCHED_WORK"
	cargo test --locked --offline -p xtask --test trace_wait -- --ignored --exact new_release_waits

.PHONY: qualification-trace-wait-batch-replay
qualification-trace-wait-batch-replay:
	@test -n "$$SCHED_WORK"
	cargo test --locked --offline -p xtask --test trace_wait -- --ignored --exact batch::capture

.PHONY: qualification-trace-controls-report
qualification-trace-controls-report:
	@test -n "$$TRACE_CONTROLS"
	cargo test --locked --offline -p xtask --lib trace_controls::capture -- --ignored
	@test -s "$$TRACE_CONTROLS/controls.json"
	@test -s "$$TRACE_CONTROLS/labels.json"

.PHONY: qualification-trace-signal-replay
qualification-trace-signal-replay:
	@test -n "$$SCHED_WORK"
	cargo test --locked --offline -p xtask --test trace_wait -- --ignored --exact signal::capture
	@test -s "$$SCHED_WORK/signal.json"

.PHONY: qualification-rocky-efi-fence qualification-nixos-efi-fence
qualification-rocky-efi-fence qualification-nixos-efi-fence: qualification-storage-tools
	AOS_EFI_FENCE=1 AOS_TEST_EFI_MOVE=1 AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" cargo xtask qualify $(patsubst qualification-%-efi-fence,%-efi-session,$@)

.PHONY: test-efi-fence
test-efi-fence: qualification-storage-tools
	AOS_EPOCH_TOOLS="$(abspath $(BUILD_TMP_DIR))" cargo test --locked -p xtask --lib cmd_test::qualification::efi_fence::retained_efi_capability -- --ignored --exact >"$(BUILD_TMP_DIR)/efi-fence-test.log" || { cat "$(BUILD_TMP_DIR)/efi-fence-test.log"; exit 1; }
	@cat "$(BUILD_TMP_DIR)/efi-fence-test.log"
	@grep -q "test result: ok. 1 passed; 0 failed" "$(BUILD_TMP_DIR)/efi-fence-test.log"

.PHONY: qualification-trace-packed-replay
qualification-trace-packed-replay:
	AOS_TRACE_PAIRED=packed-replay cargo xtask qualify trace-series

.PHONY: qualification-trace-thread-probe
qualification-trace-thread-probe: TRACE_PROBE_FLAGS := -D_GNU_SOURCE -DAOS_BATCH_OBSERVER=1 -DAOS_THREAD_OBSERVER=1
qualification-trace-thread-probe: qualification-trace-wait-probe

.PHONY: qualification-trace-pause-probe
qualification-trace-pause-probe: TRACE_PROBE_FLAGS := -D_GNU_SOURCE -DAOS_BATCH_OBSERVER=1 -DAOS_THREAD_OBSERVER=1 -DAOS_THREAD_PAUSE=1
qualification-trace-pause-probe: qualification-trace-wait-probe

# Dedicated output tree. Move only this test's products, never a caller's image.
.PHONY: test-parallel-bundle
test-parallel-bundle:
	@mkdir -p _build/evidence
	@set -eu; \
	dir=$$(mktemp -d "$(CURDIR)/_build/evidence/parallel-bundle.XXXXXXXX"); \
	echo "Parallel bundle evidence: $$dir"; \
	for product in clean agentos_pd_bundle.bin agentos_pd_manifest.bin boot_manifest_pubkey.h all; do \
		case "$$product" in \
			clean) ;; \
			all) mkdir "$$dir/prior"; mv "$$dir/agentos_pd_bundle.bin" "$$dir/agentos_pd_manifest.bin" "$$dir/boot_manifest_pubkey.h" "$$dir/prior/" ;; \
			*) mv "$$dir/$$product" "$$dir/prior-$$product" ;; \
		esac; \
		log="$$dir/$$product.log"; \
		timeout -k 15 360 $(MAKE) -j4 build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=4 BUILD_DIR="$$dir" >"$$log" 2>&1 || { tail -30 "$$log"; exit 1; }; \
		test "$$(grep -c '^\[gen-pd-bundle\] wrote .*agentos_pd_bundle.bin:' "$$log")" = 1 || { echo "expected one writer in $$log"; exit 1; }; \
		test -s "$$dir/boot_manifest_pubkey.h"; \
		for section in bundle manifest; do \
			file="$$dir/agentos_pd_$$section"; \
			test -s "$$file.bin"; \
			llvm-objcopy --dump-section ".pd_$$section=$$file.extracted" "$$file.o" "$$file.copy"; \
			cmp "$$file.bin" "$$file.extracted"; \
		done; \
		(cd "$$dir" && sha256sum agentos.img agentos_pd_bundle.bin agentos_pd_manifest.bin boot_manifest_pubkey.h >"$$product.sha256"); \
		cmp "$$dir/clean.sha256" "$$dir/$$product.sha256"; \
		echo "PASS: $$product, one writer and matching embedded objects"; \
	done

# Optional Linux lab. No native device authority or MPI dependency in OS images.
CM5_CC ?= mpicc.mpich
CM5_LIBS ?= -lvulkan
CM5_LAB ?= $(BUILD_TMP_DIR)/cm5-pool
CM5_MPI ?= mpiexec.hydra
# These local ranks need compute only. Avoid X server discovery by hwloc
# when a remote management session supplies an unusable display.
CM5_RUN = env -u DISPLAY -u WAYLAND_DISPLAY HWLOC_COMPONENTS=-gl "$(CM5_LAB)/local-run" /usr/bin/timeout -k 5 90 $(CM5_MPI)
CM5_BIN = $(CM5_LAB)/check
CM5_SHADER = $(CM5_LAB)/affine.spv
CM5_RUNTIME = tools/cm5-pool/launch.c tools/cm5-pool/compute.c
CM5_COMMON = $(CM5_RUNTIME) tools/cm5-pool/check.c
CM5_SOURCES = tools/cm5-pool/pool.c $(CM5_COMMON)

.PHONY: test-cm5-buffer-ranges
test-host: test-cm5-buffer-ranges
test-cm5-buffer-ranges:
	@mkdir -p "$(BUILD_TMP_DIR)"
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -UNDEBUG tools/cm5-pool/test_buffers.c -o "$(BUILD_TMP_DIR)/test-cm5-buffers"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-cm5-buffers"

.PHONY: test-cm5-streams
qualification-cm5-pool: test-cm5-streams
test-cm5-streams:
	@mkdir -p "$(CM5_LAB)"
	$(CM5_NET_CC) -UNDEBUG $(CM5_RUNTIME) tools/cm5-pool/test_streams.c -lvulkan -o "$(CM5_LAB)/test-streams"
	@OMP_DYNAMIC=FALSE timeout -k 5 60 "$(CM5_LAB)/test-streams"

.PHONY: test-cm5-page-size
test-cm5-page-size:
	@mkdir -p "$(CM5_LAB)"
	$(CM5_NET_CC) -UNDEBUG $(CM5_RUNTIME) tools/cm5-pool/test_page_size.c -lvulkan -o "$(CM5_LAB)/test-page-size"
	@ulimit -c 0; OMP_DYNAMIC=FALSE timeout -k 5 60 "$(CM5_LAB)/test-page-size"

.PHONY: test-cm5-probe-binding
test-cm5-probe-binding:
	@mkdir -p "$(CM5_LAB)"
	spirv-as --target-env vulkan1.1 tools/cm5-pool/affine.spvasm -o "$(CM5_LAB)/binding.spv"
	spirv-val --target-env vulkan1.1 "$(CM5_LAB)/binding.spv"
	$(CM5_NET_CC) -UNDEBUG -DCM5_POOL_TEST $(CM5_RUNTIME) tools/cm5-pool/test_probe_binding.c -lvulkan -o "$(CM5_LAB)/test-binding"
	@set -eu; log="$(CM5_LAB)/binding.log"; \
	OMP_DYNAMIC=FALSE LP_NUM_THREADS=1 timeout -k 5 90 "$(CM5_LAB)/test-binding" "$(CM5_LAB)/binding.spv" >"$$log" 2>&1 || { rc=$$?; cat "$$log"; exit $$rc; }; \
	cat "$$log"; \
	for field in shader length mode stage probe supervisor header cookie; do \
		test "$$(grep -Fxc "injected completed probe change $$field" "$$log")" = 1; \
		test "$$(grep -Fxc "damaged $$field admission 0" "$$log")" = 1; \
	done; \
	test "$$(grep -Fxc 'probe request changed before reap' "$$log")" = 8

test-cm5-same-boot: test-cm5-affinity

.PHONY: test-cm5-affinity
test-cm5-affinity:
	@mkdir -p "$(CM5_LAB)"
	$(CM5_NET_CC) $(CM5_RUNTIME) tools/cm5-pool/test_affinity.c -Wl,--wrap=waitpid -lvulkan -o "$(CM5_LAB)/test-affinity"
	timeout -k 5 60 "$(CM5_LAB)/test-affinity"

.PHONY: build-cm5-pool qualification-cm5-pool
build-cm5-pool: build-cm5-local-run
	@mkdir -p "$(CM5_LAB)"
	$(CM5_CC) -std=c11 -O2 -Wall -Wextra -Werror -fopenmp $(CM5_CFLAGS) \
		$(CM5_SOURCES) $(CM5_LIBS) -o "$(CM5_BIN)"
	spirv-as --target-env vulkan1.1 tools/cm5-pool/affine.spvasm -o "$(CM5_SHADER)"
	spirv-val --target-env vulkan1.1 "$(CM5_SHADER)"

.PHONY: test-cm5-probe-mpi
test-cm5-probe-mpi: export LP_NUM_THREADS := 1
test-cm5-probe-mpi: export OMP_DYNAMIC := FALSE
test-cm5-probe-mpi: build-cm5-pool
	$(CM5_CC) -std=c11 -O2 -Wall -Wextra -Werror -fopenmp $(CM5_CFLAGS) -DCM5_POOL_TEST \
		tools/cm5-pool/pool.c $(CM5_RUNTIME) tools/cm5-pool/test_mpi_output.c $(CM5_LIBS) -o "$(CM5_BIN)-binding"
	@set -eu; dir=$$(mktemp -d "$(CM5_LAB)/binding.XXXXXXXX"); \
	truncate -s 1572840 "$$dir/zero"; unset CM5_DENY_LAST CM5_SUPERVISOR_FAULT; \
	export CM5_USE_SHADER=1; \
	for fault in receipt-attempt receipt-shader receipt-length receipt-mode receipt-stage receipt-probe receipt-supervisor receipt-device local-attempt device-change driver-change empty-tile; do \
		export CM5_OUTPUT_FILE="$$dir/$$fault.bin"; cp "$$dir/zero" "$$CM5_OUTPUT_FILE"; \
		rc=0; log="$$dir/$$fault.log"; \
		: >"$$log"; set -- "$(CM5_BIN)-binding" software "$(CM5_SHADER)"; \
		if test "$$fault" = local-attempt; then \
			CM5_TEST_RANK_LOG="$$log" $(CM5_RUN) -n 1 env CM5_SUPERVISOR_FAULT=receipt-attempt "$$@" : -n 5 "$$@" >>"$$log" 2>&1 || rc=$$?; \
		else \
			CM5_TEST_RANK_LOG="$$log" $(CM5_RUN) -n 5 "$$@" : -n 1 env CM5_SUPERVISOR_FAULT=$$fault "$$@" >>"$$log" 2>&1 || rc=$$?; \
		fi; \
		echo "$$rc" >"$$log.rc"; test "$$rc" = 2; \
		case $$fault in \
		local-attempt) \
			grep -Fqx "changed completed tile attempt at 0" "$$log"; \
			grep -Fqx "tile request changed before reap" "$$log"; \
			grep -Fqx "map 1 offset 0 rank 0 exit 1 attempt 0" "$$log";; \
		receipt-*) \
			grep -Fqx "changed completed tile $${fault#receipt-} at 81920" "$$log"; \
			grep -Fqx "tile request changed before reap" "$$log"; \
			grep -Fqx "map 1 offset 81920 rank 5 exit 1 attempt 0" "$$log";; \
		empty-tile) grep -Fq 'incomplete tile exited zero' "$$log";; \
		*) grep -Fq 'compute rejected physical != VK_NULL_HANDLE' "$$log";; \
		esac; \
		grep -Fq 'pool rejected compute rejected task' "$$log"; \
		if grep -Eq '"map":|published' "$$log"; then exit 1; fi; \
		cmp "$$dir/zero" "$$CM5_OUTPUT_FILE"; \
		printf '{"fault":"%s","output_untouched":true}\n' "$$fault"; \
	done

.PHONY: test-cm5-mpi-input
qualification-cm5-pool: test-cm5-mpi-input test-cm5-probe-mpi
test-cm5-mpi-input: build-cm5-pool
	@set -eu; dir=$$(mktemp -d "$(CM5_LAB)/input.XXXXXXXX"); \
	mkfifo "$$dir/fifo"; ln -s "$(abspath $(CM5_SHADER))" "$$dir/link"; mkdir "$$dir/directory"; \
	for kind in fifo link directory; do \
		log="$$dir/$$kind.log"; rc=0; \
		$(CM5_RUN) -n 6 "$(CM5_BIN)" software "$$dir/$$kind" >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$log.rc"; cat "$$log"; test "$$rc" = 2; \
		if test "$$kind" = link; then grep -Fxq 'pool rejected fd >= 0' "$$log"; \
		else grep -Fq 'pool rejected !fstat(fd, &st) && S_ISREG(st.st_mode)' "$$log"; fi; \
		if grep -Fq '"map":' "$$log"; then exit 1; fi; \
		printf '{"mpi_shader_rejected":"%s","passed":true}\n' "$$kind"; \
	done

.PHONY: test-cm5-mpi-output
test-cm5-mpi-output: export LP_NUM_THREADS := 1
test-cm5-mpi-output: export OMP_DYNAMIC := FALSE
test-cm5-mpi-output: build-cm5-pool
	$(CM5_CC) -std=c11 -O2 -Wall -Wextra -Werror -fopenmp -DCM5_RANK_LOG_TEST $(CM5_CFLAGS) \
		tools/cm5-pool/pool.c $(CM5_RUNTIME) tools/cm5-pool/test_mpi_output.c $(CM5_LIBS) -o "$(CM5_BIN)-output"
	@set -eu; dir=$$(mktemp -d "$(CM5_LAB)/publication.XXXXXXXX"); \
	truncate -s 1572840 "$$dir/zero"; \
	unset CM5_USE_SHADER CM5_DENY_LAST; \
	for stage in cpu compute; do \
		if test "$$stage" = compute; then export CM5_USE_SHADER=1; fi; \
		for action in publish deny; do \
			if test "$$action" = deny; then export CM5_DENY_LAST=1; else unset CM5_DENY_LAST; fi; \
			rc=0; log="$$dir/$$stage-$$action.log"; \
			export CM5_OUTPUT_FILE="$$dir/$$stage-$$action.bin"; \
			cp "$$dir/zero" "$$CM5_OUTPUT_FILE"; \
			: >"$$log"; CM5_TEST_RANK_LOG="$$log" $(CM5_RUN) -n 6 "$(CM5_BIN)-output" software "$(CM5_SHADER)" >>"$$log" 2>&1 || rc=$$?; \
			echo "$$rc" >"$$log.rc"; \
			if test "$$action" = deny; then \
				test "$$rc" = 2; grep -Fxq 'denied final verified tile 24' "$$log"; \
				grep -Fq 'pool rejected invalid tile' "$$log"; \
				if grep -Eq '"map":|published' "$$log"; then exit 1; fi; \
				cmp "$$dir/zero" "$$CM5_OUTPUT_FILE"; \
			else \
				test "$$rc" = 0; grep -Fxq 'published 393210 words after 24 checks' "$$log"; \
				grep -Fq '"cpu_workers":24,"status":0' "$$log"; \
			fi; \
			printf '{"stage":"%s","publication":"%s","passed":true}\n' "$$stage" "$$action"; \
		done; \
	done

qualification-cm5-pool: export LP_NUM_THREADS := 1
qualification-cm5-pool: export OMP_DYNAMIC := FALSE
qualification-cm5-pool: test-cm5-mpi-output test-cm5-cleanup test-cm5-page-size test-cm5-probe-binding
	$(CM5_CC) -std=c11 -O2 -Wall -Wextra -Werror -fopenmp $(CM5_CFLAGS) \
		tools/cm5-pool/pool.c $(CM5_RUNTIME) tools/cm5-pool/stencil.c $(CM5_LIBS) -o "$(CM5_BIN)-cpu"
	@set -eu; dir="$(CM5_LAB)"; rc=0; log="$$dir/no-probe.log"; \
	$(CM5_RUN) -n 6 "$(CM5_BIN)-cpu" software "$(CM5_SHADER)" >"$$log" 2>&1 || rc=$$?; \
	test "$$rc" = 2; test "$$(grep -c 'compute rejected pool_shader_probe' "$$log")" = 6; \
	grep -Fq 'pool rejected worker resources' "$$log"; \
	if grep -Fq verified "$$log"; then exit 1; fi; \
	VK_DRIVER_FILES=/dev/null $(CM5_RUN) -n 6 "$(CM5_BIN)-cpu" software - >"$$dir/cpu.jsonl"; \
	test "$$(grep -c '"verified":true' "$$dir/cpu.jsonl")" = 6; \
	printf '{"scenario":"cpu-only-contract","passed":true}\n'
	@set -eu; dir="$(CM5_LAB)"; \
	$(CM5_RUN) -n 6 "$(CM5_BIN)" software "$(CM5_SHADER)" >"$$dir/pass.jsonl"; \
	test "$$(grep -c '"verified":true' "$$dir/pass.jsonl")" -eq 9; \
	grep -Fq '"cpu_workers":24,"status":0' "$$dir/pass.jsonl"; \
	cat "$$dir/pass.jsonl"; \
	for fault in missing duplicate resources corrupt; do \
		rc=0; log="$$dir/$$fault.log"; \
		case $$fault in \
		missing) $(CM5_RUN) -n 5 "$(CM5_BIN)" software "$(CM5_SHADER)" >"$$log" 2>&1 || rc=$$?; \
			test "$$rc" = 2 && grep -Fq 'pool rejected wrong worker count' "$$log" || exit 1;; \
		duplicate) $(CM5_RUN) -n 6 "$(CM5_BIN)" v3dv "$(CM5_SHADER)" >"$$log" 2>&1 || rc=$$?; \
			test "$$rc" = 2 && grep -Fq 'pool rejected duplicate hardware domain' "$$log" || exit 1;; \
		resources) $(CM5_RUN) -n 5 "$(CM5_BIN)" software "$(CM5_SHADER)" : \
			-n 1 env OMP_THREAD_LIMIT=1 "$(CM5_BIN)" software "$(CM5_SHADER)" >"$$log" 2>&1 || rc=$$?; \
			test "$$(grep -c "compute rejected workers" "$$log")" = 1; \
			test "$$rc" = 2 && grep -Fq "pool rejected worker resources" "$$log" && ! grep -Fq verified "$$log" || exit 1;; \
		corrupt) CM5_FAULT_RESULT=1 $(CM5_RUN) -n 6 "$(CM5_BIN)" software "$(CM5_SHADER)" >"$$log" 2>&1 || rc=$$?; \
			test "$$rc" = 1 && grep -Fq '"verified":false' "$$log" || exit 1;; \
		esac; \
		printf '{"fault":"%s","rejected":true}\n' "$$fault"; \
	done
	$(CM5_CC) -std=c11 -O2 -Wall -Wextra -Werror -fopenmp $(CM5_CFLAGS) \
		-DCM5_POOL_TEST $(CM5_SOURCES) $(CM5_LIBS) -o "$(CM5_BIN)-inject"
	@set -eu; for shift in 24 -24 1 -1 23 -23 0; do \
		rc=0; log="$(CM5_LAB)/shift$$shift.log"; \
		: >"$$log"; CM5_TEST_RANK_LOG="$$log" CM5_BUFFER_SHIFT=$$shift $(CM5_RUN) -n 6 "$(CM5_BIN)-inject" software - >>"$$log" 2>&1 || rc=$$?; \
		case $$shift in \
		24|-24) test "$$rc" = 0; grep -Fxq 'adjacent buffers verified' "$$log";; \
		*) test "$$rc" = 2; grep -Fq 'pool rejected pool_buffers_valid(' "$$log"; \
			if grep -Eq 'verified|corruption|"map":' "$$log"; then exit 1; fi;; \
		esac; \
		printf '{"shift":%s,"passed":true}\n' "$$shift"; \
	done
	@set -eu; dir="$(CM5_LAB)"; \
	for fault in once remote slow twice stale bad-status wrong stopped late; do \
		rc=0; log="$$dir/$$fault.log"; result="$$dir/$$fault.out"; \
		: >"$$log"; CM5_TEST_RANK_LOG="$$log" CM5_TILE_FAULT=$$fault $(CM5_RUN) -n 6 "$(CM5_BIN)-inject" software "$(CM5_SHADER)" >"$$result" 2>>"$$log" || rc=$$?; \
		case $$fault in \
		once|remote|slow|stopped|late) \
			test "$$rc" = 0; test "$$(grep -c '"verified":true' "$$result")" -eq 9; \
			grep -Fq '"cpu_workers":24,"status":0' "$$result"; \
			case $$fault in \
			late) grep -Fq 'map 5 offset 0 rank 0 exit 256 attempt 0' "$$log"; \
				grep -Fq "discarded late tile" "$$log"; \
				grep -Fq '"map":5,"tiles":24,"retries":1,"completed":[0,' "$$result";; \
			once|stopped) grep -Fq 'map 5 offset 0 rank 0 exit 137 attempt 0' "$$log"; \
				if test "$$fault" = stopped; then grep -Fq "tile stopped after dispatch" "$$log" && grep -Fq "reaped expired tile" "$$log" || exit 1; fi; \
				grep -Fq '"map":5,"tiles":24,"retries":1,"completed":[0,' "$$result";; \
			remote) grep -Fq 'map 5 offset 8193 rank 1 exit 137 attempt 0' "$$log"; \
				grep -Eq '"map":5,"tiles":24,"retries":1,"completed":\[[0-9]+,0,' "$$result";; \
			slow) grep -Fq '"map":5,"tiles":24,"retries":0,"completed":[1,' "$$result";; \
			esac;; \
		twice) test "$$rc" = 2; grep -Fq 'pool rejected retry exhausted' "$$log"; \
			grep -Eq 'map 5 offset 0 rank [1-5] exit 137 attempt 1' "$$log";; \
		stale) test "$$rc" = 2; grep -Fq 'pool rejected stale completion' "$$log";; \
		bad-status) test "$$rc" = 2; grep -Fq 'pool rejected invalid completion status' "$$log"; \
			! grep -Fq '"map":5,' "$$result" || exit 1;; \
		wrong) test "$$rc" = 2; grep -Fq "invalid result rank 1 map 5 offset 8193 attempt 0" "$$log"; ! grep -Fq '"map":5,' "$$result" || exit 1;; \
		esac; \
		printf '{"scenario":"%s","passed":true}\n' "$$fault"; \
	done

# Individually authenticated Linux workers, no MPI launcher required.
CM5_NETWORK = tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_COMMON)
CM5_NET_CC = $(CC) -std=c11 -Wall -Wextra -Werror -O2 -fopenmp
.PHONY: build-cm5-network qualification-cm5-network
.PHONY: test-cm5-key-prompt
qualification-cm5-network: test-cm5-key-prompt
test-cm5-key-prompt: build-cm5-network
	@set -eu; cd "$(CM5_LAB)"; umask 077; \
	dir=$$(mktemp -d ./key-prompt.XXXXXXXX); trap 'rm -rf "$$dir"' EXIT; \
	failed=0; mkfifo "$$dir/silent"; \
	for pass in fixture ""; do \
		openssl req -new -x509 -newkey ed25519 -passout "pass:$$pass" \
			-subj /CN=fixture -keyout "$$dir/key.pem" -out "$$dir/cert.pem"; \
		cp "$$dir/cert.pem" "$$dir/ca.pem"; \
		for role in coordinator worker; do \
			slot=; if test "$$role" = worker; then slot=1; fi; \
			rc=0; timeout -k 4 5 script -qec \
				"./pool-net $$role 127.0.0.1 0 $$dir software - $$slot" \
				/dev/null <>"$$dir/silent" >"$$dir/out" 2>&1 || rc=$$?; \
			echo "$$role encrypted key (length $${#pass}) exit $$rc"; cat "$$dir/out"; \
			if test "$$rc" != 2 || grep -Ei 'pass ?phrase|"port":' "$$dir/out" || \
				! grep -qF 'pool stopped at SSL_CTX_use_PrivateKey_file' "$$dir/out"; then \
				failed=1; \
			fi; \
		done; \
	done; exit "$$failed"

build-cm5-network:
	@mkdir -p "$(CM5_LAB)"
	$(CM5_NET_CC) $(CM5_NETWORK) -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/pool-net"
	$(CM5_NET_CC) tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/mandelbrot.c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/pool-field"
	spirv-as --target-env vulkan1.1 tools/cm5-pool/mandelbrot.spvasm -o "$(CM5_LAB)/mandelbrot.spv"
	spirv-val --target-env vulkan1.1 "$(CM5_LAB)/mandelbrot.spv"
	spirv-as --target-env vulkan1.1 tools/cm5-pool/affine.spvasm -o "$(CM5_SHADER)"
	spirv-val --target-env vulkan1.1 "$(CM5_SHADER)"

CM5_FLEET_VK := qualification-cm5-fleet-vulkan qualification-cm5-fleet-no-icd qualification-cm5-fleet-cut qualification-cm5-fleet-shader
CM5_FLEET_VK += qualification-cm5-fleet-stale qualification-cm5-fleet-vulkan-limits
CM5_FLEET_VK += qualification-cm5-fleet-device-loss
CM5_FLEET_VK += qualification-cm5-fleet-invalid-reply
CM5_FLEET_VK += qualification-cm5-fleet-checkpoint-limit
CM5_FLEET_VK += qualification-cm5-fleet-restore-abort
CM5_FLEET_VK += qualification-cm5-fleet-job-busy
CM5_FLEET_VK += qualification-cm5-fleet-roster-collision
CM5_FLEET_VK += qualification-cm5-fleet-policy-pending qualification-cm5-fleet-policy-rename
CM5_FLEET_PUBLISH = qualification-cm5-fleet-publish-revoke qualification-cm5-fleet-publish-refresh
CM5_FLEET_PUBLISH += qualification-cm5-fleet-distribute-revoke
CM5_FLEET_PUBLISH += qualification-cm5-fleet-accept-cpu qualification-cm5-fleet-accept-vulkan
CM5_FLEET_VK += $(CM5_FLEET_PUBLISH)
CM5_FLEET_RESTART = qualification-cm5-fleet-restart-vulkan qualification-cm5-fleet-restart-cpu
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-damage
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-transfer
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-policy
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-lists
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-confirm qualification-cm5-fleet-restart-repeat qualification-cm5-fleet-restart-partial qualification-cm5-fleet-restart-unstarted qualification-cm5-fleet-restart-eight
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-complete
CM5_FLEET_RESTART += qualification-cm5-fleet-restart-unconfirmed
$(addprefix qualification-cm5-fleet-restart-,confirm repeat partial unstarted eight complete unconfirmed): private CM5_ARM_FLAGS += -DCM5_FLEET_CONFIRM
.PHONY: build-cm5-checkpoint
build-cm5-checkpoint:
	cargo build $(if $(wildcard Cargo.lock),--locked) -p xtask --bin agentos-checkpoint
CM5_TRANSFER_TESTS := $(addprefix qualification-cm5-fleet-restart-,transfer policy lists confirm repeat partial unstarted eight complete unconfirmed)
$(CM5_TRANSFER_TESTS): build-cm5-checkpoint
$(CM5_TRANSFER_TESTS): export CM5_CHECKPOINT_TOOL := $(abspath _build/cargo/debug/agentos-checkpoint)
CM5_FLEET_VK += $(CM5_FLEET_RESTART)
qualification-cm5-fleet-invalid-reply: private CM5_ARM_FLAGS += -DCM5_POOL_TEST -DCM5_DAMAGE
qualification-cm5-fleet-device-loss: private CM5_ARM_FLAGS += -DCM5_TEST_DEVICE_LOSS
CM5_CONFIRM_FLEET := qualification-cm5-fleet-confirm qualification-cm5-fleet-confirm-cut
CM5_CONFIRM_FLEET += qualification-cm5-fleet-confirm-lists
CM5_FLEET_VK += $(CM5_CONFIRM_FLEET)
$(CM5_CONFIRM_FLEET): private CM5_ARM_FLAGS += -DCM5_FLEET_CONFIRM
CM5_FLEET_LIMITS := qualification-cm5-fleet-cpu-limits qualification-cm5-fleet-vulkan-limits
CM5_FLEET_TESTS := qualification-cm5-worker-fleet qualification-cm5-fleet-cpu-cut qualification-cm5-fleet-binding qualification-cm5-fleet-scope $(CM5_FLEET_VK)
CM5_FLEET_TESTS += qualification-cm5-fleet-cpu-limits
$(CM5_FLEET_TESTS): private CM5_ARM_FLAGS += -DCM5_FLEET_SCOPE
CM5_QUORUM_TESTS := qualification-cm5-quorum qualification-cm5-worker-race $(CM5_FLEET_TESTS)
$(CM5_FLEET_TESTS): export CM5_FLEET_KERNEL = $(abspath $(CM5_ARM_KERNEL))
$(CM5_FLEET_TESTS): export CM5_FLEET_LIBS = $(abspath $(CM5_ARM_SYSROOT))/usr/lib/aarch64-linux-gnu
$(CM5_FLEET_TESTS): export CM5_FLEET_DEPS = $(CM5_GUEST_LIBS) $(if $(CM5_ARM_FIELD),$(CM5_ARM_MESA))
$(CM5_FLEET_VK): CM5_ARM_FIELD := 1
$(CM5_FLEET_VK): export CM5_FLEET_ARM_ICD = $(abspath $(CM5_ARM_SYSROOT))/usr/share/vulkan/icd.d/lvp_icd.json
$(CM5_FLEET_VK): export CM5_FLEET_X86_ICD = $(abspath $(CM5_X86_ICD))
$(CM5_FLEET_VK): export CM5_FLEET_X86_LIBS = $(abspath $(CM5_X86_LIB))
$(CM5_FLEET_VK): export CM5_FLEET_X86_DEPS = $(CM5_GUEST_LIBS) $(CM5_X86_MESA)
CM5_NET_TESTS := test-cm5-jobs test-cm5-buffers qualification-cm5-network test-cm5-same-boot test-cm5-timeouts test-cm5-requests test-cm5-members test-cm5-expiry test-cm5-revoke test-cm5-deadlines $(CM5_QUORUM_TESTS)
.PHONY: test-cm5-stencil-input
test-cm5-stencil-input:
	mkdir -p "$(CM5_LAB)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_FLEET_SCOPE tools/cm5-pool/stencil.c tools/cm5-pool/test_stencil_input.c -o "$(CM5_LAB)/test-fleet-input"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_GATEWAY -idirafter kernel/agentos-root-task/include tools/cm5-pool/stencil.c tools/cm5-pool/test_stencil_input.c -o "$(CM5_LAB)/test-native-input"
	"$(CM5_LAB)/test-fleet-input"
	"$(CM5_LAB)/test-native-input"

.PHONY: $(CM5_NET_TESTS)
$(CM5_NET_TESTS): export LP_NUM_THREADS := 1
$(CM5_NET_TESTS): export OMP_DYNAMIC := FALSE
$(CM5_NET_TESTS): build-cm5-network
	patch --batch --fuzz=0 -o "$(CM5_LAB)/bad-pixel.spvasm" tools/cm5-pool/mandelbrot.spvasm < tools/cm5-pool/bad-pixel.patch
	spirv-as --target-env vulkan1.1 "$(CM5_LAB)/bad-pixel.spvasm" -o "$(CM5_LAB)/bad-pixel.spv"
	spirv-val --target-env vulkan1.1 "$(CM5_LAB)/bad-pixel.spv"
	patch --batch --fuzz=0 -o "$(CM5_LAB)/bad-four.spvasm" tools/cm5-pool/affine.spvasm < tools/cm5-pool/bad-width.patch
	sed 's/^%bad = OpConstant %u 4$$/%bad = OpConstant %u 5/' "$(CM5_LAB)/bad-four.spvasm" >"$(CM5_LAB)/bad-five.spvasm"
	@set -e; cd "$(CM5_LAB)"; for name in bad-four bad-five; do \
		spirv-as --target-env vulkan1.1 "$$name.spvasm" -o "$$name.spv"; \
		spirv-val --target-env vulkan1.1 "$$name.spv"; \
	done; ! cmp -s bad-four.spv bad-five.spv
	$(CM5_NET_CC) -DCM5_POOL_TEST $(CM5_NETWORK) -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/pool-net-inject"
	$(CM5_NET_CC) tools/cm5-pool/test_network.c -o "$(CM5_LAB)/test-network"
	@if test -n "$(filter $@,$(CM5_FLEET_VK))"; then \
		set -eu; \
		$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_dispatch.c -o "$(CM5_LAB)/check-dispatch"; \
		sed 's/^OpExecutionMode %main LocalSize 1 1 1$$/OpExecutionMode %main LocalSize $(CM5_FIELD_WIDTH) 1 1/' tools/cm5-pool/mandelbrot.spvasm >"$(CM5_LAB)/field.spvasm"; \
		grep -Fxq "OpExecutionMode %main LocalSize $(CM5_FIELD_WIDTH) 1 1" "$(CM5_LAB)/field.spvasm"; \
		spirv-as --target-env vulkan1.1 "$(CM5_LAB)/field.spvasm" -o "$(CM5_LAB)/field.spv"; \
		spirv-val --target-env vulkan1.1 "$(CM5_LAB)/field.spv"; \
		if test "$@" = qualification-cm5-fleet-shader; then \
			sed '/^OpExecutionMode /a OpName %main "alternate"' "$(CM5_LAB)/field.spvasm" >"$(CM5_LAB)/alternate.spvasm"; \
			spirv-as --target-env vulkan1.1 "$(CM5_LAB)/alternate.spvasm" -o "$(CM5_LAB)/alternate.spv"; \
			spirv-val --target-env vulkan1.1 "$(CM5_LAB)/alternate.spv"; \
			(cd "$(CM5_LAB)" && sha256sum field.spv alternate.spv); \
		fi; \
	fi
	@if test -n "$(filter $@,$(CM5_FLEET_TESTS))"; then \
		set -eu; \
		printf '%s  %s\n' 94e37ccd7694d894e0d21f3f7c2e964046c77ce1c9208e11aa62fc98eb621696 "$$CM5_FLEET_KERNEL" 3674bf7d21210ecf4832d172c4173d3c25d96a940a019ed1f3f39ee093ccaa61 "$$CM5_ARM_CTL" | sha256sum -c -; \
		$(CM5_ARM_CC) $(CM5_ARM_FLAGS) tools/cm5-pool/race_init.c -o "$(CM5_LAB)/race-init-arm"; \
		$(CM5_ARM_CC) $(CM5_ARM_FLAGS) -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/race-pool-arm"; \
	fi
	@if test -n "$(filter $@,qualification-cm5-worker-race $(CM5_FLEET_TESTS))"; then \
		set -e; test -r "$$CM5_RACE_KERNEL"; \
		$(CC) $(CM5_ARM_FLAGS) -static tools/cm5-pool/race_init.c -o "$(CM5_LAB)/race-init"; \
		$(CC) $(CM5_ARM_FLAGS) -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/race-pool"; \
		if test -n "$(filter $@,$(CM5_FLEET_PUBLISH))"; then \
			$(CC) $(CM5_ARM_FLAGS) -DCM5_POOL_TEST -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/publish-coordinator"; \
		fi; \
		if test -n "$(filter $@,$(CM5_FLEET_RESTART))"; then \
			$(CC) $(CM5_ARM_FLAGS) -DCM5_NATIVE_RESTART_TEST -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/restart-coordinator"; \
		fi; \
		if test -n "$(filter $@,$(CM5_FLEET_LIMITS))"; then \
			$(CC) $(CM5_ARM_FLAGS) -DCM5_TEST_FLEET_LIMITS -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c $(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_LAB)/limit-coordinator"; \
		fi; \
	fi
	@set -eu; cd "$(CM5_LAB)"; umask 077; keys=$$(mktemp -d); \
	trap 'rm -rf -- "$$keys"' EXIT; \
	openssl req -x509 -newkey ed25519 -nodes -days 1 -subj /CN=pool-test \
		-keyout "$$keys/ca.key" -out "$$keys/ca.pem"; \
	extras=''; if test "$@" = test-cm5-members; then \
		extras='many-worker many-server alias server-key renewed alternate new-server'; \
	elif test "$@" = qualification-cm5-fleet-binding; then extras=new-server; \
	fi; \
	for id in coordinator worker-0 worker-1 worker-2 worker-3 worker-4 worker-5 stranger $$extras; do \
		dir="$$keys/$$id"; mkdir "$$dir"; cp "$$keys/ca.pem" "$$dir/"; \
		san="DNS:$$id.cm5"; reuse=''; case $$id in \
			many-worker) san=DNS:worker-0.cm5,DNS:worker-1.cm5;; \
			many-server) san=DNS:coordinator.cm5,DNS:worker-1.cm5;; \
			alias) san=DNS:worker-1.cm5; reuse=worker-0;; \
			server-key) san=DNS:worker-1.cm5; reuse=coordinator;; \
			renewed) san=DNS:worker-0.cm5; reuse=worker-0;; \
			alternate) san=DNS:worker-0.cm5;; \
			new-server) san=DNS:coordinator.cm5;; \
		esac; \
		if test -n "$$reuse"; then cp "$$keys/$$reuse/key.pem" "$$dir/key.pem"; set -- -key "$$dir/key.pem"; \
		else set -- -newkey ed25519 -nodes -keyout "$$dir/key.pem"; fi; \
		openssl req -new "$$@" -subj "/CN=$$id.cm5" -out "$$dir/request"; \
		printf 'subjectAltName=%s\nbasicConstraints=critical,CA:FALSE\n' "$$san" >"$$dir/ext"; \
		if test "$$id" = stranger; then set -- -signkey "$$dir/key.pem"; \
		else set -- -CA "$$keys/ca.pem" -CAkey "$$keys/ca.key" -CAcreateserial; fi; \
		openssl x509 -req -days 1 "$$@" -in "$$dir/request" -extfile "$$dir/ext" -out "$$dir/cert.pem"; \
	done; \
	sha256sum pool-net-inject pool-net pool-net-inject pool-net-inject pool-net-inject pool-net-inject | cut -d" " -f1 >"$$keys/repinned"; \
	sha256sum pool-net pool-net pool-net pool-net pool-net pool-net | cut -d" " -f1 >"$$keys/ordinary"; \
	head -n 5 "$$keys/repinned" >"$$keys/short"; \
	cat "$$keys/repinned" "$$keys/repinned" >"$$keys/long"; \
	sed "1s/^./z/" "$$keys/repinned" >"$$keys/nonhex"; \
	if test -n "$(filter $@,test-cm5-revoke $(CM5_QUORUM_TESTS) test-cm5-expiry)"; then \
		( cd "$$keys"; : > index; echo 10 > number; \
		  printf '%s\n' '[ca]' 'default_ca=job' '[job]' 'database=index' 'certificate=ca.pem' \
		    'private_key=ca.key' 'crlnumber=number' 'default_md=default' 'default_crl_days=1' > ca.cnf; \
		  openssl req -x509 -newkey ed25519 -nodes -days 1 -subj /CN=pool-test -keyout other.key -out other.pem; \
		for name in old current conflict fresh other18 foreign expired revoked local foreign-local expired-local; do \
		    set --; case $$name in \
		      conflict) echo 11 > number; set -- -crldays 2;; \
		      other18) echo 12 > number; set -- -crldays 2;; \
			foreign|foreign-local) set -- -cert other.pem -keyfile other.key;; \
			expired|expired-local) set -- -crl_lastupdate 20200101000000Z -crl_nextupdate 20200102000000Z;; \
		      revoked) openssl ca -config ca.cnf -revoke worker-0/cert.pem;; \
			local) openssl ca -config ca.cnf -revoke coordinator/cert.pem;; \
		    esac; \
		    openssl ca -config ca.cnf -gencrl "$$@" -out list.pem; \
		    openssl crl -in list.pem -outform DER -out "$$name.der"; \
		    openssl crl -in list.pem -noout -crlnumber -lastupdate -nextupdate; \
		    if test "$@" = test-cm5-expiry && test "$$name" = current; then cp current.der live.der; break; fi; \
		  done; if test "$@" != test-cm5-expiry; then cat fresh.der current.der > trailing.der; fi; \
		  openssl crl -in list.pem -noout -verify -CAfile ca.pem; \
		); \
	fi; \
	if test -n "$(filter $@,test-cm5-revoke $(CM5_QUORUM_TESTS))"; then \
		if test -n "$(filter $@,$(CM5_QUORUM_TESTS))"; then \
			cd "$(CURDIR)"; export CM5_KEYS="$$keys" CM5_TEST_LAB="$(abspath $(CM5_LAB))"; \
			export CM5_TEST_CTL=$$(command -v etcdctl); \
			case "$@" in \
				qualification-cm5-worker-race) probe=worker_race::two_kernels;; \
				qualification-cm5-worker-fleet) probe=worker_race::mixed_fleet;; \
				qualification-cm5-fleet-binding) probe=worker_race::coordinator_binding;; \
				qualification-cm5-fleet-scope) probe=worker_race::launch_binding;; \
				qualification-cm5-fleet-shader) probe=worker_race::shader_binding;; \
				qualification-cm5-fleet-vulkan) probe=worker_race::mixed_vulkan;; \
				qualification-cm5-fleet-restart-vulkan) probe=worker_race::fleet_restart::restart_vulkan;; \
				qualification-cm5-fleet-restart-cpu) probe=worker_race::fleet_restart::restart_cpu;; \
				qualification-cm5-fleet-restart-damage) probe=worker_race::fleet_restart::restart_damage;; \
				qualification-cm5-fleet-restart-transfer) probe=worker_race::fleet_restart::restart_transfer;; \
				qualification-cm5-fleet-restart-policy) probe=worker_race::fleet_restart::restart_policy;; \
				qualification-cm5-fleet-restart-lists) probe=worker_race::fleet_restart::restart_lists;; \
				qualification-cm5-fleet-restart-confirm) probe=worker_race::fleet_restart::restart_confirm;; \
				qualification-cm5-fleet-restart-repeat) probe=worker_race::fleet_restart::restart_repeat;; \
				qualification-cm5-fleet-restart-partial) probe=worker_race::fleet_restart::restart_partial;; \
				qualification-cm5-fleet-restart-unstarted) probe=worker_race::fleet_restart::restart_unstarted;; \
				qualification-cm5-fleet-restart-eight) probe=worker_race::fleet_restart::restart_eight;; \
				qualification-cm5-fleet-restart-complete) probe=worker_race::fleet_restart::restart_complete;; \
				qualification-cm5-fleet-restart-unconfirmed) probe=worker_race::fleet_restart::restart_unconfirmed;; \
				qualification-cm5-fleet-confirm) probe=worker_race::confirmed_vulkan;; \
				qualification-cm5-fleet-confirm-lists) probe=worker_race::confirmed_lists;; \
				qualification-cm5-fleet-confirm-cut) probe=worker_race::confirmed_cut;; \
				qualification-cm5-fleet-device-loss) probe=worker_race::device_loss;; \
				qualification-cm5-fleet-invalid-reply) probe=worker_race::invalid_reply;; \
				qualification-cm5-fleet-checkpoint-limit) probe=worker_race::checkpoint_limit;; \
				qualification-cm5-fleet-restore-abort) probe=worker_race::restore_abort;; \
				qualification-cm5-fleet-job-busy) probe=worker_race::job_busy;; \
				qualification-cm5-fleet-roster-collision) probe=worker_race::roster_collision;; \
				qualification-cm5-fleet-policy-pending) probe=worker_race::policy_pending;; \
				qualification-cm5-fleet-policy-rename) probe=worker_race::policy_rename;; \
				qualification-cm5-fleet-publish-revoke) probe=worker_race::publish_revoke;; \
				qualification-cm5-fleet-accept-cpu) probe=worker_race::accept_cpu;; \
				qualification-cm5-fleet-accept-vulkan) probe=worker_race::accept_vulkan;; \
				qualification-cm5-fleet-publish-refresh) probe=worker_race::publish_refresh;; \
				qualification-cm5-fleet-distribute-revoke) probe=worker_race::distribute_revoke;; \
				qualification-cm5-fleet-no-icd) probe=worker_race::missing_icd;; \
				qualification-cm5-fleet-stale) probe=worker_race::stale_policy;; \
				qualification-cm5-fleet-cpu-limits) probe=worker_race::cpu_limits;; \
				qualification-cm5-fleet-vulkan-limits) probe=worker_race::vulkan_limits;; \
				qualification-cm5-fleet-cut) probe=worker_race::cut_and_replay;; \
				qualification-cm5-fleet-cpu-cut) probe=worker_race::cpu_cut_and_replay;; \
				qualification-cm5-quorum) probe=single_start;; \
				*) exit 1;; esac; \
			timeout -k 10 240 cargo test -p xtask --lib -- --exact --ignored --nocapture "cmd_test::qualification::quorum::cm5::$$probe" >"$$CM5_TEST_LAB/quorum.log" 2>&1 || { cat "$$CM5_TEST_LAB/quorum.log"; exit 1; }; \
			cat "$$CM5_TEST_LAB/quorum.log"; grep -Fq "test result: ok. 1 passed; 0 failed" "$$CM5_TEST_LAB/quorum.log"; \
		else timeout -k 5 100 ./test-network ./pool-net-inject ./affine.spv "$$keys" confirm; \
		     timeout -k 5 165 ./test-network ./pool-net-inject ./affine.spv "$$keys" revoke; fi; \
	elif test "$@" = test-cm5-expiry; then \
		dir="$$keys/worker-0"; for mode in crl-expiry expiry paused-expiry acceptance-expiry publication-expiry restore-expiry issuer-expiry; do \
			end=$$(date -u -d '+7 seconds' +%s); \
			until_date=$$(date -u -d "@$$end" +%Y%m%d%H%M%SZ); \
			set -- -not_after "$$until_date"; \
			if test "$$mode" = issuer-expiry; then \
				openssl x509 -in "$$keys/ca.pem" -signkey "$$keys/ca.key" "$$@" -out "$$keys/coordinator/ca.pem"; \
				openssl x509 -in "$$keys/coordinator/ca.pem" -noout -subject -dates; \
				set -- -days 1; \
			fi; \
			openssl x509 -req "$$@" -CA "$$keys/ca.pem" -CAkey "$$keys/ca.key" -CAcreateserial \
				-in "$$dir/request" -extfile "$$dir/ext" -out "$$dir/cert.pem"; \
			openssl x509 -in "$$dir/cert.pem" -noout -subject -dates; \
			CM5_TEST_END="$$end" timeout -k 5 60 ./test-network ./pool-net-inject ./affine.spv "$$keys" "$$mode"; \
		done; \
	else timeout -k 5 165 ./test-network ./pool-net-inject ./affine.spv "$$keys" $(patsubst test-cm5-%,%,$(filter test-cm5-%,$@)); fi

# Independent AArch64 Linux guests. Each wire is a private Unix socket.
CM5_ARM_CC ?= aarch64-linux-gnu-gcc --sysroot=$(abspath $(CM5_ARM_SYSROOT))
CM5_ARM_SYSROOT ?= /usr/aarch64-linux-gnu
CM5_ARM_KERNEL ?= _build/guest-images/ubuntu-26.04-aarch64-Image
CM5_ARM_MEDIA ?= $(CURDIR)/_build/guest-images/ubuntu-26.04-aarch64.iso
CM5_ARM_CASE ?= ordinary
CM5_ARM_OUT = $(CM5_LAB)/arm/$(CM5_ARM_CASE)
CM5_PUBLICATION_CASES := six-publish-deny six-publish-allow
CM5_SIX_FIELD_TESTS := six-damage six-control six-no-icd six-vulkan-late $(CM5_PUBLICATION_CASES)
CM5_ARM_CASES := ordinary loss capacity shutdown-panic vulkan vulkan-loss \
	mixed mixed-field-retry mixed-field-crash mixed-field-recovery mixed-crash mixed-cold mixed-resume mixed-loss mixed-vulkan mixed-vulkan-loss mixed-rejoin mixed-silent mixed-vulkan-silent sel4 sel4-loss sel4-board-loss \
	sel4-vulkan sel4-vulkan-loss sel4-vulkan-board-loss sel4-vulkan-late \
	six six-cut six-vulkan six-vulkan-cut six-deny six-revoked six-current six-withdraw six-refresh six-stale six-sync six-disk $(CM5_SIX_FIELD_TESTS)
ifneq ($(words $(CM5_ARM_CASE)),1)
$(error Expected one CM5_ARM_CASE)
endif
ifeq ($(filter $(CM5_ARM_CASES),$(CM5_ARM_CASE)),)
$(error Unknown CM5_ARM_CASE)
endif
CM5_SIX = $(filter six six-cut six-vulkan six-vulkan-cut six-deny six-revoked six-current six-withdraw six-refresh six-stale six-sync six-disk $(CM5_SIX_FIELD_TESTS),$(CM5_ARM_CASE))
# Optional host affinity for the six QEMU workers and the coordinator,
# in slot order. Pass seven whitespace-separated taskset CPU lists.
CM5_QEMU_CPUS ?=
ifneq ($(strip $(CM5_QEMU_CPUS)),)
ifneq ($(words $(CM5_QEMU_CPUS)),7)
$(error CM5_QEMU_CPUS requires seven CPU lists)
endif
endif
CM5_BOARD_LOSS = $(filter six-cut six-vulkan-cut sel4-board-loss sel4-vulkan-board-loss,$(CM5_ARM_CASE))
CM5_LATE_TILE = $(filter sel4-vulkan-late six-vulkan-late,$(CM5_ARM_CASE))
CM5_SEL4 = $(filter six six-deny six-revoked six-current six-withdraw six-refresh six-stale six-sync six-disk $(CM5_SIX_FIELD_TESTS) six-vulkan sel4 sel4-loss sel4-vulkan sel4-vulkan-loss,$(CM5_ARM_CASE))$(CM5_BOARD_LOSS)$(CM5_LATE_TILE)
CM5_ARM_LOSS = $(filter sel4-loss loss vulkan-loss mixed-loss mixed-vulkan-loss mixed-rejoin mixed-silent mixed-vulkan-silent sel4-vulkan-loss,$(CM5_ARM_CASE))
CM5_MIXED = $(if $(CM5_SIX),,$(CM5_SEL4))$(CM5_DIRECT_MIXED)
CM5_DIRECT_MIXED = $(filter mixed mixed-field-retry mixed-field-crash mixed-field-recovery mixed-crash mixed-cold mixed-resume mixed-loss mixed-vulkan mixed-vulkan-loss mixed-rejoin mixed-silent mixed-vulkan-silent,$(CM5_ARM_CASE))
CM5_X86_TICKS ?= stock
ifneq ($(CM5_X86_TICKS),stock)
ifneq ($(CM5_X86_TICKS),periodic)
$(error CM5_X86_TICKS must be stock or periodic)
endif
ifeq ($(CM5_DIRECT_MIXED),)
ifneq ($(filter build-cm5-arm test-cm5-arm,$(MAKECMDGOALS)),)
$(error Periodic x86 ticks require a direct mixed Linux deployment)
endif
endif
endif
CM5_X86_TCG ?= stock
ifneq ($(CM5_X86_TCG),stock)
ifneq ($(CM5_X86_TCG),single)
$(error CM5_X86_TCG must be stock or single)
endif
ifeq ($(CM5_DIRECT_MIXED),)
ifneq ($(filter build-cm5-arm test-cm5-arm,$(MAKECMDGOALS)),)
$(error Single-threaded x86 TCG requires a direct mixed Linux deployment)
endif
endif
endif
CM5_BOOT_WATCH ?= 0
ifneq ($(CM5_BOOT_WATCH),0)
ifneq ($(CM5_BOOT_WATCH),1)
$(error CM5_BOOT_WATCH must be 0 or 1)
endif
ifneq ($(CM5_X86_TCG),stock)
$(error CM5_BOOT_WATCH requires stock x86 TCG)
endif
ifeq ($(CM5_DIRECT_MIXED),)
ifneq ($(filter build-cm5-arm test-cm5-arm,$(MAKECMDGOALS)),)
$(error CM5_BOOT_WATCH requires a direct mixed Linux deployment)
endif
endif
endif
CM5_X86_KERNEL ?= _build/guest-images/vmlinuz-7.0.0-14-generic
# KVM is an explicit alternative for the x86 Linux lab nodes only.
# No accelerator fallback or nested hardware virtualization.
CM5_X86_ACCEL ?= tcg
ifneq ($(CM5_X86_ACCEL),tcg)
ifneq ($(CM5_X86_ACCEL),kvm)
$(error CM5_X86_ACCEL must be tcg or kvm)
endif
ifneq ($(CM5_X86_TCG)/$(CM5_BOOT_WATCH)/$(CM5_X86_TICKS),stock/0/stock)
$(error KVM requires default TCG options, no boot watcher and stock ticks)
endif
ifeq ($(CM5_DIRECT_MIXED),)
ifneq ($(filter build-cm5-arm test-cm5-arm,$(MAKECMDGOALS)),)
$(error KVM requires a direct mixed Linux deployment)
endif
endif
endif
CM5_X86_LIB ?= /usr/lib/x86_64-linux-gnu
CM5_GUEST_LIBS = libc.so.6 libssl.so.3 libcrypto.so.3 libvulkan.so.1 libgomp.so.1 libgcc_s.so.1 libz.so.1 libzstd.so.1
CM5_ARM_FLAGS = -std=c11 -O2 -Wall -Wextra -Werror $(if $(CM5_ARM_LOSS),-DCM5_POOL_TEST -DCM5_ARM_LOSS)
CM5_ARM_FIELD = $(filter $(CM5_SIX_FIELD_TESTS) six-vulkan six-vulkan-cut vulkan vulkan-loss mixed-field-retry mixed-field-crash mixed-field-recovery mixed-vulkan mixed-vulkan-loss mixed-vulkan-silent sel4-vulkan sel4-vulkan-loss sel4-vulkan-board-loss,$(CM5_ARM_CASE))$(CM5_LATE_TILE)
CM5_SILENT = $(filter mixed-rejoin mixed-silent mixed-vulkan-silent,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_SILENT),-DCM5_SILENT)
CM5_REJOIN = $(filter mixed-rejoin,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_REJOIN),-DCM5_REJOIN)
CM5_RESUME = $(filter mixed-field-retry mixed-field-crash mixed-field-recovery mixed-crash mixed-cold mixed-resume,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_RESUME),-DCM5_MIXED_RESUME -DCM5_TEST_COORDINATOR_CUT)
CM5_COLD = $(filter mixed-field-retry mixed-field-crash mixed-field-recovery mixed-crash mixed-cold,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_COLD),-DCM5_COLD)
CM5_FIELD_RECOVERY = $(filter mixed-field-retry mixed-field-crash mixed-field-recovery,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_FIELD_RECOVERY),-DCM5_FIELD_RECOVERY)
CM5_CRASH = $(filter mixed-field-retry mixed-field-crash mixed-crash,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_CRASH),-DCM5_CRASH)
CM5_FIELD_RETRY = $(filter mixed-field-retry,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_FIELD_RETRY),-DCM5_FIELD_RETRY -DCM5_POOL_TEST)
CM5_ARM_ROTATE = $(filter six-withdraw six-refresh,$(CM5_ARM_CASE))
CM5_ARM_PUBLISH = $(filter $(CM5_PUBLICATION_CASES),$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_ARM_PUBLISH),-DCM5_ARM_PUBLISH)
CM5_ARM_DISK = $(filter six-disk,$(CM5_ARM_CASE))
CM5_ARM_SYNC = $(filter six-stale six-sync six-disk,$(CM5_ARM_CASE))
CM5_ARM_FLAGS += $(if $(CM5_ARM_DISK),-DCM5_ARM_DISK)
CM5_ARM_CRL = $(filter six-revoked six-current,$(CM5_ARM_CASE))$(CM5_ARM_ROTATE)$(CM5_ARM_SYNC)$(CM5_ARM_PUBLISH)
CM5_ARM_FLAGS += $(if $(CM5_ARM_SYNC),-DCM5_ARM_SYNC)
CM5_ARM_FLAGS += $(if $(CM5_ARM_ROTATE),-DCM5_ARM_ROTATE)
CM5_ARM_FLAGS += $(if $(CM5_ARM_CRL),-DCM5_ARM_CRL)
CM5_ARM_FLAGS += $(if $(CM5_LATE_TILE),$(if $(CM5_SIX),,-DCM5_POOL_TEST) -DCM5_LATE_TILE)
CM5_DISPATCH_CASE = $(if $(CM5_LATE_TILE),late,$(if $(CM5_BOARD_LOSS),2,$(if $(CM5_ARM_LOSS),1,0)))
CM5_ARM_APP = $(if $(CM5_ARM_FIELD),mandelbrot,stencil)
override CM5_FIELD_WIDTH := 64
CM5_ARM_FLAGS += $(if $(CM5_ARM_FIELD),-DCM5_ARM_VULKAN -DCM5_FIELD_WIDTH=$(CM5_FIELD_WIDTH))
CM5_ARM_FLAGS += $(if $(CM5_SEL4),-DCM5_SEL4) $(if $(CM5_SIX),-DCM5_SIX)
CM5_ARM_FLAGS += $(if $(CM5_BOARD_LOSS),-DCM5_POOL_TEST -DCM5_BOARD_LOSS)
qualification-cm5-fleet-cut qualification-cm5-fleet-confirm-cut qualification-cm5-fleet-cpu-cut: private CM5_ARM_FLAGS += -DCM5_POOL_TEST -DCM5_BOARD_LOSS
CM5_ARM_FLAGS += $(if $(filter $(CM5_SIX_FIELD_TESTS),$(CM5_ARM_CASE)),-DCM5_POOL_TEST)
CM5_ARM_FLAGS += $(if $(CM5_MIXED),-DCM5_MIXED)
CM5_ARM_FLAGS += $(if $(filter capacity,$(CM5_ARM_CASE)),-DCM5_ARM_CAPACITY)
CM5_ARM_FLAGS += $(if $(filter shutdown-panic,$(CM5_ARM_CASE)),-DCM5_SHUTDOWN_PANIC)
# Ubuntu 26.04 AArch64 lavapipe and its runtime dependencies.
CM5_ARM_MESA = libvulkan_lvp.so libLLVM.so.21.1 libdrm.so.2 libexpat.so.1 \
	libxcb.so.1 libxcb-randr.so.0 libX11-xcb.so.1 libxcb-dri3.so.0 \
	libxcb-present.so.0 libxcb-xfixes.so.0 libxcb-sync.so.1 libxcb-shm.so.0 \
	libxshmfence.so.1 libwayland-client.so.0 libdisplay-info.so.3 libstdc++.so.6 \
	libm.so.6 libffi.so.8 libedit.so.2 libxml2.so.16 libtinfo.so.6 libbsd.so.0 \
	libXau.so.6 libXdmcp.so.6 libmd.so.0
.PHONY: qualification-cm5-arm-vulkan
qualification-cm5-arm-vulkan:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=vulkan
	$(MAKE) test-cm5-arm CM5_ARM_CASE=vulkan-loss

.PHONY: build-cm5-dispatch
build-cm5-dispatch:
	@mkdir -p "$(CM5_ARM_OUT)"
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_dispatch.c -o "$(CM5_ARM_OUT)/check-dispatch"

.PHONY: qualification-cm5-fleet-confirm-replay
qualification-cm5-fleet-confirm-replay: build-cm5-dispatch
	@set -eu; checker="$(abspath $(CM5_ARM_OUT))/check-dispatch"; \
	tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	tar -xzf docs/qualification/dec28/cm5-mixed-confirm/workers.tar.gz -C "$$tmp"; \
	for trial in healthy loss; do ( \
		cd "$$tmp/$$trial"; slot=0; test "$$trial" != loss || slot=2; \
		"$$checker" fleet "$$slot" confirmed; \
		for fault in legacy mask order cpu field policy; do \
			file=coordinator.log; \
			case $$fault in \
				legacy) edit='s/,"finish_confirmed".*/}/';; \
				mask) edit='s/"finish_unconfirmed":[04]/"finish_unconfirmed":1/';; \
				order) edit='/^CM5_POLICY ready 1/d';; \
				cpu) edit='/^{"map":1,/s/"completed":\[./"completed":[0/';; \
				field) edit='s/"errors":0/"errors":1/';; \
				policy) file=arm0.log; edit='s/CM5_POLICY applied 2 17 0/CM5_POLICY applied 2 17 1/';; \
			esac; \
			mv "$$file" original; sed "$$edit" original >"$$file"; \
			if "$$checker" fleet "$$slot" confirmed; then echo "accepted $$fault"; exit 1; fi; \
			mv original "$$file"; echo "rejected $$trial $$fault"; \
		done; "$$checker" fleet "$$slot" confirmed; \
	); done

.PHONY: qualification-cm5-fleet-cut-replay
qualification-cm5-fleet-cut-replay: build-cm5-dispatch
	@set -eu; checker="$(abspath $(CM5_ARM_OUT))/check-dispatch"; \
	proof="$(CURDIR)/docs/qualification/dec28/cm5-fleet-cut"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; cd "$$tmp"; \
	for log in arm0 x86-1 x86-2 arm3 arm4 x86-5 coordinator; do \
		gzip -dc "$$proof/verified-$$log.log.gz" >"$$log.log"; \
	done; \
	"$$checker" fleet 2 timed; \
	for fault in isa hold partial pending lost discard retry duplicate range; do \
		case $$fault in \
			isa) file=x86-2.log; edit='s/^CM5_ARCH x86_64/CM5_ARCH aarch64/';; \
			hold) file=x86-2.log; edit='s/^CM5_WAIT_BOARD_LOSS/CM5_EXIT 0/';; \
			partial) file=x86-2.log; edit='/^cut slot /d';; \
			pending) file=coordinator.log; edit='s/16404 23/16404 22/';; \
			lost) file=coordinator.log; edit='/^lost /d';; \
			discard) file=coordinator.log; edit='s/discarded 16404/discarded 16403/';; \
			retry) file=arm0.log; edit='/^CM5_RETRY /d';; \
			duplicate) file=arm0.log; edit='/^CM5_RETRY /p';; \
			range) file=arm0.log; edit='s/^CM5_DISPATCH 2 16384 8192 1/CM5_DISPATCH 2 8192 8192 1/';; \
		esac; \
		mv "$$file" original; sed "$$edit" original >"$$file"; \
		if "$$checker" fleet 2 timed; then echo "accepted $$fault"; exit 1; fi; \
		mv original "$$file"; echo "rejected $$fault"; \
	done; "$$checker" fleet 2 timed

.PHONY: qualification-cm5-fleet-replay
qualification-cm5-fleet-replay: build-cm5-dispatch
	@set -eu; checker="$(abspath $(CM5_ARM_OUT))/check-dispatch"; \
	proof="$(CURDIR)/docs/qualification/dec28/cm5-fleet-vulkan"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; cd "$$tmp"; \
	for log in arm0 x86-1 arm2 x86-3 arm4 x86-5 coordinator; do \
		gzip -dc "$$proof/final-$$log.log.gz" >"$$log.log"; \
	done; \
	"$$checker" fleet 0 timed; \
	for fault in duplicate missing probe credit status; do \
		file=arm0.log; \
		case $$fault in \
			duplicate) edit='/^CM5_DISPATCH /p';; \
			missing) edit='/^CM5_DISPATCH /d';; \
			probe) edit='/^CM5_PROBE_STEP fence /d';; \
			credit) file=coordinator.log; edit='/^{"map":2,/s/"completed":\[/"completed":[9/';; \
			status) file=coordinator.log; edit='/^{"backend":/d';; \
		esac; \
		mv "$$file" original; sed "$$edit" original >"$$file"; \
		if "$$checker" fleet 0 timed; then echo "accepted $$fault"; exit 1; fi; \
		mv original "$$file"; echo "rejected $$fault"; \
	done; "$$checker" fleet 0 timed

.PHONY: qualification-cm5-dispatch-replay
qualification-cm5-dispatch-replay: build-cm5-dispatch
	@set -eu; checker="$(abspath $(CM5_ARM_OUT))/check-dispatch"; \
	proof="$(CURDIR)/docs/qualification/dec26/cm5-sel4-vulkan/verified/arm"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; cd "$$tmp"; \
	for loss in 0 1 2; do \
		case $$loss in 0) suffix=;; 1) suffix=-loss;; 2) suffix=-board-loss;; esac; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$proof/sel4-vulkan$$suffix/$$i.log.gz" >"$$i.log"; done; \
		"$$checker" mixed "$$loss"; \
	done; \
	for fault in credit missing probe retry; do \
		case $$fault in \
			credit) file=6.log; edit='/^{"map":2,/s/,"completed":\[/,"completed":[9/' ;; \
			missing) file=2.log; edit='/^CM5_DISPATCH /d' ;; \
			probe) file=2.log; edit='s/^CM5_SHADER_READY 65535/CM5_SHADER_READY 1/' ;; \
			retry) file=0.log; edit='s/^CM5_DISPATCH 2 16384 8192 1/CM5_DISPATCH 2 8192 8192 1/' ;; \
		esac; \
		mv "$$file" original; sed "$$edit" original >"$$file"; \
		rc=0; "$$checker" mixed 2 || rc=$$?; test "$$rc" = 1; \
		mv original "$$file"; echo "rejected $$fault"; \
	done; \
	late="$(CURDIR)/docs/qualification/dec26/cm5-late/board/arm/sel4-vulkan-late"; \
	for i in 0 1 2 3 4 5 6; do gzip -dc "$$late/$$i.log.gz" >"$$i.log"; done; \
	"$$checker" mixed late; mv 2.log original; \
	for edit in 's/after [0-9]* ms/after 14999 ms/' 's/after [0-9]* ms/after 015000 ms/' '/^discarded late tile/d'; do \
		sed "$$edit" original >2.log; \
		rc=0; "$$checker" mixed late || rc=$$?; test "$$rc" = 1; \
	done

.PHONY: qualification-cm5-probe-replay
qualification-cm5-probe-replay: build-cm5-dispatch
	@set -eu; checker="$(abspath $(CM5_ARM_OUT))/check-dispatch"; \
	proof="$(CURDIR)/docs/qualification/dec26/cm5-probe-stages"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; cd "$$tmp"; \
	for run in default1 passive1 passive2 default2 corrected; do \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$proof/$$run/$$i.log.gz" >"$$i.log"; done; \
		if test "$$run" = corrected; then "$$checker" mixed late timed; else \
			"$$checker" mixed late; \
			rc=0; "$$checker" mixed late timed || rc=$$?; test "$$rc" = 1; \
		fi; \
	done; \
	mv 2.log original; \
	for edit in '/^CM5_PROBE_STEP fence/d' '/^CM5_PROBE_STEP device/p' \
		's/STEP instance/STEP pipeline/' 's/STEP device [0-9]*/STEP device 0/' \
		's/STEP verified [0-9]*/STEP verified 18446744073709551616/' \
		'/^CM5_PROBE_REAP_MS/d' 's/REAP_MS /REAP_MS +/' '/^CM5_PROBE_/d'; do \
		sed "$$edit" original >2.log; \
		rc=0; "$$checker" mixed late timed || rc=$$?; test "$$rc" = 1; \
		echo "rejected $$edit"; \
	done; \
	for i in 0 1 2 3 4 5 6; do gzip -dc "$$proof/six-vulkan-cut/$$i.log.gz" >"$$i.log"; done; \
	"$$checker" arm 2 timed

CM5_FIXTURE_INIT ?= tools/cm5-pool/arm_init.c
.PHONY: build-cm5-arm qualification-cm5-arm
build-cm5-arm:
	@if test -n "$(CM5_ARM_DISK)"; then \
		mkdir -p "$(dir $(CM5_ARM_OUT))" && mkdir "$(CM5_ARM_OUT)"; \
	else mkdir -p "$(CM5_ARM_OUT)"; fi
	@printf '{"scenario":"arm-$(CM5_ARM_APP)-$(CM5_ARM_CASE)","passed":false}\n' >"$(CM5_ARM_OUT)/result.json"
	$(CM5_ARM_CC) $(CM5_ARM_FLAGS) $(if $(filter six-damage,$(CM5_ARM_CASE)),-DCM5_DAMAGE) "$(CM5_FIXTURE_INIT)" -o "$(CM5_ARM_OUT)/init"
	$(CM5_ARM_CC) $(CM5_ARM_FLAGS) -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c \
		$(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_ARM_OUT)/pool"
ifneq ($(CM5_MIXED),)
	$(CC) $(CM5_ARM_FLAGS) $(if $(CM5_DIRECT_MIXED),-DCM5_SPLIT_UART) "$(CM5_FIXTURE_INIT)" -o "$(CM5_ARM_OUT)/init-x86"
	$(CC) $(CM5_ARM_FLAGS) -fopenmp tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c \
		$(CM5_RUNTIME) tools/cm5-pool/$(CM5_ARM_APP).c -lssl -lcrypto -lvulkan -o "$(CM5_ARM_OUT)/pool-x86"
endif

CM5_X86_MESA ?= $(filter-out libLLVM.so.21.1,$(CM5_ARM_MESA)) libLLVM.so.22.1 libz3.so.4
CM5_X86_ICD ?= /usr/share/vulkan/icd.d/lvp_icd.json
.PHONY: test-cm5-ticks
test-host: test-cm5-ticks
test-cm5-ticks:
	@set -eu; tmp=$$(mktemp -d); tmp=$$(realpath "$$tmp"); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	root="$(CURDIR)/docs/qualification/dec31/cm5-periodic"; cd "$$tmp"; \
	expect() { rc=0; /usr/bin/timeout -k 2 5 ./check "$$2" "$$3" >actual || rc=$$?; test "$$rc" = "$$1"; }; \
	src="$$root/slot"; for i in 0 1 2 3 4 5 6; do gzip -dc "$$src/$$i.log.gz" >"$$i.log"; done; \
	expect 1 periodic "$$(cat "$$src/launch.epoch")"; cmp actual "$$src/startup.jsonl"; \
	for name in stock1 periodic2 stock2 cpu gpu cut finalstock finalperiodic periodic1; do \
		src="$$root/$$name"; epoch=$$(cat "$$src/launch.epoch"); \
		case "$$name" in stock*|finalstock) good=stock; bad=periodic;; *) good=periodic; bad=stock;; esac; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$src/$$i.log.gz" >"$$i.log"; done; \
		expect 0 "$$good" "$$epoch"; cmp actual "$$src/startup.jsonl"; \
		expect 1 "$$bad" "$$epoch"; expect 1 "$$good" "1$$epoch"; \
	done; \
	expect 2 invalid "$$epoch"; expect 2 periodic "0"; \
	mv 2.log original; gzip -dc "$$root/stock1/2.log.gz" >2.log; \
	expect 1 periodic "$$epoch"; cmp actual "$$root/splice-after.jsonl"; mv original 2.log; \
	mv 1.log saved; id=$$(sed -n 's/^CM5_BOOT 0 //p' 0.log | tr -d '\r'); test "$${#id}" = 36; \
	sed "s/^CM5_BOOT 1 .*/CM5_BOOT 1 $$id/" saved >1.log; expect 1 periodic "$$epoch"; \
	sed '/Kernel command line:/d' saved >1.log; expect 1 periodic "$$epoch"; \
	sed '/Kernel command line:/p' saved >1.log; expect 1 periodic "$$epoch"; \
	sed '/Kernel command line:/s/nohz=off/nohz=off nohz=on/' saved >1.log; expect 1 periodic "$$epoch"; \
	sed '/Kernel command line:/s/cm5_epoch=/cm5_epoch=1/' saved >1.log; expect 1 periodic "$$epoch"; \
	sed '/Unknown kernel command line parameters/s/cm5_epoch=/nohz=off cm5_epoch=/' saved >1.log; expect 1 periodic "$$epoch"; \
	echo 'PASS: mixed Linux tick profiles, launch epochs, boot IDs and spliced consoles'

.PHONY: test-cm5-kvm
test-host: test-cm5-kvm
# Replay only. Live deployments explicitly select CM5_X86_ACCEL=kvm.
test-cm5-kvm:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	forbid() { rc=0; make -n GUEST_OS=none test-cm5-arm "$$@" >"$$tmp/out" 2>&1 || rc=$$?; \
		test "$$rc" = 2; grep -Eq 'KVM requires|CM5_X86_ACCEL must be' "$$tmp/out"; }; \
	forbid CM5_ARM_CASE=mixed CM5_X86_ACCEL=auto; \
	forbid CM5_ARM_CASE=sel4 CM5_X86_ACCEL=kvm; \
	for option in CM5_BOOT_WATCH=1 CM5_X86_TCG=single CM5_X86_TICKS=periodic; do \
		forbid CM5_ARM_CASE=mixed CM5_X86_ACCEL=kvm "$$option"; \
	done; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	root="$(CURDIR)/docs/qualification/dec31"; cd "$$tmp"; \
	load() { src="$$root/$$1"; epoch=$$(cat "$$src/launch.epoch"); \
		for f in "$$src"/[0-6].log.gz "$$src"/[1356].kernel.gz; do gzip -dc "$$f" >"$$(basename "$$f" .gz)"; done; }; \
	reject() { rc=0; timeout 3 ./check stock "$$epoch" "$$1" >actual || rc=$$?; test "$$rc" = 1; \
		grep -q '^{"slot":3,.*"startup":false}' actual; }; \
	load cm5-console/cpu/mixed; reject kvm; \
	rc=0; timeout 3 ./check periodic "$$epoch" kvm >actual || rc=$$?; test "$$rc" = 2; \
	for round in 1 2; do \
		for case in cpu$$round/mixed cpu$$round/mixed-loss vk$$round/mixed-vulkan vk$$round/mixed-vulkan-loss; do \
			load "cm5-kvm/$$case"; timeout 3 ./check stock "$$epoch" kvm >actual; cmp actual "$$src/startup.jsonl"; \
			test "$$(grep -c '"kvm_detected":[1-9].*"kvm_boot":[1-9].*"startup":true' actual)" = 4; \
			reject split; \
		done; \
	done; \
	cp 3.kernel original; \
	for marker in 'Hypervisor detected:' 'Booting paravirtualized kernel on'; do \
		sed "/$$marker/d" original >3.kernel; reject kvm; \
		sed "/$$marker/p" original >3.kernel; reject kvm; \
		sed "/$$marker/s/KVM/other/" original >3.kernel; reject kvm; \
	done; \
	sed '/Hypervisor detected:/h; /Hypervisor detected:/d; /Booting paravirtualized kernel on/G' original >3.kernel; reject kvm; \
	for mode in stock single; do \
		load "cm5-kvm/$$mode/mixed"; timeout 3 ./check stock "$$epoch" split >actual; cmp actual "$$src/startup.jsonl"; reject kvm; \
	done; \
	load cm5-kvm/drop/mixed; rc=0; timeout 3 ./check stock "$$epoch" kvm >actual || rc=$$?; \
	test "$$rc" = 1; cmp actual "$$src/startup.jsonl"; \
	grep -q '^CM5_TEST_DROP socket' 5.log; grep -Eq '^CM5_LINKS_RESULT [0-9]+ [0-9]+ 110' 5.log; \
	grep -q '^CM5_LINKS_FAILED signal=14 exit=-1' 6.log; \
	test "$$(grep -c '^CM5_LINKS_ACCEPT ' 6.log)" = 5; \
	if grep -Eq '^CM5_LINKS_RELEASE|^CM5_LINKS_READY|^joined |^\{"map":' 6.log; then exit 1; fi; \
	echo 'PASS: mixed KVM startup and TCG cross-profile, missing, duplicate, replaced and reordered marker refusals'

.PHONY: test-cm5-console
test-host: test-cm5-console
test-cm5-console:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/boot_span.rs -o "$$tmp/span"; \
	root="$(CURDIR)/docs/qualification/dec31/cm5-console"; cd "$$tmp"; \
	for case in cpu/mixed cpu/mixed-loss vulkan/mixed-vulkan vulkan/mixed-vulkan-loss noise/mixed; do \
		src="$$root/$$case"; epoch=$$(cat "$$src/launch.epoch"); \
		for file in "$$src"/[0-6].*.gz; do gzip -dc "$$file" >"$$(basename "$$file" .gz)"; done; \
		timeout 5 ./check stock "$$epoch" split >actual; cmp actual "$$src/startup.jsonl"; \
		if test -f "$$src/spans"; then \
			for i in 1 3 5 6; do \
				set --; if test "$$i" != 6; then set -- 6.kernel 6.sched; fi; \
				timeout 5 ./span --split "$$i" "$$i.kernel" "$$i.sched" "$$i.log" "$$i.user.sched" "$$@"; \
			done >actual; cmp actual "$$src/spans"; \
		fi; \
	done; \
	for i in 1 3 5; do grep -q 'forced console overlap' "$$i.kernel"; grep -Fxq CM5_LINKS_CONNECTED "$$i.log"; done; \
	cp 3.kernel kernel; cp 3.log user; \
	reject() { rc=0; timeout 3 ./check stock "$$epoch" split >actual || rc=$$?; test "$$rc" = 1; \
		grep -q '^{"slot":3,.*"startup":false}' actual; cp kernel 3.kernel; cp user 3.log; }; \
	rm 3.kernel; reject; rm 3.log; reject; cp 1.kernel 3.kernel; reject; cp 1.log 3.log; reject; \
	sed 's/cm5_slot=3/cm5_slot=1/' kernel >3.kernel; reject; sed 's/cm5_epoch=/cm5_epoch=0/' kernel >3.kernel; reject; \
	sed '/CM5_DRAINED/d' kernel >3.kernel; reject; sed '/CM5_DRAINED/p' kernel >3.kernel; reject; \
	sed 's/CM5_DRAINED 3 /CM5_DRAINED 3 x/' kernel >3.kernel; reject; \
	sed '/reboot: Power down/d' kernel >3.kernel; reject; head -c -1 kernel >3.kernel; reject; \
	sed '/CM5_LINKS_CONNECTED/d' user >3.log; reject; head -c -1 user >3.log; reject; \
	echo CM5_EXIT 0 >>3.log; reject; cat user >>3.kernel; reject; cat kernel user >3.log; reject; \
	for reason in 'Kernel panic' 'Oops:' 'BUG: soft lockup' 'rcu: detected stall'; do \
		echo "[    2.012345] $$reason" >>3.kernel; reject; \
	done; \
	sed -E 's/^(3 [0-9]+ [0-9]+ [0-9]+ [0-9]+ [0-9]+ )([0-9]+)/\19999999/' 3.user.sched >bad; rc=0; \
	timeout 3 ./span --split 3 kernel 3.sched user bad >out 2>err || rc=$$?; test "$$rc" = 1; grep -q "unpaired schedule" err; \
	echo 'PASS: paired x86 console captures, forced overlap and invalid stream refusals'

.PHONY: test-cm5-boot-span test-cm5-boot-watch
test-host: test-cm5-boot-span
test-cm5-boot-span:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/boot_span.rs -o "$$tmp/span"; \
	root="$(CURDIR)/docs/qualification/dec31/cm5-boot"; cd "$$tmp"; \
	for case in named/mixed named/mixed-loss vulkan/mixed-vulkan vulkan/mixed-vulkan-loss \
		r1/mixed r2/mixed r3/mixed r4/mixed r5/mixed r6/mixed; do \
		src="$$root/$$case"; \
		gzip -dc "$$src/6.log.gz" >server; gzip -dc "$$src/6.sched.gz" >threads; \
		for i in 1 3 5 6; do \
			gzip -dc "$$src/$$i.log.gz" >serial; gzip -dc "$$src/$$i.sched.gz" >samples; \
			set --; if test "$$i" != 6; then set -- server threads; fi; \
			/usr/bin/timeout 5 ./span "$$i" serial samples "$$@"; \
		done >actual; cmp actual "$$src/spans"; \
	done; \
	gzip -dc "$$root/r4/mixed/5.log.gz" >worker; gzip -dc "$$root/r4/mixed/5.sched.gz" >w; \
	gzip -dc "$$root/named/mixed/6.log.gz" >serial; gzip -dc "$$root/named/mixed/6.sched.gz" >samples; \
	rc=0; /usr/bin/timeout 3 ./span 5 worker w serial samples >out 2>err || rc=$$?; \
	test "$$rc" = 1; grep -q 'unrelated host times' err; \
	reject() { rc=0; /usr/bin/timeout 3 ./span 6 serial bad >/dev/null 2>&1 || rc=$$?; test "$$rc" = 1; }; \
	sed '1s/^6 /1 /' samples >bad; reject; sed '2d' samples >bad; reject; \
	sed '2s/^6 2 [0-9]*/6 2 1/' samples >bad; reject; \
	sed '2s/ [0-9]*$$/ 0/' samples >bad; reject; \
	sed -E '2s/^(([^ ]+ ){6})[^ ]+ /\11 /' samples >bad; reject; \
	head -c -1 samples >bad; reject; rm bad; ln -s samples bad; reject; rm bad; mkfifo bad; reject; rm bad; \
	cp samples bad; sed -i '/Run \/init as init process/p' serial; reject; \
	echo 'PASS: mixed boot schedule replay and invalid captures'

test-cm5-boot-watch:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/boot_watch.c -o "$$tmp/watch"; \
	cd "$$tmp"; \
	expect() { want="$$1"; shift; rc=0; /usr/bin/timeout -k 2 2 ./watch 1 "$$@" >serial 2>&1 || rc=$$?; test "$$rc" = "$$want"; }; \
	expect 23 nonzero /bin/sh -c 'exit 23'; expect 125 short /usr/bin/true; \
	echo saved >prior; expect 125 prior /usr/bin/false; grep -Fxq saved prior; \
	expect 124 frozen qemu-system-x86_64 -machine q35 -cpu max -smp 4 -accel tcg -S -nodefaults -display none -name debug-threads=on; \
	test "$$(wc -l <frozen)" -ge 2; pid=$$(cut -d' ' -f7 frozen | sort -u); \
	test -n "$$pid" && test ! -e "/proc/$$pid"; \
	echo 'PASS: stopped QEMU reaped, nonzero status and prior file preserved'

.PHONY: test-cm5-connect
test-host: test-cm5-connect
test-cm5-connect:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	root="$(CURDIR)/docs/qualification/dec31/cm5-connect"; cd "$$tmp"; \
	expect() { rc=0; /usr/bin/timeout -k 2 5 ./check stock "$$epoch" "$$mode" >actual || rc=$$?; test "$$rc" = "$$1"; }; \
	for case in before/mixed-loss persistent/mixed-loss cpu/mixed vulkan/mixed-vulkan badfd/mixed \
		cpu-final/mixed cpu-final/mixed-loss vk-final/mixed-vulkan vk-final/mixed-vulkan-loss recover/mixed-loss after/mixed-loss; do \
		src="$$root/$$case"; mode=dial; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$src/$$i.log.gz" >"$$i.log"; done; \
		epoch=$$(cat "$$src/launch.epoch"); \
		if test "$$case" = before/mixed-loss; then mode=links; fi; \
		case "$$case" in before/*|persistent/*|cpu/*) expect 1;; *) expect 0;; esac; \
		cmp actual "$$src/startup.jsonl"; \
	done; \
	mv 5.log saved; \
	sed '/^CM5_LINKS_RESULT 1 /d' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_DIAL 2 /d' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_DIAL 1 /p' saved >5.log; expect 1; \
	sed 's/^CM5_LINKS_DIAL 2 .*/CM5_LINKS_DIAL 2 1/' saved >5.log; expect 1; \
	sed 's/^CM5_LINKS_DIAL 2 3328/CM5_LINKS_DIAL 2 3324/' saved >5.log; expect 1; \
	sed 's/^CM5_LINKS_DIAL 2 3328/CM5_LINKS_DIAL 2 3325/' saved >5.log; expect 0; \
	sed 's/^CM5_LINKS_RESULT 1 .*/CM5_LINKS_RESULT 1 90000 110/' saved >5.log; expect 1; \
	sed 's/^CM5_LINKS_RESULT 2 /CM5_LINKS_RESULT 02 /' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_RESULT 1 /s/ 110\r*$$/ 0/' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_RESULT 2 /s/ 0\r*$$/ 110/' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_RESULT 2 /s/ 0\r*$$/ 4096/' saved >5.log; expect 1; \
	sed '/^CM5_LINKS_RESULT 2 /s/ 0\r*$$/ 0 extra/' saved >5.log; expect 1; \
	cp saved 5.log; expect 0; \
	echo 'PASS: mixed Linux connection retry, persistent drop and malformed receipts'

.PHONY: test-cm5-links
test-host: test-cm5-links
test-cm5-links:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	root="$(CURDIR)/docs/qualification/dec31/cm5-links"; cd "$$tmp"; \
	expect() { rc=0; /usr/bin/timeout -k 2 5 ./check stock "$$epoch" links >actual || rc=$$?; test "$$rc" = "$$1"; }; \
	for case in hold/mixed-vulkan-loss hold-single/mixed-vulkan-loss guests/mixed-vulkan guests/mixed-vulkan-loss \
		single/mixed single/mixed-loss single/mixed-vulkan single/mixed-vulkan-loss; do \
		src="$$root/$$case"; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$src/$$i.log.gz" >"$$i.log"; done; \
		epoch=$$(cat "$$src/launch.epoch"); \
		case "$$case" in hold*|guests/mixed-vulkan-loss) expect 1;; *) expect 0;; esac; \
		cmp actual "$$src/startup.jsonl"; \
	done; \
	cp 6.log server; cp 1.log worker; \
	for i in 0 1 2 3 4 5; do \
		sed "/^CM5_LINKS_ACCEPT $$i/d" server >6.log; expect 1; \
		sed "/^CM5_LINKS_ACCEPT $$i/p" server >6.log; expect 1; \
		sed "/^CM5_LINKS_RELEASE $$i/d" server >6.log; expect 1; \
	done; \
	sed 's/CM5_LINKS_ACCEPT 1/CM5_LINKS_ACCEPT 7/' server >6.log; expect 1; \
	sed 's/CM5_LINKS_RELEASE 1/CM5_LINKS_RELEASE 0/' server >6.log; expect 1; \
	sed '/^CM5_LINKS_LISTENING/d' server >6.log; expect 1; \
	sed '/^CM5_LINK eth1/d' server >6.log; expect 1; \
	sed 's/^CM5_LINK eth1 /CM5_LINK eth0 /' server >6.log; expect 1; \
	cp server 6.log; \
	sed 's/^CM5_LINK eth0 10.90.2.2/CM5_LINK eth0 10.90.1.2/' worker >1.log; expect 1; \
	sed '/^CM5_LINKS_CONNECTED/d' worker >1.log; expect 1; \
	sed '/^CM5_LINKS_ACK/p' worker >1.log; expect 1; \
	sed 's/^CM5_LINKS_ACK/CM5_LINKS_REFUSED/' worker >1.log; expect 1; \
	sed 's/^CM5_LINKS_CONNECTED/TMP/;s/^CM5_LINKS_ACK/CM5_LINKS_CONNECTED/;s/^TMP/CM5_LINKS_ACK/' worker >1.log; expect 1; \
	cp worker 1.log; expect 0; \
	echo 'PASS: direct mixed Linux barrier receipts and rejected console mutations'

.PHONY: test-cm5-startup
test-host: test-cm5-startup
test-cm5-startup:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/check"; \
	root="$(CURDIR)/docs/qualification/dec31"; cd "$$tmp"; \
	expect() { rc=0; /usr/bin/timeout -k 2 5 ./check >actual || rc=$$?; test "$$rc" = "$$1"; }; \
	for case in silent negative slot series/mixed-loss series/mixed-vulkan series/mixed-vulkan-loss series/mixed repeat/mixed-loss repeat/mixed \
		wide/mixed-vulkan wide/mixed-vulkan-loss wide/mixed-loss wide/mixed; do \
		src="$$root/cm5-early/$$case"; logs="$$src"; \
		if test "$$case" = silent; then logs="$$root/cm5-collect/guests/mixed"; fi; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$logs/$$i.log.gz" >"$$i.log"; done; \
		case "$$case" in silent|negative|slot|series/mixed-loss) expect 1;; *) expect 0;; esac; \
		cmp actual "$$src/startup.jsonl"; \
	done; \
	mv 3.log saved; \
	sed '/bootconsole .* enabled/d' saved >3.log; expect 1; \
	sed 's/^CM5_BOOT 3 /CM5_BOOT 5 /' saved >3.log; expect 1; \
	sed 's/^CM5_BOOT 3 ./CM5_BOOT 3 Z/' saved >3.log; expect 1; \
	sed 's/^CM5_CLOCK rtc=/CM5_CLOCK rtc=X/' saved >3.log; expect 1; \
	sed 's/^CM5_ARCH x86_64/CM5_ARCH aarch64/' saved >3.log; expect 1; \
	{ grep '^CM5_LINKS_READY' saved; sed '/^CM5_LINKS_READY/d' saved; } >3.log; expect 1; \
	cat saved saved >3.log; expect 1; \
	cp saved 3.log; printf 'partial' >>3.log; expect 1; \
	cp saved 3.log; printf 'bad\000line\n' >>3.log; expect 1; \
	cp saved 3.log; printf '[    9.123456] Kernel panic - injected\n' >>3.log; expect 1; \
	cp saved 3.log; printf '[    9.123456] rcu: INFO: rcu_preempt detected stalls on CPUs/tasks:\n' >>3.log; expect 1; \
	rm 3.log; ln -s saved 3.log; expect 1; rm 3.log; mkfifo 3.log; expect 1; \
	echo 'PASS: mixed Linux startup receipts, archived failures and malformed captures'

# Only for trusted private captures. Never package the lost volume.
.PHONY: test-cm5-field-journal test-cm5-field-retry-journal
test-cm5-field-journal test-cm5-field-retry-journal:
	@set -eu; test -n "$(CM5_FIELD_CAPTURE)"; src=$$(realpath "$(CM5_FIELD_CAPTURE)"); \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_field_recovery.rs -o "$$tmp/check"; \
	(cd "$$src"; "$$tmp/check" $(if $(findstring retry,$@),retry,crash)); cd "$$tmp"; \
	cp "$$src/records.sha256" "$$src/lost.sha256" "$$src/before.ext4" .; \
	gzip -dc "$$src/lost.raw.gz" >lost.raw; sha256sum -c lost.sha256; \
	LC_ALL=C dumpe2fs -h lost.raw >actual; \
	for info in actual before.ext4; do grep -E '^Filesystem (UUID|features):' "$$info" >"$$info.id"; done; \
	cmp actual.id before.ext4.id; \
	cp --reflink=never lost.raw replay.raw; LC_ALL=C e2fsck -p -E journal_only replay.raw; \
	cut -d' ' -f3 records.sha256 | while read -r f; do echo "dump /job/$$f $$f"; done >dump; \
	debugfs -f dump replay.raw >read.log; sha256sum --quiet -c records.sha256; \
	sha256sum -c lost.sha256; test "$$(stat -c %s members.job.v1)" = 288; \
	job=$$(od -An -v -tx1 -j256 -N32 members.job.v1 | tr -d ' \n'); \
	test "$$job" = "$$(grep '^{"checkpoint_job":' "$$src/6.log" | jq -er .checkpoint_job)"; \
	echo 'PASS: private journal replay recovered all 28 records and exact selected job'

CM5_FIELD_REPLAYS := $(addprefix test-cm5-mixed-field-,recovery-replay crash-replay retry-replay)
.PHONY: $(CM5_FIELD_REPLAYS)
$(CM5_FIELD_REPLAYS): private FIELD_MODE = $(patsubst test-cm5-mixed-field-%,%,$(patsubst %-replay,%,$@))
$(CM5_FIELD_REPLAYS):
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_field_recovery.rs -o "$$tmp/check"; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/start"; \
	base="$(CURDIR)/docs/qualification/dec31/cm5-field-$(FIELD_MODE)"; \
	cd "$$tmp"; mkdir bad cold; how=$(filter-out recovery,$(FIELD_MODE)); \
	set -- $(if $(filter recovery,$(FIELD_MODE)),pilot) first repeat $(if $(filter retry,$(FIELD_MODE)),readback final); \
	total=$$#; for run do \
		if test -n "$$how"; then \
			cp "$$base/$$run/"*.ext4 "$$base/$$run/cut.json" "$$base/$$run/lost.sha256" .; \
		fi; \
		for phase in . bad cold; do \
			src="$$base/$$run/$$phase"; cp "$$src/records.sha256" "$$phase/"; \
			for f in "$$src"/[0-6].log.gz "$$src"/[1356].kernel.gz; do gzip -dc "$$f" >"$$phase/$$(basename "$$f" .gz)"; done; \
			epoch=$$(cat "$$src/launch.epoch"); mode=kvm; \
			if test "$$phase" = . && test -n "$$how"; then mode=kvm-field-cut; fi; \
			(cd "$$phase"; "$$tmp/start" stock "$$epoch" "$$mode" >actual; cmp actual "$$src/startup.jsonl"; \
				for other in kvm kvm-cut kvm-field-cut; do \
					if test "$$mode" != "$$other"; then \
						rc=0; "$$tmp/start" stock "$$epoch" "$$other" >out || rc=$$?; \
						test "$$rc" = 1; grep -q '^{"slot":6,.*"startup":false}' out; \
					fi; \
				done); \
		done; ./check $$how; \
		if test -n "$$how"; then \
			case "$$run" in readback|final) \
				offset=$$(awk '/^CM5_FIELD retry / {print $$5}' cold/6.log); \
				for map in 1 2; do echo "PASS: offline map $$map verified 196608 pixels, 44979 capped"; done >expected; \
				gzip -dc "$$base/$$run/pixels.log.gz" >actual; cmp expected actual; \
				gzip -dc "$$base/$$run/challenge.log.gz" >challenge; \
				./check challenge "$$offset"; \
				sed -i 's/got 255/got 254/' challenge; \
				rc=0; ./check challenge "$$offset" 2>denied || rc=$$?; test "$$rc" = 101; \
				;; esac; \
			job=$$(grep '^{"checkpoint_job":' 6.log | jq -er .checkpoint_job); \
			echo "$$job" >>jobs; grep '^Filesystem UUID:' before.ext4 >>volumes; \
			cat [0-6].log bad/[0-6].log cold/[0-6].log | sed -n 's/^CM5_BOOT [0-6] //p' | tr -d '\r' >>boots; \
		fi; \
	done; \
	deny() { rc=0; ./check $$how 2>denied || rc=$$?; test "$$rc" = 101; }; \
	if test -n "$$how"; then \
		test "$$(sort -u jobs | wc -l)" = "$$total"; test "$$(sort -u volumes | wc -l)" = "$$total"; \
		test "$$(sort -u boots | wc -l)" = "$$((21 * total))"; \
		cp cold/6.log original; sed -i "s/$$job/$$(head -1 jobs)/" cold/6.log; deny; cp original cold/6.log; \
		for f in cut.json before.ext4 after.ext4 6.kernel 6.log; do \
			cp "$$f" original; \
			case $$f in \
			cut.json) sed -i 's/signal":9/signal":15/' "$$f";; \
			before.ext4) sed -i 's/needs_recovery//g' "$$f";; \
			after.ext4) sed -i '/^Filesystem UUID:/s/.$$/Z/' "$$f";; \
			6.kernel) echo 'EXT4-fs (vda): unmounting filesystem' >>"$$f";; \
			6.log) sed -i 's|saved 2/3|saved 5/3|' "$$f";; \
			esac; deny; cp original "$$f"; \
		done; echo 'PASS: wrong job and five invalid Vulkan VM loss receipts rejected'; \
	fi; \
	if test "$$how" = retry; then \
		for change in '/^discarded/d' 's/16404 partial/16403 partial/' '/^lost /d' \
			's/^CM5_FIELD retry [0-5]/CM5_FIELD retry 2/' 's/"retries":1/"retries":0/'; do \
			cp cold/6.log original; sed -i "$$change" cold/6.log; deny; cp original cold/6.log; \
		done; \
		for change in '/^cut slot/d' '/^CM5_FIELD killed/d' '/^CM5_DISPATCH/p'; do \
			cp cold/2.log original; sed -i "$$change" cold/2.log; deny; cp original cold/2.log; \
		done; \
		slot=$$(grep -l '^CM5_DISPATCH .* 8192 1' cold/[0-5].log); cp "$$slot" original; \
		sed -i 's/ 8192 1/ 8192 0/' "$$slot"; deny; cp original "$$slot"; \
		echo 'PASS: nine invalid retry receipts rejected'; \
	fi; \
	for change in '/CM5_UNTOUCHED/d' '/CM5_RESTORED 2/d' 's/rejected digest/rejected computation/'; do \
		cp bad/6.log original; sed -i "$$change" bad/6.log; deny; cp original bad/6.log; \
	done; \
	cp bad/0.log original; sed -i '/^CM5_FIELD/i CM5_DISPATCH 2 0 8192 0' bad/0.log; deny; cp original bad/0.log; \
	sed -i '0,/^CM5_SHADER_READY/{ /^CM5_SHADER_READY/d; }' bad/0.log; deny; cp original bad/0.log; \
	cp bad/records.sha256 original; cp records.sha256 bad/records.sha256; deny; cp original bad/records.sha256; \
	slot=$$(grep -l '^CM5_DISPATCH ' cold/[0-5].log | head -1); cp "$$slot" original; \
	sed -i '/^CM5_DISPATCH /d' "$$slot"; deny; cp original "$$slot"; \
	sed -i 's/"errors":0/"errors":1/' cold/6.log; deny; \
	echo 'PASS: eight invalid field recovery transcripts rejected'

.PHONY: test-cm5-mixed-crash-replay
test-cm5-mixed-crash-replay:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_mixed_resume.rs -o "$$tmp/check"; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 tools/cm5-pool/test_startup.c -o "$$tmp/start"; \
	base="$(CURDIR)/docs/qualification/dec31/cm5-crash"; cd "$$tmp"; mkdir cold; \
	deny() { rc=0; "$$@" >out 2>denied || rc=$$?; test "$$rc" = 1; }; \
	for run in first repeat final; do \
		cp "$$base/$$run/"*.ext4 "$$base/$$run/cut.json" .; \
		for phase in . cold; do \
			src="$$base/$$run/$$phase"; cp "$$src/records.sha256" "$$phase/"; \
			for f in "$$src"/[0-6].log.gz "$$src"/[1356].kernel.gz; do gzip -dc "$$f" >"$$phase/$$(basename "$$f" .gz)"; done; \
			mode=kvm; other=kvm-cut; if test "$$phase" = .; then mode=kvm-cut; other=kvm; fi; \
			epoch=$$(cat "$$src/launch.epoch"); \
			(cd "$$phase"; "$$tmp/start" stock "$$epoch" "$$mode" >actual; cmp actual "$$src/startup.jsonl"; \
				deny "$$tmp/start" stock "$$epoch" "$$other"; grep -q '^{"slot":6,.*"startup":false}' out); \
		done; ./check crash; \
	done; \
	for f in cut.json before.ext4 after.ext4 6.kernel 6.log; do \
		cp "$$f" original; \
		case $$f in \
		cut.json) sed -i 's/signal":9/signal":15/' "$$f";; \
		before.ext4) sed -i 's/needs_recovery//g' "$$f";; \
		after.ext4) sed -i '/^Filesystem UUID:/s/.$$/Z/' "$$f";; \
		6.kernel) echo 'EXT4-fs (vda): unmounting filesystem' >>"$$f";; \
		6.log) sed -i 's|saved 5/3|saved 5/2|' "$$f";; \
		esac; rc=0; ./check crash 2>denied || rc=$$?; test "$$rc" = 101; cp original "$$f"; \
	done; \
	echo 'PASS: incorrect shutdown modes and five altered VM loss receipts rejected'

.PHONY: test-cm5-mixed-cold-replay
test-cm5-mixed-cold-replay:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_mixed_resume.rs -o "$$tmp/check"; \
	base="$(CURDIR)/docs/qualification/dec31/cm5-cold"; cd "$$tmp"; mkdir cold; \
	for run in first repeat final; do \
		for phase in . cold; do \
			src="$$base/$$run/$$phase"; cp "$$src/records.sha256" "$$phase/"; \
			for f in 0.log 1.log 2.log 3.log 4.log 5.log 6.log 6.kernel; do \
				gzip -dc "$$src/$$f.gz" >"$$phase/$$f"; \
			done; \
		done; ./check cold; \
	done; \
	deny() { rc=0; ./check cold 2>denied || rc=$$?; test "$$rc" = 101; }; \
	for f in 6.log 6.kernel records.sha256; do \
		cp "cold/$$f" original; \
		case $$f in \
		6.log) sed -i '/default scope denied/d' cold/6.log;; \
		6.kernel) sed -i 's/mounted filesystem/missing volume/' cold/6.kernel;; \
		records.sha256) sed -i '1s/^/x/' cold/records.sha256;; \
		esac; deny; cp original "cold/$$f"; \
	done; \
	cp 1.log cold/1.log; sed -i '/CM5_RESUME disconnected/d' cold/1.log; deny; \
	echo 'PASS: missing scope denial, volume, altered roster and reused boot rejected'

.PHONY: qualification-cm5-mixed-resume
qualification-cm5-mixed-resume:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-resume

.PHONY: test-cm5-mixed-resume-replay
test-cm5-mixed-resume-replay:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_mixed_resume.rs -o "$$tmp/check"; \
	base="$(CURDIR)/docs/qualification/dec31/cm5-resume"; cd "$$tmp"; \
	for run in pilot first repeat; do \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$base/$$run/mixed-resume/$$i.log.gz" >"$$i.log"; done; \
		./check; \
	done; \
	cp 6.log original; \
	for change in '/^{"port":5308/,$$s/[0-9a-f]\{64\}/0000000000000000000000000000000000000000000000000000000000000000/' \
		's/"restored":3,/"restored":2,/' '/^checkpoint rejected/d' \
		'/"map":5,/s/"completed":\[[0-9]*/"completed":[25/' \
		's/4031247/4031248/' '/^CM5_RESUME coordinator killed/d'; do \
		sed "$$change" original >6.log; rc=0; ./check 2>denied || rc=$$?; test "$$rc" = 101; \
	done; \
	cp original 6.log; sed -i '/^CM5_RESUME disconnected/d' 2.log; \
	rc=0; ./check 2>denied || rc=$$?; test "$$rc" = 101; \
	echo 'PASS: seven malformed mixed recovery transcripts rejected'

.PHONY: qualification-cm5-mixed-rejoin
qualification-cm5-mixed-rejoin:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-rejoin

.PHONY: qualification-cm5-mixed-silent
qualification-cm5-mixed-silent:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-silent
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-vulkan-silent

.PHONY: qualification-cm5-mixed-vulkan
qualification-cm5-mixed-vulkan:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-vulkan
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-vulkan-loss

.PHONY: qualification-cm5-mixed
qualification-cm5-mixed:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed
	$(MAKE) test-cm5-arm CM5_ARM_CASE=mixed-loss

.PHONY: qualification-cm5-native
qualification-cm5-native:
	AOS_NATIVE_TILE=1 $(MAKE) test-child-spawn

.PHONY: qualification-cm5-sel4-vulkan
qualification-cm5-sel4-vulkan:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-vulkan
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-vulkan-loss
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-vulkan-board-loss
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-vulkan-late

.PHONY: qualification-cm5-sel4
qualification-cm5-sel4:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-loss
	$(MAKE) test-cm5-arm CM5_ARM_CASE=sel4-board-loss

.PHONY: test-cm5-arm
.PHONY: qualification-cm5-capacity
qualification-cm5-capacity:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=capacity

.PHONY: qualification-cm5-shutdown
qualification-cm5-shutdown:
	@set -eu; dir="$(abspath $(CM5_LAB))/arm/shutdown-panic"; mkdir -p "$$dir"; \
	rm -f "$$dir/6.log" "$$dir/result.json" "$$dir/rejection.json"; \
	if $(MAKE) test-cm5-arm CM5_ARM_CASE=shutdown-panic >"$$dir/run.log" 2>&1; then exit 1; fi; \
	grep -q '^unclean Linux shutdown in slot 6$$' "$$dir/run.log"; \
	grep -q 'Kernel panic .*Attempted to kill init' "$$dir/6.log"; \
	grep -q '^CM5_EXIT 0' "$$dir/6.log"; \
	test "$$(grep -c '^{"step":.*"verified":true}' "$$dir/6.log")" = 6; \
	grep -q '"passed":false' "$$dir/result.json"; \
	echo '{"scenario":"reject-post-job-panic","passed":true}' | tee "$$dir/rejection.json"

qualification-cm5-arm:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=ordinary
	$(MAKE) test-cm5-arm CM5_ARM_CASE=loss

CM5_REPLAYS := qualification-cm5-six-publish-replay qualification-cm5-six-late-replay qualification-cm5-six-sync-replay qualification-cm5-six-rotate-replay qualification-cm5-six-crl-replay qualification-cm5-six-icd-replay qualification-cm5-six-replay qualification-cm5-six-deny-replay qualification-cm5-six-integrity-replay
.PHONY: $(CM5_REPLAYS)
qualification-cm5-six-publish-replay: private CM5_REPLAY_CASES := $(CM5_PUBLICATION_CASES)
qualification-cm5-six-publish-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec28/cm5-arm-publication
qualification-cm5-six-publish-replay: build-cm5-dispatch
qualification-cm5-six-late-replay: private CM5_REPLAY_CASES := pilot six-vulkan-late six-control
qualification-cm5-six-late-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec27/cm5-six-late
qualification-cm5-six-late-replay: build-cm5-dispatch
qualification-cm5-six-icd-replay: private CM5_REPLAY_CASES := six-no-icd six-control
qualification-cm5-six-icd-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-icd
qualification-cm5-six-icd-replay: build-cm5-dispatch
qualification-cm5-six-replay: private CM5_REPLAY_CASES := six six-cut six-vulkan six-vulkan-cut
qualification-cm5-six-sync-replay: private CM5_REPLAY_CASES := six-stale six-sync
qualification-cm5-six-sync-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-sync
qualification-cm5-six-rotate-replay: private CM5_REPLAY_CASES := six-withdraw six-refresh
qualification-cm5-six-rotate-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-rotate
qualification-cm5-six-crl-replay: private CM5_REPLAY_CASES := six-revoked six-current
qualification-cm5-six-crl-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-guest-crl
qualification-cm5-six-deny-replay: private CM5_REPLAY_CASES := six-deny six
qualification-cm5-six-integrity-replay: private CM5_REPLAY_CASES := six-damage six-control
qualification-cm5-six-integrity-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-integrity
qualification-cm5-six-deny-replay: private CM5_SIX_PROOF := $(CURDIR)/docs/qualification/dec26/cm5-six-deny
CM5_SIX_PROOF ?= $(CURDIR)/docs/qualification/dec26/cm5-six-vmm
qualification-cm5-six-replay qualification-cm5-six-integrity-replay: build-cm5-dispatch
$(CM5_REPLAYS):
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	for case in $(CM5_REPLAY_CASES); do \
		src="$(abspath $(CM5_SIX_PROOF))/$$case"; out="$$tmp/$$case"; mkdir "$$out"; \
		cp "$$src"/console-*.json "$$src/result.json" "$$out/"; \
		for name in 0 1 2 3 4 5 6 sel4-0 sel4-1 sel4-2 sel4-3 sel4-4 sel4-5; do \
			gzip -dc "$$src/$$name.log.gz" >"$$out/$$name.log"; \
		done; \
		loss=0; case $$case in *-cut) loss=2; cp "$$src/cut.json" "$$out/";; esac; \
		case $$case in \
			six-control|six-publish-allow) (cd "$$out"; "$(abspath $(CM5_ARM_OUT))/check-dispatch" arm 0 timed);; \
			pilot|six-vulkan-late) (cd "$$out"; "$(abspath $(CM5_ARM_OUT))/check-dispatch" arm late timed);; \
			six-vulkan*) (cd "$$out"; "$(abspath $(CM5_ARM_OUT))/check-dispatch" arm "$$loss");; \
		esac; \
	done; \
	if test -n "$(filter qualification-cm5-six-publish-replay,$@)"; then \
		$(MAKE) test-cm5-six-publish-pair CM5_WORKER_SPLIT=1 CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-late-replay,$@)"; then \
		$(MAKE) test-cm5-six-late-pair CM5_WORKER_SPLIT=1 CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-icd-replay,$@)"; then \
		$(MAKE) test-cm5-six-icd CM5_WORKER_SPLIT=1 CM5_ICD_CAPTURE="$$tmp/six-no-icd"; \
		$(MAKE) test-cm5-six-icd-pair CM5_WORKER_SPLIT=1 CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-sync-replay,$@)"; then \
		$(MAKE) test-cm5-six-stale CM5_STALE_CAPTURE="$$tmp/six-stale"; \
		$(MAKE) test-cm5-six-sync-pair CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-rotate-replay,$@)"; then \
		$(MAKE) test-cm5-six-withdraw CM5_WITHDRAW_CAPTURE="$$tmp/six-withdraw"; \
		$(MAKE) test-cm5-six-rotate-pair CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-crl-replay,$@)"; then \
		$(MAKE) test-cm5-six-deny-receipts CM5_DENIED_CAPTURE="$$tmp/six-revoked"; \
		$(MAKE) test-cm5-six-deny-pair CM5_SIX_CAPTURE="$$tmp" CM5_DENIAL_CASE=six-revoked; \
	elif test -n "$(filter qualification-cm5-six-deny-replay,$@)"; then \
		$(MAKE) test-cm5-six-deny-receipts CM5_DENIED_CAPTURE="$$tmp/six-deny"; \
		$(MAKE) test-cm5-six-deny-pair CM5_SIX_CAPTURE="$$tmp"; \
	elif test -n "$(filter qualification-cm5-six-integrity-replay,$@)"; then \
		$(MAKE) test-cm5-six-damage CM5_DAMAGE_CAPTURE="$$tmp/six-damage"; \
		$(MAKE) test-cm5-six-damage-pair CM5_SIX_CAPTURE="$$tmp"; \
	else $(MAKE) test-cm5-six-receipts CM5_SIX_CAPTURE="$$tmp"; fi

.PHONY: qualification-cm5-six-publish test-cm5-six-publish-deny test-cm5-six-publish-pair
qualification-cm5-six-publish:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-publish-deny CM5_WORKER_SPLIT=1
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-publish-allow CM5_WORKER_SPLIT=1
	@set -e; for f in init pool mandelbrot.spv; do cmp "$(CM5_LAB)/arm/six-publish-deny/$$f" "$(CM5_LAB)/arm/six-publish-allow/$$f"; done
	$(MAKE) test-cm5-six-publish-pair CM5_WORKER_SPLIT=1

test-cm5-six-publish-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-publish-deny test-cm5-six-publish-pair:
	@set -eu; name=$(if $(filter test-cm5-six-publish-deny,$@),replay_publish_deny,replay_publish_pair); \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-cm5-six-late test-cm5-six-late-pair
qualification-cm5-six-late:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-vulkan-late CM5_WORKER_SPLIT=1
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-control CM5_WORKER_SPLIT=1
	@set -e; for f in pool mandelbrot.spv; do cmp "$(CM5_LAB)/arm/six-vulkan-late/$$f" "$(CM5_LAB)/arm/six-control/$$f"; done
	$(MAKE) test-cm5-six-late-pair CM5_WORKER_SPLIT=1

test-cm5-six-late-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-late-pair:
	@set -eu; report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact replay_late_pair) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test replay_late_pair ... ok"

.PHONY: test-cm5-six-receipts
test-cm5-six-receipts: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-receipts:
	@set -eu; cases="replay_six reject_changed_receipts reject_invalid_credits reject_mixed_worker_schedules"; \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --include-ignored --exact $$cases) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; for name in $$cases; do printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"; done

.PHONY: qualification-cm5-six-vmm
qualification-cm5-six-vmm:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-cut
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-vulkan
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-vulkan-cut
	$(MAKE) test-cm5-six-receipts

.PHONY: qualification-cm5-six-icd test-cm5-six-icd test-cm5-six-icd-pair record-cm5-six-icd
qualification-cm5-six-icd:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-no-icd CM5_WORKER_SPLIT=1
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-control CM5_WORKER_SPLIT=1
	@set -e; for f in init pool mandelbrot.spv; do cmp "$(CM5_LAB)/arm/six-no-icd/$$f" "$(CM5_LAB)/arm/six-control/$$f"; done
	$(MAKE) test-cm5-six-icd-pair CM5_WORKER_SPLIT=1

record-cm5-six-icd: test-cm5-six-icd
	@test -n "$$CM5_ICD_CAPTURE"
	@printf '{"scenario":"six-no-icd","boots":7,"admitted":5,"maps":0,"passed":true}\n' | tee "$$CM5_ICD_CAPTURE/result.json"

test-cm5-six-icd-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-icd test-cm5-six-icd-pair:
	@set -eu; name=replay_icd$(if $(filter test-cm5-six-icd-pair,$@),_pair); \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: test-cm5-six-damage test-cm5-six-damage-pair qualification-cm5-six-integrity record-cm5-six-damage
test-cm5-six-damage-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-damage test-cm5-six-damage-pair:
	@set -eu; name=replay_damage$(if $(filter test-cm5-six-damage-pair,$@),_pair); \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

# Only publish after replaying the raw console captures. Keep historical
# failures intact by using a separate directory for offline rechecks.
record-cm5-six-damage: test-cm5-six-damage
	@test -n "$$CM5_DAMAGE_CAPTURE"
	@printf '{"scenario":"six-damage","boots":7,"rejected_slot":2,"passed":true}\n' | tee "$$CM5_DAMAGE_CAPTURE/result.json"

.PHONY: qualification-cm5-six-schedule qualification-cm5-six-schedule-replay
qualification-cm5-six-schedule:
	$(MAKE) qualification-cm5-six-integrity CM5_WORKER_SPLIT=1

qualification-cm5-six-schedule-replay:
	$(MAKE) qualification-cm5-six-integrity-replay CM5_WORKER_SPLIT=1 CM5_SIX_PROOF="$(CURDIR)/docs/qualification/dec26/cm5-schedule"
	$(MAKE) qualification-cm5-six-integrity-replay CM5_WORKER_SPLIT=1 CM5_SIX_PROOF="$(CURDIR)/docs/qualification/dec26/cm5-schedule/second"

qualification-cm5-six-integrity:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-damage
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-control
	cmp "$(CM5_LAB)/arm/six-damage/pool" "$(CM5_LAB)/arm/six-control/pool"
	cmp "$(CM5_LAB)/arm/six-damage/mandelbrot.spv" "$(CM5_LAB)/arm/six-control/mandelbrot.spv"
	$(MAKE) test-cm5-six-damage-pair

.PHONY: test-cm5-six-deny-receipts
test-cm5-six-deny-receipts:
	@set -eu; report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact replay_denial) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx 'test replay_denial ... ok'

.PHONY: qualification-cm5-six-disk test-cm5-disk-receipts qualification-cm5-six-disk-replay
CM5_DISK_PROOF ?= $(CURDIR)/docs/qualification/dec26/cm5-arm-disk/six-disk
CM5_DISK_RESULT := {"scenario":"six-disk","boots":21,"workers":6,"maps":[6,0,6],"passed":true}
qualification-cm5-six-disk-replay:
	@set -eu; src="$(abspath $(CM5_DISK_PROOF))"; \
	printf '%s\n' '$(CM5_DISK_RESULT)' | cmp - "$$src/result.json"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	for phase in . cold recovery; do \
		in="$$src/$$phase"; out="$$tmp/$$phase"; mkdir -p "$$out"; \
		cp "$$in/inputs.sha256" "$$in/volumes" "$$out/"; \
		for i in 0 1 2 3 4 5; do \
			cp "$$in/console-$$i.json" "$$out/"; \
			gzip -dc "$$in/sel4-$$i.log.gz" >"$$out/sel4-$$i.log"; \
		done; \
		for i in 0 1 2 3 4 5 6; do gzip -dc "$$in/$$i.log.gz" >"$$out/$$i.log"; done; \
	done; \
	CM5_DISK_CAPTURE="$$tmp" $(MAKE) test-cm5-disk-receipts

qualification-cm5-six-disk:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-disk

test-cm5-disk-receipts:
	@set -eu; test -n "$$CM5_DISK_CAPTURE"; \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact replay_disk) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx 'test replay_disk ... ok'

.PHONY: qualification-cm5-six-sync test-cm5-six-stale test-cm5-six-sync-pair
qualification-cm5-six-sync:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-stale
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-sync
	cmp "$(CM5_LAB)/arm/six-stale/pool" "$(CM5_LAB)/arm/six-sync/pool"
	cmp "$(CM5_LAB)/arm/six-stale/init" "$(CM5_LAB)/arm/six-sync/init"
	$(MAKE) test-cm5-six-sync-pair

test-cm5-six-sync-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-stale test-cm5-six-sync-pair:
	@set -eu; name=$(if $(filter test-cm5-six-stale,$@),replay_stale,replay_sync_pair); \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-cm5-six-rotate test-cm5-six-withdraw test-cm5-six-rotate-pair
qualification-cm5-six-rotate:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-withdraw
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-refresh
	cmp "$(CM5_LAB)/arm/six-withdraw/pool" "$(CM5_LAB)/arm/six-refresh/pool"
	cmp "$(CM5_LAB)/arm/six-withdraw/init" "$(CM5_LAB)/arm/six-refresh/init"
	$(MAKE) test-cm5-six-rotate-pair

test-cm5-six-rotate-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-withdraw test-cm5-six-rotate-pair:
	@set -eu; name=$(if $(filter test-cm5-six-withdraw,$@),replay_withdraw,replay_rotate_pair); \
	report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-cm5-six-crl
qualification-cm5-six-crl:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-revoked
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-current
	cmp "$(CM5_LAB)/arm/six-revoked/pool" "$(CM5_LAB)/arm/six-current/pool"
	cmp "$(CM5_LAB)/arm/six-revoked/init" "$(CM5_LAB)/arm/six-current/init"
	$(MAKE) test-cm5-six-deny-pair CM5_DENIAL_CASE=six-revoked

.PHONY: qualification-cm5-six-deny
qualification-cm5-six-deny:
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six-deny
	$(MAKE) test-cm5-arm CM5_ARM_CASE=six
	cmp "$(CM5_LAB)/arm/six-deny/pool" "$(CM5_LAB)/arm/six/pool"
	cmp "$(CM5_LAB)/arm/six-deny/init" "$(CM5_LAB)/arm/six/init"
	$(MAKE) test-cm5-six-deny-pair

.PHONY: test-cm5-six-deny-pair
test-cm5-six-deny-pair: export CM5_DENIAL_CASE ?= six-deny
test-cm5-six-deny-pair: export CM5_SIX_CAPTURE ?= $(abspath $(CM5_LAB))/arm
test-cm5-six-deny-pair:
	@set -eu; report=$$(cargo test --locked --offline -p xtask --test cm5_six -- --ignored --exact replay_denial_pair) || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx 'test replay_denial_pair ... ok'

ifneq ($(CM5_DIRECT_MIXED),)
build-cm5-arm: build-cm5-startup
.PHONY: build-cm5-startup
build-cm5-startup:
	@mkdir -p "$(CM5_ARM_OUT)"
ifneq ($(CM5_CRASH)$(CM5_FIELD_RECOVERY),)
	@test "$(CM5_X86_ACCEL)" = kvm
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/local_run.c -o "$(CM5_ARM_OUT)/reap-vm"
endif
ifneq ($(CM5_CRASH),)
	rustc --edition 2021 -Dwarnings tools/cm5-pool/cut_vm.rs -o "$(CM5_ARM_OUT)/cut-vm"
endif
ifeq ($(CM5_BOOT_WATCH),1)
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/boot_watch.c -o "$(CM5_ARM_OUT)/watch"
endif
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/test_startup.c -o "$(CM5_ARM_OUT)/check-startup"
ifneq ($(CM5_FIELD_RECOVERY),)
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_field_recovery.rs -o "$(CM5_ARM_OUT)/check-field-recovery"
else ifneq ($(CM5_RESUME),)
	rustc --edition 2021 -Dwarnings tools/cm5-pool/test_mixed_resume.rs -o "$(CM5_ARM_OUT)/check-resume"
endif
endif

test-cm5-arm: build-cm5-arm $(if $(CM5_ARM_FIELD),build-cm5-dispatch)
	@set -eu; umask 077; dir="$(abspath $(CM5_ARM_OUT))"; kernel="$(abspath $(CM5_ARM_KERNEL))"; \
	if test -n "$(CM5_SEL4)" && test -z "$(CM5_ARM_DISK)"; then \
		test -f "$(CM5_ARM_MEDIA)" && test -r "$(CM5_ARM_MEDIA)" && test -s "$(CM5_ARM_MEDIA)" || { \
			echo "missing, unreadable or empty CM5 guest media: $(CM5_ARM_MEDIA)" >&2; exit 1; }; \
	fi; \
	printf '%s  %s\n' 94e37ccd7694d894e0d21f3f7c2e964046c77ce1c9208e11aa62fc98eb621696 "$$kernel" | sha256sum -c -; \
	tmp=$$(mktemp -d /tmp/cm5-arm.XXXXXXXX); jobs=""; selpid=""; b=""; profile=""; \
	epoch=0; startup_pending=0; startup_report() { mode=$(if $(filter kvm,$(CM5_X86_ACCEL)),kvm,split); if test -n "$(CM5_CRASH)" && test "$$phase" = first; then mode=$(if $(CM5_FIELD_RECOVERY),kvm-field-cut,kvm-cut); fi; (cd "$$dir" && ./check-startup "$(CM5_X86_TICKS)" "$$epoch" "$$mode" >startup.jsonl); }; \
	trap 'for p in $$jobs; do kill "$$p" 2>/dev/null || :; done; wait; if test "$$startup_pending" = 1; then startup_report || :; fi; rm -rf -- "$$tmp"; if test -n "$$b"; then rm -rf -- "$$b"; fi; if test -n "$$profile"; then rm -f -- "$$profile"; fi' EXIT; \
	trap 'exit 1' INT TERM; \
	if test -n "$(CM5_SEL4)"; then \
		$(MAKE) -C tools/agentctl; \
		b=$$(mktemp -d "$(CURDIR)/_build/cm5-XXXXXXXX"); \
		profile=$$(mktemp "$(CURDIR)/guest-profiles/cm5-XXXXXXXX.toml"); \
	fi; \
	for sub in dev proc sys keys lib/aarch64-linux-gnu; do mkdir -p "$$tmp/root/$$sub"; done; \
	cp "$$dir/init" "$$dir/pool" "$$tmp/root/"; \
	if test -n "$(CM5_ARM_FIELD)"; then \
		sed 's/^OpExecutionMode %main LocalSize 1 1 1$$/OpExecutionMode %main LocalSize $(CM5_FIELD_WIDTH) 1 1/' tools/cm5-pool/mandelbrot.spvasm >"$$dir/field.spvasm"; \
		grep -Fxq "OpExecutionMode %main LocalSize $(CM5_FIELD_WIDTH) 1 1" "$$dir/field.spvasm"; \
		spirv-as --target-env vulkan1.1 "$$dir/field.spvasm" -o "$$dir/mandelbrot.spv"; \
		spirv-val --target-env vulkan1.1 "$$dir/mandelbrot.spv"; \
		cp "$$dir/mandelbrot.spv" "$(CM5_ARM_SYSROOT)/usr/share/vulkan/icd.d/lvp_icd.json" "$$tmp/root/"; \
	fi; \
	for lib in ld-linux-aarch64.so.1 $(CM5_GUEST_LIBS) $(if $(CM5_ARM_FIELD),$(CM5_ARM_MESA)); do \
		cp -L "$(CM5_ARM_SYSROOT)/usr/lib/aarch64-linux-gnu/$$lib" "$$tmp/root/lib/aarch64-linux-gnu/"; \
	done; \
	nic=virtio-net-device; xkernel="$(abspath $(CM5_X86_KERNEL))"; \
	if test -n "$(CM5_MIXED)"; then \
		printf '%s  %s\n' 6f11cd68fc0d181bb4f9a72e2d0ec6a1c2a69a59f7b9bd6bf9538630d1102456 "$$xkernel" | sha256sum -c -; \
		nic=virtio-net-pci; mkdir -p "$$tmp/x86/lib64" "$$tmp/x86/lib/x86_64-linux-gnu"; \
		cp -L "$(CM5_X86_LIB)/ld-linux-x86-64.so.2" "$$tmp/x86/lib64/"; \
		for lib in $(CM5_GUEST_LIBS) $(if $(CM5_ARM_FIELD),$(CM5_X86_MESA)); do cp -L "$(CM5_X86_LIB)/$$lib" "$$tmp/x86/lib/x86_64-linux-gnu/"; done; \
		cp "$$dir/init-x86" "$$tmp/x86/init"; cp "$$dir/pool-x86" "$$tmp/x86/pool"; \
		if test -n "$(CM5_ARM_FIELD)"; then \
			cp "$(CM5_X86_ICD)" "$$tmp/x86/lvp_icd.json"; cp "$$dir/mandelbrot.spv" "$$tmp/x86/"; \
		fi; \
		(cd "$$dir"; sha256sum pool pool-x86 pool pool-x86 pool pool-x86 | cut -d' ' -f1 >pins); \
	fi; \
	cd "$$tmp"; ln -s aarch64-linux-gnu/ld-linux-aarch64.so.1 root/lib/ld-linux-aarch64.so.1; \
	openssl req -x509 -newkey ed25519 -nodes -days 1 -subj /CN=pool-test -keyout ca.key -out root/keys/ca.pem; \
	if test -n "$(CM5_ARM_CRL)"; then \
		: >index; echo 10 >number; \
		printf '%s\n' '[ca]' 'default_ca=job' '[job]' 'database=index' 'certificate=root/keys/ca.pem' \
			'private_key=ca.key' 'crlnumber=number' 'default_md=default' 'default_crl_days=1' >ca.cnf; \
		make_list() { openssl ca -config ca.cnf -gencrl -out list.pem; \
			openssl crl -in list.pem -noout -verify -CAfile root/keys/ca.pem -crlnumber; \
			openssl crl -in list.pem -outform DER -out "$$1"; }; \
		make_list old.der; \
		openssl req -new -newkey ed25519 -nodes -subj /CN=worker-2.cm5 -keyout two.key -out request; \
		printf 'subjectAltName=DNS:worker-2.cm5\nbasicConstraints=critical,CA:FALSE\n' >ext; \
		openssl x509 -req -days 1 -CA root/keys/ca.pem -CAkey ca.key -CAcreateserial -in request -extfile ext -out two.pem; \
		openssl verify -verify_hostname worker-2.cm5 -CAfile root/keys/ca.pem -CRLfile list.pem -crl_check two.pem; \
		if test -n "$(filter six-revoked six-withdraw six-publish-deny,$(CM5_ARM_CASE))"; then openssl ca -config ca.cnf -revoke two.pem; fi; \
		make_list new.der; \
		rc=0; LC_ALL=C openssl verify -CAfile root/keys/ca.pem -CRLfile list.pem -crl_check two.pem >verify.log 2>&1 || rc=$$?; \
		cat verify.log; if test -n "$(filter six-revoked six-withdraw six-publish-deny,$(CM5_ARM_CASE))"; then test $$rc = 2; grep -q 'error 23 .*certificate revoked' verify.log; else test $$rc = 0; fi; \
		if test -n "$(CM5_ARM_SYNC)"; then make_list final.der; fi; \
	fi; \
	is_vmm() { test -n "$$b" && { test "$$1" = 2 || { test -n "$(CM5_SIX)" && test "$$1" != 6; }; }; }; \
	set --; for i in $(if $(CM5_SIX),6 0 1 2 3 4 5,$(if $(CM5_SEL4),0 1 3 4 5 6 2,0 1 2 3 4 5 6)); do \
		id=worker-$$i; if test $$i = 6; then id=coordinator; fi; echo $$i >root/role; \
		if test "$(CM5_ARM_CASE)" = six-deny && test $$i = 2; then id=worker-3; fi; \
		if test -n "$(CM5_ARM_SYNC)"; then \
			cp old.der root/keys/current.der; rm -f root/keys/next.der; \
			if test $$i = 6; then cp new.der root/keys/current.der; cp final.der root/keys/next.der; fi; \
			if test "$(CM5_ARM_CASE)" = six-stale && test $$i = 2; then cp final.der root/keys/current.der; fi; \
		elif test -n "$(CM5_ARM_ROTATE)$(CM5_ARM_PUBLISH)"; then \
			cp old.der root/keys/current.der; rm -f root/keys/next.der; \
			if test $$i = 6; then cp new.der root/keys/next.der; fi; \
		elif test -n "$(CM5_ARM_CRL)"; then \
			cp new.der root/keys/current.der; \
			if test "$(CM5_ARM_CASE)" = six-revoked && test $$i = 2; then cp old.der root/keys/current.der; fi; \
		fi; \
		if test -n "$(CM5_ARM_CRL)" && test $$i = 2; then \
			cp two.key root/keys/key.pem; cp two.pem root/keys/cert.pem; \
		else \
			openssl req -new -newkey ed25519 -nodes -subj "/CN=$$id.cm5" -keyout root/keys/key.pem -out request; \
			printf 'subjectAltName=DNS:%s.cm5\nbasicConstraints=critical,CA:FALSE\n' "$$id" >ext; \
			openssl x509 -req -days 1 -CA root/keys/ca.pem -CAkey ca.key -CAcreateserial -in request -extfile ext -out root/keys/cert.pem; \
		fi; \
		image=root; if test -n "$(CM5_SIX)" && test $$i = 6; then cp root/keys/cert.pem server.pem; fi; \
		if test -n "$(CM5_MIXED)"; then \
			case $$i in 1|3|5|6) image=x86; cp -r root/keys root/role root/dev root/proc root/sys x86/;; esac; \
			if test $$i = 6; then cp "$$dir/pins" x86/; fi; \
			if test $$i = 0 || { test -n "$(CM5_REJOIN)" && test $$i = 1; }; then cp $$image/pool $$image/wrong; printf X >>$$image/wrong; fi; \
		fi; \
		if is_vmm "$$i"; then \
			date +%s >root/epoch; \
			openssl verify -attime "$$(cat root/epoch)" -CAfile root/keys/ca.pem $(if $(CM5_SIX),server.pem,x86/keys/cert.pem) root/keys/cert.pem; \
		fi; \
		if test "$(CM5_ARM_CASE)" = six-no-icd && test $$i = 2; then mv root/lvp_icd.json held.json; fi; \
		(cd "$$image"; find . -print | cpio --quiet -o -H newc --owner=0:0) >"$$i.cpio"; \
		if test -n "$(CM5_ARM_DISK)" && test $$i = 6; then \
			cp final.der root/keys/current.der; \
			(cd root; find . -print | cpio --quiet -o -H newc --owner=0:0) >recovery.cpio; \
		fi; \
		if is_vmm "$$i"; then \
			if test -n "$(filter six-no-icd six-control,$(CM5_ARM_CASE))"; then \
				cpio --quiet -it <"$$i.cpio" >members; expected=1; \
				if test "$(CM5_ARM_CASE)" = six-no-icd && test $$i = 2; then \
					mv held.json root/lvp_icd.json; expected=0; \
				fi; \
				test "$$(grep -Fxc lvp_icd.json members)" = "$$expected"; \
				printf 'CM5_ICD slot=%s manifests=%s\n' "$$i" "$$expected"; \
			fi; \
			rm root/epoch; \
			if test -n "$(CM5_ARM_FIELD)"; then \
				gzip -n -1 $$i.cpio; mv $$i.cpio.gz $$i.cpio; \
				rootfs='rootfstype=ramfs '; \
				size=83886080; dtb=b1e6eef9fa439028f6f131e4741febf7ab43e7ca163af13add6547ea29924795; \
			else \
				rootfs=''; \
				size=16777216; dtb=be81d5e202b3b0cb4544d87ed827026bd22e158360a9ac43a410ade279828253; \
			fi; \
			test $$(stat -c %s $$i.cpio) -le $$size; truncate -s "$$size" $$i.cpio; \
			mkdir -p "$$b/$$i"; cp $$i.cpio "$$b/$$i/worker.cpio"; digest=$$(sha256sum $$i.cpio | cut -d' ' -f1); \
			sed "s|@DIR@|_build/$${b##*/}/$$i|g;s/@ID@/$${b##*/}/;s/@DIGEST@/$$digest/;s/@DTB@/$$dtb/;s/@ROOTFS@/$$rootfs/" \
				"$(CURDIR)/tools/cm5-pool/worker.toml.in" >"$$profile"; \
			cp "$$profile" "$$dir/worker$(if $(CM5_SIX),-$$i).toml"; \
			$(MAKE) -C "$(CURDIR)" build BOARD=qemu_virt_aarch64 BUILD_DIR="$$b/$$i" GUEST_PROFILE="$${profile##*/}"; \
		fi; \
		rm -f $$image/wrong; \
		listen=on; if is_vmm "$$i"; then listen=off; fi; \
		if test $$i != 6; then set -- "$$@" -netdev stream,id=n$$i,server=$$listen,addr.type=unix,addr.path=$$tmp/n$$i \
			-device $$nic,netdev=n$$i,mac=52:54:00:21:00:0$$((i+1)); fi; \
	done; \
	if test -n "$(CM5_ARM_DISK)"; then \
		for i in 0 1 2 3 4 5; do \
			volume="$$tmp/worker-$$i.raw"; truncate -s 16M "$$volume"; \
			mke2fs -q -t ext4 -b 4096 -O ^has_journal -E lazy_itable_init=0 "$$volume"; \
			d="/worker-$$i"; { echo "mkdir $$d"; echo "set_inode_field $$d mode 040700"; \
				for f in local.der received.der; do echo "write old.der $$d/$$f"; \
					echo "set_inode_field $$d/$$f mode 0100600"; echo "set_inode_field $$d/$$f uid 0"; done; \
				echo "set_inode_field $$d uid 0"; } | debugfs -w -f - "$$volume"; \
		done; \
	fi; \
	if test -n "$(CM5_COLD)"; then \
		selector=new; truncate -s 32M "$$tmp/job.raw"; \
		mke2fs -q -t ext4 -b 4096 -E lazy_itable_init=0 "$$tmp/job.raw"; \
		for i in 0 1 2 3 4 5 6; do mv "$$i.cpio" "$$i.base"; done; \
	fi; \
	launch_pool() { \
	if test -n "$(CM5_ARM_DISK)"; then \
		(cd "$$b"; sha256sum [0-5]/agentos.img) >"$$dir/inputs.sha256"; \
		sha256sum 6.cpio old.der new.der final.der >>"$$dir/inputs.sha256"; \
	fi; \
	epoch=$$(date +%s); : >"$$dir/6.log"; \
	if test -n "$(CM5_DIRECT_MIXED)"; then printf "%s\n" "$$epoch" >"$$dir/launch.epoch"; fi; \
	if test -n "$(strip $(CM5_QEMU_CPUS))"; then \
		slot=0; for mask in $(CM5_QEMU_CPUS); do \
			taskset -c "$$mask" true; echo "$$mask" >"$$tmp/cpus-$$slot"; slot=$$((slot+1)); \
		done; \
	fi; \
	for i in $(if $(CM5_SIX),2 0 1 3 4 5 6,$(if $(CM5_SEL4),2 6 0 1 3 4 5,6 0 1 2 3 4 5)); do \
		pin=""; if test -f "$$tmp/cpus-$$i"; then \
			pin="taskset -c $$(cat "$$tmp/cpus-$$i")"; echo "CM5 QEMU $$i $$pin"; \
		fi; \
		emu=qemu-system-aarch64; machine=virt,gic-version=3; cpu=cortex-a76; console=ttyAMA0; k=$$kernel; card=virtio-net-device; \
		if is_vmm "$$i"; then \
			disk="file=$(CM5_ARM_MEDIA),if=none,readonly=on,format=raw,id=blk"; \
			if test -n "$(CM5_ARM_DISK)"; then disk="file=$$tmp/worker-$$i.raw,if=none,format=raw,id=blk"; fi; \
			$$pin qemu-system-aarch64 -accel tcg -machine virt,virtualization=on,highmem=off,secure=off -cpu cortex-a57 -m 2G -smp 1 -display none -monitor none -serial stdio -global virtio-mmio.force-legacy=off \
				-chardev socket,id=cc,path=$$tmp/cc$$i,server=on,wait=off -device virtio-serial-device,bus=virtio-mmio-bus.2,id=vser0 -device virtserialport,bus=vser0.0,chardev=cc,name=cc.0,nr=1 \
				-device loader,file=$$b/$$i/loader.elf,cpu-num=0 -device loader,file=$$b/$$i/agentos.img,addr=0x48000000 \
				-netdev stream,id=w,server=on,addr.type=unix,addr.path=$$tmp/n$$i -device virtio-net-device,netdev=w,bus=virtio-mmio-bus.16,mac=02:00:00:00:00:03,ctrl_vq=off,mq=off \
				-drive "$$disk" -device virtio-blk-device,drive=blk,bus=virtio-mmio-bus.8 >"$$dir/sel4$(if $(CM5_SIX),-$$i).log" 2>&1 & \
			selpid=$$!; jobs="$$jobs $$selpid"; echo "$$i" >"$$tmp/slot-$$selpid"; ticks=0; \
			if test -n "$(CM5_SIX)"; then continue; fi; \
			until grep -Fq 'guest_vmm|INFO: starting guest at' "$$dir/sel4$(if $(CM5_SIX),-$$i).log"; do \
				ticks=$$((ticks+1)); test $$ticks -lt 600; kill -0 "$$selpid"; sleep .1; \
			done; \
			if test -n "$(CM5_ARM_FIELD)"; then \
				ticks=0; until grep -Fq 'VMM output delivered to frontend queue' "$$dir/sel4$(if $(CM5_SIX),-$$i).log"; do \
					ticks=$$((ticks+1)); test $$ticks -lt 600; kill -0 "$$selpid"; sleep .1; \
				done; \
			fi; continue; \
		fi; \
		if test -n "$(CM5_SIX)"; then \
			if test "$(CM5_WORKER_SPLIT)" = 1; then \
				ticks=0; for slot in 0 1 2 3 4 5; do \
					until grep -Fq 'guest_vmm|INFO: starting guest at' "$$dir/sel4-$$slot.log"; do \
						ticks=$$((ticks+1)); test $$ticks -lt 600 || { echo "worker $$slot missed guest entry" >&2; exit 1; }; \
						sleep .1; \
					done; \
				done; \
				printf 'CM5 guest entry before coordinator, polls=%s\n' "$$ticks"; \
			fi; \
			for slot in 0 1 2 3 4 5; do \
				ticks=0; until test -S "$$tmp/n$$slot"; do \
					ticks=$$((ticks+1)); test $$ticks -lt 900; sleep .1; \
				done; \
			done; \
		fi; \
		if test -n "$(CM5_MIXED)"; then case $$i in 1|3|5|6) \
			emu=qemu-system-x86_64; machine=q35; cpu=max; console=ttyS0; k=$$xkernel; card=virtio-net-pci;; esac; fi; \
		if test $$i != 6; then set -- -netdev stream,id=w,server=off,addr.type=unix,addr.path=$$tmp/n$$i \
			-device $$card,netdev=w,mac=52:54:00:22:00:0$$((i+1)); fi; \
		capture="$$dir/$$i.log"; extra=; accel=tcg; detail=quiet; if test -n "$(CM5_DIRECT_MIXED)" && test "$$console" = ttyS0; then \
			capture="$$dir/$$i.kernel"; extra=" cm5_slot=$$i"; set -- -serial "file:$$dir/$$i.log" "$$@"; \
			if test "$(CM5_X86_TCG)" = single; then accel=tcg,thread=single; fi; \
			if test "$(CM5_X86_ACCEL)" = kvm; then accel=kvm; cpu=host,vmx=off,svm=off; fi; \
			detail="earlycon=uart8250,io,0x3f8,115200n8 loglevel=7$(if $(filter periodic,$(CM5_X86_TICKS)), nohz=off)"; \
		fi; \
		if test -n "$(CM5_COLD)"; then \
			echo "$$phase" >round; \
			if test $$i = 6; then \
				echo "$$selector" >round; \
				set -- "$$@" -drive "file=$$tmp/job.raw,format=raw,if=none,id=job" -device virtio-blk-pci,drive=job; \
			fi; \
			if test "$$phase" = bad; then touch damaged; printf "round\ndamaged\n"; else echo round; fi | cpio --quiet -o -H newc --owner=0:0 >round.cpio; \
			cat "$$i.base" round.cpio >"$$i.cpio"; \
			sha256sum "$$i.base" "$$i.cpio" >>"$$dir/inputs.sha256"; \
		fi; \
		if test -n "$(CM5_DIRECT_MIXED)"; then echo "CM5 emulator $$i $$emu -accel $$accel"; fi; \
		set -- "$$emu" -machine "$$machine" -cpu "$$cpu" -accel "$$accel" \
			-smp 4 -m $(if $(CM5_ARM_FIELD),1024M,512M) -nodefaults -display none -serial stdio -no-reboot -kernel "$$k" -initrd "$$i.cpio" \
			-append "console=$$console rdinit=/init panic=-1 $$detail softlockup_all_cpu_backtrace=1 cm5_epoch=$$epoch$$extra" "$$@"; \
		if test "$(CM5_BOOT_WATCH)" = 1 && test -n "$(CM5_DIRECT_MIXED)" && test "$$console" = ttyS0; then \
			set -- "$$dir/watch" "$$i" "$$dir/$$i.sched" --fixture "$$dir/$$i.log" "$$dir/$$i.user.sched" "$$@" -name debug-threads=on; \
		fi; \
		if test -n "$(CM5_CRASH)" && test "$$phase" = first && test $$i = 6; then set -- "$$dir/cut-vm" "$$dir" $(if $(CM5_FIELD_RECOVERY),2/3,5/3) "$$@"; fi; \
		limit=$(if $(CM5_SIX),210,120); if test -n "$(CM5_CRASH)" && test "$$phase" = first && test $$i != 6; then limit=180; fi; \
		$(if $(CM5_CRASH)$(CM5_FIELD_RECOVERY),"$(abspath $(CM5_ARM_OUT))/reap-vm") timeout -k 5 "$$limit" $$pin "$$@" >"$$capture" 2>&1 & \
		pid=$$!; jobs="$$jobs $$pid"; \
		if test $$i = 6; then \
			ticks=0; while ! grep -q '$(if $(CM5_DIRECT_MIXED),^CM5_LINKS_LISTENING,"port":5306)' "$$dir/6.log"; do \
				ticks=$$((ticks+1)); test $$ticks -lt 600; kill -0 "$$pid" || exit 1; sleep .1; \
			done; \
			if test -n "$(and $(CM5_MIXED),$(CM5_SEL4),$(CM5_ARM_FIELD))"; then \
				ticks=0; until grep -q '^joined 2 after map 0' "$$dir/6.log"; do \
					if grep -q '^CM5_EXIT ' "$$dir/6.log" || grep -Fq 'guest_vmm|INFO: Stopped guest' "$$dir/sel4$(if $(CM5_SIX),-$$i).log"; then break 2; fi; \
					ticks=$$((ticks+1)); test $$ticks -lt 350; kill -0 "$$pid" "$$selpid"; sleep .1; \
				done; \
			fi; \
		fi; \
	done; \
	if test -n "$(CM5_SEL4)"; then test -n "$$selpid"; fi; \
	set -- $$jobs; while test "$$#" -gt 0; do \
		pid=$$1; shift; \
		if test -f "$$tmp/slot-$$pid"; then \
			i=$$(cat "$$tmp/slot-$$pid"); \
			marker='guest_vmm|INFO: Stopped guest'; source="$$dir/sel4$(if $(CM5_SIX),-$$i).log"; \
			if test -n "$(CM5_BOARD_LOSS)" && test "$$i" = 2; then \
				source="$$dir/6.log"; marker='CM5_PENDING 2 5 2732 2752 23'; \
				cut='cut slot 2 map 5 offset 2732 after 2732 of 5464 bytes'; \
				if test -n "$(CM5_ARM_FIELD)"; then \
					marker='CM5_PENDING 2 2 16384 16404 23'; \
					cut='cut slot 2 map 2 offset 16384 after 16384 of 32768 bytes'; \
				fi; \
			fi; \
			ticks=0; until grep -Fq "$$marker" "$$source"; do \
				ticks=$$((ticks+1)); if test $$ticks -ge $(if $(CM5_SIX),1500,900) || { test "$$phase" != cold && test -z "$(filter six-damage six-no-icd six-revoked six-withdraw six-publish-deny six-stale,$(CM5_ARM_CASE))" && grep -Eq '^CM5_EXIT [1-9]' "$$dir/6.log"; }; then break; fi; \
				kill -0 "$$pid"; sleep .1; \
			done; \
			timeout 10 "$(CURDIR)/_build/tools/agentctl/agentctl" --socket "$$tmp/cc$$i" log-stream 0 0 >"$$dir/console$(if $(CM5_SIX),-$$i).json"; \
			jq -er .data_hex "$$dir/console$(if $(CM5_SIX),-$$i).json" | xxd -r -p >"$$dir/$$i.log"; \
			test $$ticks -lt $(if $(CM5_SIX),1500,900); grep -Fq "$$marker" "$$source"; \
			if test -n "$(CM5_BOARD_LOSS)" && test "$$i" = 2; then \
				grep -q "^$$cut" "$$dir/2.log"; \
				grep -q '^CM5_WAIT_BOARD_LOSS' "$$dir/2.log"; \
				kill -KILL "$$pid"; rc=0; wait "$$pid" || rc=$$?; jobs="$$*"; \
				printf '{"slot":2,"signal":"SIGKILL","status":%s}\n' "$$rc" >"$$dir/cut.json"; \
				test "$$rc" = 137; ! grep -Fq 'guest_vmm|INFO: Stopped guest' "$$dir/sel4$(if $(CM5_SIX),-$$i).log" || exit 1; \
			else kill "$$pid"; wait "$$pid" || :; jobs="$$*"; fi; \
			for marker in 'guest_vmm|INFO: starting guest at' '[rt] pd started ok' 'emulated virtio-net: attached to net_virt' \
				'guest DRIVER_OK virq 50 MAC 02:00:00:00:00:03' 'HOST_TX: QEMU bus.16 completion observed' \
				'frame(s) from net_virt' 'VMM output delivered to frontend queue'; do \
				grep -Fq "$$marker" "$$dir/sel4$(if $(CM5_SIX),-$$i).log"; \
			done; \
		else jobs="$$*"; wait "$$pid"; fi; \
	done; \
	}; \
	if test -n "$(CM5_DIRECT_MIXED)"; then \
		for i in 0 1 2 3 4 5 6; do : >"$$dir/$$i.log"; done; \
		: >"$$dir/startup.jsonl"; startup_pending=1; \
		for i in 1 3 5 6; do : >"$$dir/$$i.kernel"; done; \
	fi; \
	phase=first; launch_pool "$$@"; \
	if test "$$startup_pending" = 1; then startup_pending=0; startup_report; fi; \
	if test -n "$(CM5_COLD)"; then \
		first=$$dir; \
		selector=$$(grep '^{"checkpoint_job":' "$$first/6.log" | jq -er .checkpoint_job); \
		test "$${#selector}" = 64; echo "$$selector" | grep -Ex '[0-9a-f]{64}'; \
		if test -n "$(CM5_CRASH)"; then \
			mv "$$tmp/job.raw" "$$tmp/lost.raw"; \
			sha256sum lost.raw >"$$dir/lost.sha256"; \
			gzip -nc lost.raw >"$$dir/lost.raw.gz"; \
			LC_ALL=C dumpe2fs -h lost.raw >"$$dir/before.ext4"; \
			grep -Eq '^Filesystem features:.* needs_recovery( |$$)' "$$dir/before.ext4"; \
			cp --reflink=never lost.raw job.raw; cmp lost.raw job.raw; \
			LC_ALL=C e2fsck -p -E journal_only job.raw >"$$dir/journal.log" 2>&1; \
			LC_ALL=C e2fsck -fn job.raw >"$$dir/inspect.log" 2>&1; \
			grep -Ev '^(e2fsck |Pass [1-5]: |Free (blocks|inodes) count wrong |Fix\? no$$|$$|job.raw: )' "$$dir/inspect.log" >"$$tmp/other" || test $$? = 1; \
			test ! -s "$$tmp/other"; \
			if grep -q 'Fix? no' "$$dir/inspect.log"; then \
				rc=0; LC_ALL=C e2fsck -fp job.raw >"$$dir/counters.log" 2>&1 || rc=$$?; test "$$rc" = 1; \
			fi; \
			LC_ALL=C e2fsck -fp job.raw >"$$dir/recheck.log" 2>&1; \
			LC_ALL=C dumpe2fs -h job.raw >"$$dir/after.ext4"; \
			! grep -q needs_recovery "$$dir/after.ext4" || exit 1; \
			sha256sum -c "$$dir/lost.sha256"; \
		fi; \
		readback() { \
			e2fsck -fn "$$tmp/job.raw"; sha256sum "$$tmp/job.raw" | cut -d' ' -f1 >"$$dir/disk.sha256"; \
			mkdir -p "$$tmp/$$phase/job"; \
			debugfs -R "ls -p /job" "$$tmp/job.raw" >"$$tmp/list"; \
			cut -d/ -f6 "$$tmp/list" | grep -Ex 'members\.job\.v1|map-[1-6]-offset-[0-9]+\.tile' >"$$tmp/names"; \
			while read -r record; do echo "dump /job/$$record $$record"; done <"$$tmp/names" >"$$tmp/dump"; \
			(cd "$$tmp/$$phase/job"; debugfs -f "$$tmp/dump" "$$tmp/job.raw" >"$$tmp/read.log"); \
			(cd "$$tmp/$$phase/job"; sha256sum members.job.v1 map-*.tile) >"$$dir/records.sha256"; \
			test "$$(wc -l <"$$dir/records.sha256")" = "$$1"; \
		}; readback $(if $(CM5_FIELD_RECOVERY),28,100); \
		if test -n "$(CM5_FIELD_RECOVERY)"; then \
			mv job.raw intact.raw; cp --reflink=never intact.raw job.raw; \
			ls first/job/map-2-offset-*.tile | sort -V >tiles; test "$$(wc -l <tiles)" = 3; \
			victim=$$(basename "$$(head -1 tiles)"); \
			block=$$(debugfs -R "bmap /job/$$victim 0" job.raw); \
			test "$$block" -gt 0 && test "$$block" -lt 8192 || exit 1; \
			printf '\377' | dd of=job.raw bs=1 seek=$$((4096*block+32)) conv=notrunc status=none; \
			printf '\377' | dd of="first/job/$$victim" bs=1 seek=32 conv=notrunc status=none; \
			dir="$$first/bad"; mkdir "$$dir"; cp "$$first/check-startup" "$$dir/"; \
			if test "$(CM5_BOOT_WATCH)" = 1; then cp "$$first/watch" "$$dir/"; fi; \
			phase=bad; startup_pending=1; launch_pool "$$@"; startup_pending=0; startup_report; \
			readback 28; (cd first/job; sha256sum --quiet -c "$$dir/records.sha256"); \
			mv job.raw refused.raw; cp --reflink=never intact.raw job.raw; \
			test "$$(sha256sum job.raw | cut -d' ' -f1)" = "$$(cat "$$first/disk.sha256")"; \
		fi; \
		dir="$$first/cold"; mkdir "$$dir"; cp "$$first/check-startup" "$$dir/"; \
		if test "$(CM5_BOOT_WATCH)" = 1; then cp "$$first/watch" "$$dir/"; fi; \
		phase=cold; startup_pending=1; launch_pool "$$@"; startup_pending=0; startup_report; \
		if test -n "$(CM5_FIELD_RECOVERY)"; then \
			readback 49; (cd "$$tmp/cold/job"; sha256sum --quiet -c "$$first/records.sha256"); \
			cd "$$first"; ./check-field-recovery $(if $(CM5_FIELD_RETRY),retry,$(if $(CM5_CRASH),crash)); \
			if test -n "$(CM5_FIELD_RETRY)"; then \
				./check-field-recovery pixels "$$tmp/cold/job" >pixels.log; cat pixels.log; \
				offset=$$(awk '/^CM5_FIELD retry / {print $$5}' cold/6.log); \
				cp -r "$$tmp/cold/job" "$$tmp/challenge"; \
				printf '\377' | dd of="$$tmp/challenge/map-2-offset-$$offset.tile" bs=1 seek=32 conv=notrunc status=none; \
				rc=0; ./check-field-recovery pixels "$$tmp/challenge" >challenge.log 2>&1 || rc=$$?; \
				test "$$rc" = 101; grep -F "map 2 pixel $$offset got 255 expected " challenge.log; \
				(cd "$$tmp/cold/job"; sha256sum --quiet -c "$$first/cold/records.sha256"); \
			fi; \
			printf '{"scenario":"$(CM5_ARM_CASE)","boots":21,"restored":27,"fresh":21,"passed":true}\n' | tee result.json; exit 0; \
		fi; \
		readback 145; (cd "$$tmp/cold/job"; sha256sum --quiet -c "$$first/records.sha256"); \
		cd "$$first"; ./check-resume $(if $(CM5_CRASH),crash,cold); \
		printf '{"scenario":"$(CM5_ARM_CASE)","boots":14,"restored":99,"fresh":45,"passed":true}\n' | tee result.json; exit 0; \
	fi; \
	if test -n "$(CM5_ARM_DISK)"; then \
		verify_volumes() { \
			for i in 0 1 2 3 4 5; do \
				volume="$$tmp/worker-$$i.raw"; e2fsck -fn "$$volume"; \
				for f in local received; do \
					expected=old.der; if test "$$f" = received; then expected=final.der; fi; \
					debugfs -R "cat /worker-$$i/$$f.der" "$$volume" >readback; cmp readback "$$expected"; \
					printf '%s %s ' "$$i" "$$f" >>"$$dir/volumes"; sha256sum readback | cut -d' ' -f1 >>"$$dir/volumes"; \
				done; \
			done; \
		}; \
		verify_volumes; first=$$dir; dir="$$first/cold"; mkdir "$$dir"; \
		phase=cold; launch_pool "$$@"; verify_volumes; \
		mv recovery.cpio 6.cpio; dir="$$first/recovery"; mkdir "$$dir"; \
		phase=recovery; launch_pool "$$@"; verify_volumes; dir=$$first; \
		CM5_DISK_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" test-cm5-disk-receipts; \
		printf '%s\n' '$(CM5_DISK_RESULT)' | tee "$$dir/result.json"; exit 0; \
	fi; \
	if test "$(CM5_ARM_CASE)" = six-stale; then \
		CM5_STALE_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" test-cm5-six-stale; \
		printf '{"scenario":"six-stale","boots":7,"admitted":6,"maps":0,"passed":true}\n' | tee "$$dir/result.json"; exit 0; \
	fi; \
	if test "$(CM5_ARM_CASE)" = six-publish-deny; then \
		CM5_PUBLISH_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" test-cm5-six-publish-deny; \
		printf '{"scenario":"six-publish-deny","boots":7,"admitted":6,"maps":1,"passed":true}\n' | tee "$$dir/result.json"; exit 0; \
	fi; \
	if test "$(CM5_ARM_CASE)" = six-withdraw; then \
		CM5_WITHDRAW_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" test-cm5-six-withdraw; \
		printf '{"scenario":"six-withdraw","boots":7,"admitted":6,"maps":0,"passed":true}\n' | tee "$$dir/result.json"; exit 0; \
	fi; \
	if test "$(CM5_ARM_CASE)" = six-no-icd; then \
		CM5_ICD_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" record-cm5-six-icd; exit 0; \
	fi; \
	if test "$(CM5_ARM_CASE)" = six-damage; then \
		CM5_DAMAGE_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" record-cm5-six-damage; exit 0; \
	fi; \
	if test -n "$(filter six-deny six-revoked,$(CM5_ARM_CASE))"; then \
		CM5_DENIED_CAPTURE="$$dir" $(MAKE) -C "$(CURDIR)" test-cm5-six-deny-receipts; \
		printf '{"scenario":"$(CM5_ARM_CASE)","boots":7,"admitted":5,"maps":0,"passed":true}\n' | tee "$$dir/result.json"; exit 0; \
	fi; \
	cd "$$dir"; for i in 0 1 2 3 4 5 6; do \
		grep -q "^CM5_BOOT $$i " "$$i.log"; \
		if test -n "$(CM5_SIX)$(CM5_DIRECT_MIXED)"; then test "$$(grep -c '^CM5_LINKS_READY' "$$i.log")" = 1; fi; \
		if test -n "$(CM5_BOARD_LOSS)" && test "$$i" = 2; then \
			if grep -q '^CM5_EXIT' 2.log; then exit 1; fi; \
		else grep -Eq '^CM5_EXIT 0[[:space:]]*$$' "$$i.log"; fi; \
		if is_vmm "$$i"; then grep -q '^CM5_ARCH aarch64' "$$i.log"; grep -Fq "CM5_LINK eth0 10.90.$$((i+1)).2" "$$i.log"; continue; fi; \
		if test -n "$(CM5_DIRECT_MIXED)"; then case $$i in 1|3|5|6) continue;; esac; fi; \
		if grep -Eq 'Kernel panic|BUG: soft lockup|Oops:' "$$i.log" || \
		   test "$$(grep -c '^CM5_EXIT ' "$$i.log")" != 1 || \
		   ! sed -n '/^CM5_EXIT 0/,$$p' "$$i.log" | grep -Eq '^\[[ 0-9.]+\] reboot: Power down[[:space:]]*$$'; then \
			echo "unclean Linux shutdown in slot $$i" >&2; exit 1; \
		fi; \
	done; \
	test "$$(grep -h '^CM5_BOOT ' [0-6].log | cut -d' ' -f3 | sort -u | wc -l)" = 7; \
	grep -q '^CM5_ATTEMPT wrong-slot' 0.log; test "$$(grep -c '^reject identity' 6.log)" = 1; \
	test "$$(grep -c '^joined ' 6.log)" = $(if $(CM5_REJOIN),7,$(if $(CM5_RESUME),12,6)); \
	if test "$(CM5_ARM_CASE)" = capacity; then \
		for i in 0 1 2 3 4 5; do \
			test "$$(grep -c '^compute rejected assign_cpus(masks, assignment, 0)' "$$i.log")" = 1; \
			grep -q '^CM5_ATTEMPT restricted-cpu' "$$i.log"; \
			grep -q "^joined $$i after map 0" 6.log; \
		done; \
		grep -Fq '"backend":"v3dv","maps":6,"status":0' 6.log; \
	fi; \
	expected=1; if test -n "$(CM5_MIXED)"; then \
		for i in 1 3 5 6; do grep -q "^CM5_ARCH x86_64" "$$i.log"; done; \
		for i in 0 2 4; do grep -q "^CM5_ARCH aarch64" "$$i.log"; done; \
		grep -q "^CM5_ATTEMPT wrong-binary" 0.log; test "$$(grep -c "^reject binary" 6.log)" = $(if $(CM5_REJOIN),2,1); expected=$(if $(CM5_REJOIN),3,2); \
	fi; \
	if test -n "$(CM5_ARM_FIELD)"; then \
		./check-dispatch $(if $(CM5_MIXED),mixed,arm) $(CM5_DISPATCH_CASE) timed; \
		grep -h "^CM5_DISPATCH " [0-5].log | tr -d "\r" >dispatch.log; \
		for i in $$(seq 0 23); do \
			test "$$(grep -cx "CM5_DISPATCH 2 $$((i*8192)) 8192 0" dispatch.log)" = 1; \
		done; \
		test "$$(wc -l <dispatch.log)" = "$(if $(filter 0,$(CM5_DISPATCH_CASE)),24,25)"; \
		grep -q '^CM5_ATTEMPT wrong-program' 0.log; test "$$(grep -c '^reject profile' 6.log)" = 1; \
		expected=$$((expected+1)); full=2; \
		for stage in cpu compute; do \
			grep -Fq '"stage":"'"$$stage"'","pixels":196608,"capped":44979,"errors":0,"verified":true' 6.log; \
		done; grep -q '"maps":2,"status":0' 6.log; \
		if test -n "$(CM5_LATE_TILE)"; then \
			full=1; test "$$(grep -c '^discarded late tile' 2.log)" = 1; \
			grep -q '^reaped expired tile after ' 2.log; \
			! grep -Eq '^(lost |discarded )' 6.log || exit 1; \
		elif test -n "$(CM5_BOARD_LOSS)"; then \
			full=1; grep -q '^CM5_DISPATCH 2 16384 8192 0' 2.log; \
			grep -q '^CM5_DISPATCH 2 16384 8192 1' 0.log; \
			test "$$(grep -h '^CM5_RETRY ' [0-5].log | wc -l)" = 1; \
			grep -q '^CM5_RETRY 0 2 16384 8192' 0.log; \
			grep -q '^lost 2 map 2 offset 16384' 6.log; \
			grep -q '^discarded 16404 partial bytes at 23 completed tiles' 6.log; \
			grep -Eq '"map":2,"tiles":24,"retries":1,"completed":\[([1-9][0-9]*,){2}0(,[1-9][0-9]*){3}\]' 6.log; \
		elif test -n "$(CM5_ARM_LOSS)"; then \
			grep -qx "CM5_DISPATCH 2 8192 8192 1" dispatch.log; \
			if test -n "$(CM5_MIXED)"; then \
				grep -q "^CM5_DISPATCH 2 8192 8192 0" 1.log; \
				grep -q "^CM5_DISPATCH 2 8192 8192 1" 0.log; \
			fi; \
			full=1; grep -q '^cut slot 1 map 2 offset 8192 after 16384 of 32768 bytes' 1.log; \
			grep -q '^lost 1 map 2 offset 8192' 6.log; \
			grep -q '^discarded 16404 partial bytes at 23 completed tiles' 6.log; \
			grep -Eq '"map":2,"tiles":24,"retries":1,"completed":\[[1-9][0-9]*,0(,[1-9][0-9]*){4}\]' 6.log; \
		fi; \
	else \
		full=6; \
		if test -n "$(CM5_BOARD_LOSS)"; then \
			full=4; grep -q '^lost 2 map 5 offset 2732' 6.log; \
			grep -q '^discarded 2752 partial bytes at 23 completed tiles' 6.log; \
			test "$$(grep -h '^CM5_RETRY ' [0-5].log | wc -l)" = 1; \
			grep -q '^CM5_RETRY 0 5 2732 1366' 0.log; \
			for pair in 5:1 6:0; do \
				grep -Eq '"map":'$${pair%:*}',"tiles":24,"retries":'$${pair#*:}',"completed":\[([1-9][0-9]*,){2}0(,[1-9][0-9]*){3}\]' 6.log; \
			done; \
		fi; \
		if test -n "$(CM5_ARM_LOSS)"; then \
			full=4; grep -q '^cut slot 1 map 5 offset 1366 after 2732 of 5464 bytes' 1.log; \
			grep -q '^lost 1 map 5 offset 1366' 6.log; \
			grep -q '^discarded 2752 partial bytes at 23 completed tiles' 6.log; \
			for pair in 5:1 $(if $(CM5_REJOIN),,6:0); do \
				grep -Eq '"map":'$${pair%:*}',"tiles":24,"retries":'$${pair#*:}',"completed":\[[1-9][0-9]*,0(,[1-9][0-9]*){4}\]' 6.log; \
			done; \
		fi; \
		grep -q '"step":6,"points":32771,"sum":4031247,"verified":true' 6.log; \
		test "$$(grep -c '"points":32771,.*"verified":true' 6.log)" = $(if $(CM5_RESUME),10,6); grep -q '"maps":6,"status":0' 6.log; \
	fi; \
	if test -n "$(CM5_REJOIN)"; then \
		full=5; \
		grep -q '^joined 1 after map 0' 6.log; \
		grep -Eq '^\{"map":6,"tiles":24,"retries":0,"completed":\[([1-9][0-9]*,){5}[1-9][0-9]*\]' 6.log; \
		sed -n '/^{"map":5,/,/^{"map":6,/p' 6.log | tr -d '\r' | grep -E '^(reject |joined )' >rejoin.log; \
		printf '%s\n' 'reject binary' 'joined 1 after map 5' | cmp - rejoin.log; \
		grep '^CM5_REJOIN ' 1.log | tr -d '\r' | sed -E \
			-e 's/^CM5_REJOIN overlap [1-9][0-9]* [1-9][0-9]*$$/CM5_REJOIN overlap/' \
			-e 's/^CM5_REJOIN old-suffix 2732 local-write (-1|0|2732)$$/CM5_REJOIN old-suffix/' >overlap.log; \
		printf 'CM5_REJOIN %s\n' 'wrong-binary rejected' 'dispatch 6 1366 0' overlap old-suffix retired finished | cmp - overlap.log; \
	fi; \
	if test -n "$(CM5_SILENT)"; then \
		key="$(if $(CM5_ARM_FIELD),2 8192,5 1366)"; \
		grep -Eq "^CM5_READ_TIMEOUT 1 $$key [0-9]+ ms[[:space:]]*$$" 6.log; \
		grep -Eq "^CM5_SILENT_EOF 1 $$key [0-9]+ ms[[:space:]]*$$" 1.log; \
	elif test -n "$(CM5_ARM_LOSS)"; then grep -q '^CM5_POWER_OFF partial' 1.log; fi; \
	test "$$(grep -c "^reject " 6.log)" = "$$expected"; \
	if test -n "$(CM5_RESUME)"; then ./check-resume; else test "$$(grep -Ec '"tiles":24,"retries":0,"completed":\[([1-9][0-9]*,){5}[1-9][0-9]*\]' 6.log)" = "$$full"; fi; \
	printf '{"scenario":"arm-$(CM5_ARM_APP)-$(CM5_ARM_CASE)","boots":7,"workers":6,"passed":true}\n' | tee result.json

# Six private one-vCPU seL4 boards. The Linux TLS gateways cannot run tiles.
CM5_NATIVE_OUT = $(abspath $(CM5_LAB)/$(if $(CM5_AUTH),native-auth,$(if $(CM5_ETHERNET),native-ethernet,native-pool)))
.PHONY: test-cm5-link-ranges
test-host: test-cm5-link-ranges
test-cm5-link-ranges:
	@mkdir -p "$(BUILD_TMP_DIR)"
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -UNDEBUG -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_link_ranges.c -o "$(BUILD_TMP_DIR)/test-link-ranges"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-link-ranges"
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -UNDEBUG -idirafter kernel/agentos-root-task/include -idirafter platform/include \
		tools/cm5-pool/test_tile_reply.c -o "$(BUILD_TMP_DIR)/test-tile-reply"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-tile-reply"
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -UNDEBUG -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_uart.c -o "$(BUILD_TMP_DIR)/test-uart"
	timeout -k 2 15 "$(BUILD_TMP_DIR)/test-uart"

# Apply each child fault only in a private copy. Take tracked working
# files (including initialized submodules), not stale objects or just HEAD.
cm5_private_tree = set -eu; umask 077; mkdir -p "$(CM5_LAB)"; \
	out=$$(mktemp -d "$(abspath $(CM5_LAB))/tile-reply.XXXXXXXX"); \
	echo "CM5 reply evidence $$out"; \
	work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE; \
	git clone --quiet --shared --no-checkout . "$$work/src"; \
	git ls-files -z --recurse-submodules >"$$work/files"; \
	tar -cf "$$work/tree" --no-recursion --null -T "$$work/files"; \
	tar -xf "$$work/tree" -C "$$work/src"; cd "$$work/src"; git read-tree HEAD

.PHONY: qualification-cm5-uart-retry
qualification-cm5-uart-retry:
	@$(cm5_private_tree); \
	timeout -k 15 300 $(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=13 BUILD_DIR="$$out/control"; \
	git apply docs/qualification/dec28/cm5-uart/uart.patch; \
	timeout -k 15 300 $(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=13 BUILD_DIR="$$out/fault"; \
	timeout -k 15 780 $(MAKE) test-cm5-native-pool CM5_LAB="$$out" \
		CM5_NATIVE_BOARD="$$out/control" CM5_WRONG_BOARD="$$out/fault" cm5_native_modes="wrong normal loss"

.PHONY: qualification-cm5-tile-retry qualification-cm5-tile-reply qualification-cm5-tile-timeout
qualification-cm5-tile-retry: private override cm5_fault_patch := cm5-tile-reply/child.patch
qualification-cm5-tile-retry: private override cm5_fault_case := child
qualification-cm5-tile-timeout: private override cm5_fault_patch := cm5-child-deadline/silent.patch
qualification-cm5-tile-timeout: private override cm5_fault_case := stalled
.PHONY: qualification-cm5-tile-startup
qualification-cm5-tile-startup: private override cm5_fault_patch := cm5-budget-refusal/startup.patch
qualification-cm5-tile-startup: private override cm5_fault_case := startup
.PHONY: qualification-cm5-tile-excess
qualification-cm5-tile-excess: private override cm5_fault_patch := cm5-budget-refusal/excess.patch
qualification-cm5-tile-excess: private override cm5_fault_case := excess
cm5_response_faults := early address pattern0 pattern1 stale
cm5_response_tests := $(addprefix qualification-cm5-tile-,$(cm5_response_faults))
.PHONY: qualification-cm5-tile-responses $(cm5_response_tests)
qualification-cm5-tile-responses: $(cm5_response_tests)
$(cm5_response_tests): private override cm5_fault_case = $(patsubst qualification-cm5-tile-%,%,$@)
$(cm5_response_tests): private override cm5_fault_patch = cm5-response-revoke/$(cm5_fault_case).patch
qualification-cm5-tile-retry qualification-cm5-tile-timeout qualification-cm5-tile-excess qualification-cm5-tile-startup $(cm5_response_tests): test-cm5-link-ranges
	@$(cm5_private_tree); \
	timeout -k 15 300 $(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_AUTH=1 BUILD_DIR="$$out/control"; \
	git apply docs/qualification/dec28/$(cm5_fault_patch); \
	timeout -k 15 300 $(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_AUTH=1 BUILD_DIR="$$out/fault"; \
	timeout -k 15 520 $(MAKE) test-cm5-native-pool CM5_LAB="$$out" CM5_AUTH=1 CM5_ETHERNET=1 \
		CM5_NATIVE_BOARD="$$out/control" CM5_CHILD_BOARD="$$out/fault" cm5_native_modes="normal $(cm5_fault_case)"

qualification-cm5-tile-reply: test-cm5-link-ranges test-cm5-buffer-ranges
	@$(cm5_private_tree); \
	probes=docs/qualification/dec29/cm5-native-publication; \
	for mode in overlap value padding last control; do \
		case $$mode in \
			overlap|last) patch="$$probes/$$mode.patch";; \
			*) patch="docs/qualification/dec28/cm5-tile-reply/$$mode.patch";; \
		esac; \
		case $$mode in value|padding|last) git apply "$$probes/observer.patch";; esac; \
		if test "$$mode" != control; then git apply "$$patch"; fi; \
		log="$$out/$$mode.log"; serial="$$out/$$mode.serial"; rc=0; \
		timeout -k 15 600 $(MAKE) GUEST_OS=none qualification-cm5-native >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$out/$$mode.rc"; \
		cp "$$(sed -n 's/^.*QEMU stderr: \(.*\)\.qemu\.stderr$$/\1.log/p' "$$log")" "$$serial"; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$out/$$mode.sha256"; \
		if test "$$mode" = control; then \
			test "$$rc" = 0; grep -Fxq '[child-spawn-parent] native 4 denied 96 tiles verified' "$$serial"; \
			test "$$(grep -c 'native-stencil ' "$$serial")" = 6; \
		else \
			test "$$rc" = 2; steps=0; \
			if test "$$mode" = overlap; then \
				error='native map shape'; grep -Fq 'peer 004 status ok' "$$serial"; \
				! grep -Fq 'peer 005 ' "$$serial" || exit 1; \
			else \
				error='tile payload'; \
				if test "$$mode" = last; then steps=5; grep -Fq 'peer 100 status ok' "$$serial"; \
				else grep -Fq 'peer 020 status ok' "$$serial"; ! grep -Fq 'peer 021 ' "$$serial" || exit 1; fi; \
				test "$$(grep -Fxc '[child-spawn-parent] native output intact after teardown' "$$serial")" = 1; \
				git apply -R "$$probes/observer.patch"; \
			fi; \
			test "$$(grep -c 'native-stencil ' "$$serial")" = "$$steps"; \
			test "$$(grep -Fxc "[child-spawn-parent] FAIL $$error" "$$serial")" = 1; \
			! grep -Fq 'native 4 denied' "$$serial" || exit 1; \
			grep -Fq "FAIL [board=qemu_virt_aarch64]: [child-spawn-parent] FAIL $$error" "$$log"; \
			git apply -R "$$patch"; \
		fi; \
		printf '{"case":"%s","make_rc":%s,"passed":true}\n' "$$mode" "$$rc" >>"$$out/results.jsonl"; \
	done; \
	test "$$(cut -d' ' -f1 "$$out"/*.sha256 | sort -u | wc -l)" = 5; cat "$$out/results.jsonl"

.PHONY: qualification-cm5-native-services
qualification-cm5-native-services:
	@$(cm5_private_tree); \
	git apply docs/qualification/dec29/cm5-native-publication/services.patch; \
	for mode in services damaged; do \
		if test "$$mode" = damaged; then \
			sed -i '/if (generation) compute(generation);/a\    if (generation == 5) resp[7] ^= 1u;' tests/child-spawn/child_pd.c; \
		fi; \
		log="$$out/$$mode.log"; serial="$$out/$$mode.serial"; rc=0; \
		timeout -k 15 600 $(MAKE) GUEST_OS=none qualification-cm5-native >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$out/$$mode.rc"; \
		cp "$$(sed -n 's/^.*QEMU stderr: \(.*\)\.qemu\.stderr$$/\1.log/p' "$$log")" "$$serial"; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$out/$$mode.sha256"; \
		llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_child.elf >"$$out/$$mode.asm"; \
		if test "$$mode" = services; then \
			test "$$rc" = 0; grep -Fxq '[child-spawn-parent] native 4 denied 96 tiles verified' "$$serial"; \
			test "$$(grep -Fxc '[child-spawn-parent] 300 service invocations denied' "$$serial")" = 1; \
		else \
			test "$$rc" = 2; grep -Fq 'peer 005 status ok' "$$serial"; \
			grep -Fxq '[child-spawn-parent] FAIL service receipt' "$$serial"; \
			! grep -Eq '300 service invocations|native-stencil |peer 006 ' "$$serial" || exit 1; \
		fi; \
		printf '{"case":"%s","make_rc":%s,"passed":true}\n' "$$mode" "$$rc" >>"$$out/results.jsonl"; \
	done; \
	! cmp -s "$$out/services.sha256" "$$out/damaged.sha256" || exit 1; cat "$$out/results.jsonl"

.PHONY: qualification-cm5-native-staging
qualification-cm5-native-staging:
	@$(cm5_private_tree); \
	board=_build/qemu_virt_aarch64; child=tests/child-spawn/child_pd.c; root=kernel/agentos-root-task/src/main.c; \
	cp "$$child" "$$work/orig-child"; cp "$$root" "$$work/orig-root"; \
	for mode in control read write; do \
		if test "$$mode" != control; then \
			if test "$$mode" = read; then address=$$base; wr=0; op="(void)*(volatile uint32_t *)$$address;"; \
			else address=$$(printf '0x%x' $$((base + 30716 - 4))); wr=1; op="*(volatile uint32_t *)$$address = 1u;"; fi; \
			marker="[rt] native staging $$mode $$address fault verified"; \
			sed -e "/seL4_Word withheld = .*AOS_CHILD_SPAWN_WITHHELD_VA;/c\\    $$op" \
				-e '/(void)withheld;/d' "$$work/orig-child" >"$$child"; \
			sed "/^#define ROOT_PROBE_ADDRESS AOS_CHILD_SPAWN_WITHHELD_VA$$/,/^#define ROOT_PROBE_MESSAGE /c\\#define ROOT_PROBE_ADDRESS $$address\\n#define ROOT_PROBE_WRITE $$wr\\n#define ROOT_PROBE_MESSAGE \"$$marker\\\\n\" AOS_CHILD_SPAWN_MARKER_ROOT_FAULT_VERIFIED" \
				"$$work/orig-root" >"$$root"; \
			git diff -- "$$root" "$$child" >"$$out/$$mode.patch"; \
		fi; \
		log="$$out/$$mode.log"; serial="$$out/$$mode.serial"; rc=0; \
		timeout -k 15 600 $(MAKE) GUEST_OS=none qualification-cm5-native >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$out/$$mode.rc"; \
		cp "$$(sed -n 's/^.*QEMU stderr: \(.*\)\.qemu\.stderr$$/\1.log/p' "$$log")" "$$serial"; \
		sha256sum "$$board/agentos.img" >"$$out/$$mode.sha256"; \
		nm -S "$$board/child_spawn_parent.elf" | grep -E ' b pool_map\.staged$$' >"$$out/$$mode.symbol"; \
		llvm-objdump -d "$$board/child_spawn_child.elf" >"$$out/$$mode.asm"; \
		test "$$rc" = 0; grep -Fxq '[child-spawn-parent] native 4 denied 96 tiles verified' "$$serial"; \
		if test "$$mode" = control; then \
			test "$$(wc -l <"$$out/$$mode.symbol")" = 1; read addr size rest <"$$out/$$mode.symbol"; \
			test "$$((0x$$size))" = 30716; base=$$(printf '0x%x' "0x$$addr"); \
			! grep -Fq 'native staging' "$$serial" || exit 1; \
		else \
			cmp "$$out/control.symbol" "$$out/$$mode.symbol"; \
			test "$$(grep -Fxc "$$marker" "$$serial")" = 1; \
		fi; \
		printf '{"case":"%s","passed":true}\n' "$$mode" >>"$$out/results.jsonl"; \
	done; \
	test "$$(cut -d' ' -f1 "$$out"/*.sha256 | sort -u | wc -l)" = 3; cat "$$out/results.jsonl"

.PHONY: qualification-cm5-board-scope-replay
qualification-cm5-board-scope-replay: test-cm5-link-ranges
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	evidence=docs/qualification/dec28/cm5-board-scope; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_STENCIL_PROBE -DCM5_NATIVE_RESTART_TEST -DCM5_NATIVE_LIMIT_TEST -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	for phase in dispatch limits cut resume parked; do \
		mkdir "$$work/$$phase"; tar -xzf "$$evidence/$$phase.tar.gz" -C "$$work/$$phase"; \
	done; \
	(cd "$$work/dispatch"; timeout -k 2 15 ../run --verify-bound normal); \
	(cd "$$work/limits"; timeout -k 2 15 ../run --verify-exact); \
	export CM5_RESTART_MAP=5 CM5_RESTART_AFTER=24; \
	(cd "$$work/cut"; timeout -k 2 15 ../run --barrier xffffff); \
	(cd "$$work/resume"; timeout -k 2 15 ../run --resumed xffffff); \
	(cd "$$work/parked"; CM5_RESTART_MAP=6 CM5_RESTART_AFTER=23 timeout -k 2 15 ../run --resumed xbfffff); \
	mkdir "$$work/pilot"; tar -xzf "$$evidence/pilot/resume.tar.gz" -C "$$work/pilot"; \
	(cd "$$work/pilot"; rc=0; timeout -k 2 15 ../run --resumed xffffff 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -F 'memcmp(&p.body, body, n)' denial); \
	tar -xzf docs/qualification/dec28/cm5-native-bind/dispatch.tar.gz -C "$$work"; \
	cd "$$work"; rc=0; timeout -k 2 15 ./run --verify-bound normal 2>denial || rc=$$?; \
	test "$$rc" = 1; grep -F 'memcmp(&p.body, &admissible' denial; \
	echo 'Verified scoped board denials and recovery. Legacy challenges rejected.'

.PHONY: qualification-cm5-native-bind-replay
qualification-cm5-native-bind-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	evidence=docs/qualification/dec28/cm5-native-bind; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/resume"; \
	for trial in single cross; do \
		mkdir "$$work/$$trial"; tar -xzf "$$evidence/$$trial-resume.tar.gz" -C "$$work/$$trial"; \
	done; \
	(cd "$$work/single"; CM5_RESTART_MAP=1 CM5_RESTART_AFTER=1 timeout -k 2 15 ../resume --resumed x000002); \
	(cd "$$work/cross"; CM5_RESTART_MAP=6 CM5_RESTART_AFTER=23 timeout -k 2 15 ../resume --resumed xfbffff); \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-native-bind/dispatch.tar.gz -C "$$work"; \
	cd "$$work"; timeout -k 2 15 ./run --verify-bound normal; \
	mv worker-0.log original; \
	for fault in epoch slot missing duplicate; do \
		case $$fault in \
			epoch) edit='s/11111111111111111111111111111111/22222222222222222222222222222222/'; reason=started_epoch;; \
			slot) edit='s/^CM5_POLICY applied 2 1 0$$/CM5_POLICY applied 2 1 1/'; reason='strcmp(line, expected)';; \
			missing) edit='/^CM5_POLICY applied 3 /d'; reason='authorized == map';; \
			duplicate) edit='/^CM5_POLICY applied 4 /p'; reason='strcmp(line, expected)';; \
		esac; \
		sed "$$edit" original >worker-0.log; rc=0; \
		timeout -k 2 15 ./run --verify-bound normal 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" denial; echo "rejected $$fault"; \
	done; mv original worker-0.log; timeout -k 2 15 ./run --verify-bound normal

.PHONY: qualification-cm5-native-quorum-replay
qualification-cm5-native-quorum-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec27/cm5-native-permit/dispatch.tar.gz -C "$$work"; \
	cd "$$work"; timeout -k 2 15 ./run --verify normal; \
	cp public-1.bin public-0.bin; rc=0; timeout -k 2 15 ./run --verify normal 2>denial || rc=$$?; \
	test "$$rc" = 1; cat denial; grep -q 'link_valid' denial; \
	printf '{"native_tiles_verified":144,"substituted_key_rejected":true}\n'

.PHONY: qualification-cm5-native-quorum
qualification-cm5-native-quorum:
	$(MAKE) qualification-cm5-native-auth CM5_NATIVE_QUORUM=1

.PHONY: qualification-cm5-native-limits
qualification-cm5-native-limits:
	$(MAKE) qualification-cm5-native-auth CM5_NATIVE_QUORUM=limits

cm5_limit_flags = $(if $(filter limits,$(CM5_NATIVE_QUORUM)),-DCM5_NATIVE_LIMIT_TEST)

.PHONY: qualification-cm5-exact-replay qualification-cm5-native-limits-replay
qualification-cm5-exact-replay: test-cm5-stencil-input
qualification-cm5-exact-replay qualification-cm5-native-limits-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) \
		-DCM5_ETHERNET -DCM5_AUTH -DCM5_RANGE_PROBE -DCM5_NATIVE_LIMIT_TEST \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c \
		-lcrypto -o "$$work/run"; \
	evidence=docs/qualification/dec28/$(patsubst qualification-%-replay,%,$@); \
	mode=$(if $(filter qualification-cm5-exact-replay,$@),--verify-exact,--verify-limits); \
	mkdir "$$work/control"; tar -xzf "$$evidence/quorum.tar.gz" -C "$$work/control"; \
	(cd "$$work/control"; timeout -k 2 15 ../run --verify-bound normal); \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) \
		-DCM5_ETHERNET -DCM5_AUTH -DCM5_RANGE_PROBE -DCM5_NATIVE_RESTART_TEST \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c \
		-lcrypto -o "$$work/restart"; \
	mkdir "$$work/resume"; tar -xzf "$$evidence/resume.tar.gz" -C "$$work/resume"; \
	(cd "$$work/resume"; CM5_RESTART_MAP=1 CM5_RESTART_AFTER=1 timeout -k 2 15 ../restart --resumed x000010); \
	tar -xzf "$$evidence/limits.tar.gz" -C "$$work"; \
	cd "$$work"; timeout -k 2 15 ./run "$$mode"; \
	for fault in epoch policy reason trailing $(if $(filter qualification-cm5-exact-replay,$@),sample); do \
		file=worker-2.log; test "$$fault" != trailing || file=link-2.pcap; \
		test "$$fault" != sample || file=root.log; \
		cp "$$file" original; reason=expected; \
		case $$fault in \
			epoch) sed 's/11111111/22222222/' original >"$$file";; \
			policy) sed 's/applied 1 1 2/applied 1 1 3/' original >"$$file";; \
			reason) sed 's/workload range/workload input/' original >"$$file";; \
			trailing) printf X >>"$$file"; reason='fgetc(f) == EOF';; \
			sample) sed 's/15640157/15640156/' original >"$$file"; reason=15640157;; \
		esac; rc=0; timeout -k 2 15 ./run "$$mode" 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" denial; echo "rejected $$fault"; \
		mv original "$$file"; \
	done; timeout -k 2 15 ./run "$$mode"

.PHONY: qualification-cm5-native-restart
qualification-cm5-native-restart:
	$(MAKE) qualification-cm5-native-auth CM5_NATIVE_QUORUM=restart

.PHONY: qualification-cm5-quorum-confirm-replay qualification-cm5-retire-replay
qualification-cm5-quorum-confirm-replay: private override CM5_REPLAY_FLAGS += -DCM5_ARCHIVE_PRE_RETIRE
qualification-cm5-quorum-confirm-replay: private cm5_capture := cm5-quorum-confirm
qualification-cm5-quorum-confirm-replay: private cm5_verifier := native_confirm_replay
qualification-cm5-retire-replay: private cm5_capture := cm5-retire
qualification-cm5-retire-replay: private cm5_verifier := native_retire_replay
CM5_NATIVE_REPLAYS := qualification-cm5-native-transfer-replay qualification-cm5-native-lists-replay qualification-cm5-native-ssh-replay
.PHONY: $(CM5_NATIVE_REPLAYS)
$(CM5_NATIVE_REPLAYS): build-cm5-checkpoint
$(CM5_NATIVE_REPLAYS): export CM5_CHECKPOINT_TOOL := $(abspath _build/cargo/debug/agentos-checkpoint)
qualification-cm5-native-ssh-replay: private cm5_capture := cm5-ssh
qualification-cm5-native-ssh-replay: private cm5_verifier := ssh::native
qualification-cm5-native-ssh-replay: export CM5_SSH_TRANSFER := 1
qualification-cm5-native-ssh-replay: export TMPDIR := /var/tmp
qualification-cm5-native-lists-replay: private cm5_capture := cm5-native-lists
qualification-cm5-native-lists-replay: private cm5_verifier := native_lists_replay
qualification-cm5-native-transfer-replay: private cm5_capture := cm5-native-transfer
qualification-cm5-native-transfer-replay: private cm5_verifier := native_transfer_replay
qualification-cm5-quorum-confirm-replay qualification-cm5-retire-replay $(CM5_NATIVE_REPLAYS):
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -DCM5_STENCIL_PROBE -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/$(if $(filter cm5-native-% cm5-ssh,$(cm5_capture)),dec29,dec28)/$(cm5_capture)/recovery.tar.gz -C "$$work"; \
	CM5_TEST_LAB="$$work" timeout -k 5 180 cargo test -p xtask --lib -- --exact --ignored --nocapture \
		cmd_test::qualification::quorum::cm5::$(cm5_verifier) >"$$work/result" 2>&1 || { cat "$$work/result"; exit 1; }; \
	cat "$$work/result"; grep -Fq 'test result: ok. 1 passed' "$$work/result"

.PHONY: build-cm5-pinned-gateway
build-cm5-pinned-gateway:
	@mkdir -p "$(CM5_NATIVE_OUT)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_ETHERNET -DCM5_AUTH -DCM5_GATEWAY -DCM5_PINNED_V4 \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c \
		tools/cm5-pool/stencil.c -lssl -lcrypto -o "$(CM5_NATIVE_OUT)/gateway-pinned"

.PHONY: qualification-cm5-sync-faults
qualification-cm5-sync-faults: build-cm5-checkpoint
	@set -eu; umask 077; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	tar -xzf docs/qualification/dec29/cm5-native-lists/recovery.tar.gz -C "$$work" parked/cut/job; \
	tool="$(abspath _build/cargo/debug/agentos-checkpoint)"; dst="$$work/published"; \
	job=8fc20638453b146b0dd7a4bbec285eb56c59070cdcba04a22d6f000000000001; \
	pin=1ee7dc6445f962a16a578d9e00f2d390ec61b2d6235eeea52cd2a2e9b00397cf; \
	"$$tool" --native-v4 export "$$job" "$$work/parked/cut/job" >"$$work/source" 2>"$$work/pin"; \
	test "$$(cat "$$work/pin")" = "$$pin"; unset SSH_TTY; \
	for stage in receive:146 sync:1 sync:144 sync:145 sync:146; do \
		action=$${stage%:*}; nth=$${stage#*:}; input=/dev/null; export SSH_ORIGINAL_COMMAND=cm5-sync-v1; \
		if test "$$action" = receive; then input="$$work/source"; export SSH_ORIGINAL_COMMAND=cm5-import-v1; fi; \
		rc=0; /usr/bin/timeout -k 2 30 strace -qq -e trace=fsync -e inject=fsync:error=EIO:when=$$nth \
			-o "$$work/trace" "$$tool" --native-v4 "$$action" "$$job" "$$pin" "$$dst" \
			<"$$input" >"$$work/out" 2>"$$work/error" || rc=$$?; \
		cat "$$work/error"; test "$$rc" = 1; test ! -s "$$work/out"; test -d "$$dst"; \
		test "$$(grep -c '^fsync(' "$$work/trace")" = "$$nth"; grep 'EIO.*INJECTED' "$$work/trace"; \
		echo "$$stage refused without a receipt"; \
	done; \
	/usr/bin/timeout -k 2 30 strace -qq -y -e trace=fsync -o "$$work/trace" "$$tool" --native-v4 sync \
		"$$job" "$$pin" "$$dst" </dev/null >"$$work/out"; \
	printf 'cm5-synced-v1 %s %s\n' "$$job" "$$pin" | cmp - "$$work/out"; \
	test "$$(grep -c '^fsync(' "$$work/trace")" = 146; \
	sed -n '145p' "$$work/trace" | grep -F "<$$dst>"; tail -1 "$$work/trace" | grep -F "<$$work>"; \
	"$$tool" --native-v4 export "$$job" "$$dst" >"$$work/after"; cmp "$$work/source" "$$work/after"; \
	echo 'Verified unchanged checkpoint and successful sync receipt'

.PHONY: qualification-cm5-ssh-replay
qualification-cm5-ssh-replay: build-cm5-checkpoint
	@set -eu; work=$$(mktemp -d /var/tmp/cm5-ssh.XXXXXXXX); trap 'rm -rf -- "$$work"' EXIT; \
	tar -xzf docs/qualification/dec29/cm5-native-lists/recovery.tar.gz -C "$$work" parked/cut/job; \
	export CM5_SSH_TRANSFER=1 CM5_TEST_LAB="$$work" CM5_CHECKPOINT_TOOL="$(abspath _build/cargo/debug/agentos-checkpoint)"; \
	name=cmd_test::qualification::quorum::cm5::ssh::archived; \
	report=$$(timeout -k 5 240 cargo test --locked --offline -p xtask --lib -- --exact --ignored --nocapture "$$name") || { printf '%s\n' "$$report"; exit 1; }; \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fqx "test $$name ... ok"

.PHONY: qualification-cm5-fleet-ssh
qualification-cm5-fleet-ssh:
	@set -eu; umask 077; for scenario in transfer confirm; do \
		dir="$(abspath $(CM5_LAB))/ssh-$$scenario"; \
		$(MAKE) "qualification-cm5-fleet-restart-$$scenario" CM5_LAB="$$dir" CM5_SSH_TRANSFER=1; \
		test "$$(grep -c '^SSH checkpoint receipt verified,' "$$dir/quorum.log")" = 1; \
	done

.PHONY: qualification-cm5-native-ssh
qualification-cm5-native-ssh:
	$(MAKE) qualification-cm5-native-lists CM5_SSH_TRANSFER=1
	@test "$$(grep -c '^SSH checkpoint receipt verified,' "$(CM5_LAB)/native-auth/quorum.log")" = 2

.PHONY: qualification-cm5-native-lists
qualification-cm5-native-lists:
	$(MAKE) qualification-cm5-native-transfer CM5_NATIVE_LISTS=1

.PHONY: qualification-cm5-native-transfer
qualification-cm5-native-transfer: build-cm5-checkpoint
	$(MAKE) qualification-cm5-quorum-confirm CM5_NATIVE_TRANSFER=1 CM5_CHECKPOINT_TOOL="$(abspath _build/cargo/debug/agentos-checkpoint)"

.PHONY: qualification-cm5-quorum-confirm
qualification-cm5-quorum-confirm:
	$(MAKE) qualification-cm5-native-auth CM5_NATIVE_QUORUM=confirm

.PHONY: qualification-cm5-retire-policy-replay
qualification-cm5-retire-policy-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -DCM5_STENCIL_PROBE -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-retire-policy/recovery.tar.gz -C "$$work"; \
	cd "$$work/after/resume"; \
	openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem -crl_check -CRLfile initial.der cert.pem; \
	rc=0; openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem -crl_check -CRLfile local.der cert.pem >verdict 2>&1 || rc=$$?; \
	test "$$rc" = 2; grep -F 'error 23 at 0 depth lookup: certificate revoked' verdict; \
	export CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24 CM5_TEST_CONFIRM=1 CM5_TEST_RETIRE_WITHDRAW=1; \
	(cd ../../before/resume; rc=0; timeout -k 2 15 ../../run --resumed xffffff 2>failure || rc=$$?; \
		test "$$rc" = 1; grep -F CM5_PARK_RETIRED failure); \
	timeout -k 2 15 ../../run --resumed xffffff; \
	for file in board-0.log link-0.pcap worker-0.log root.log; do \
		cp "$$file" original; case $$file in \
			board*) echo CM5_PARK_RETIRED >>"$$file"; reason=CM5_PARK_RETIRED;; \
			link*) printf X >>"$$file"; reason='fgetc(f) == EOF';; \
			worker*) sed '/denied before retirement/d' original >"$$file"; reason='denied before retirement';; \
			root*) sed 's/finish_confirmed":62/finish_confirmed":63/' original >"$$file"; reason=report;; \
		esac; rc=0; timeout -k 2 15 ../../run --resumed xffffff 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" denial; mv original "$$file"; \
	done; timeout -k 2 15 ../../run --resumed xffffff

.PHONY: qualification-cm5-retire-signed
qualification-cm5-retire-signed:
	$(MAKE) qualification-cm5-quorum-confirm CM5_RETIRE_WITHDRAW=signed CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24

.PHONY: qualification-cm5-retire-withdraw
qualification-cm5-retire-withdraw:
	$(MAKE) qualification-cm5-quorum-confirm CM5_RETIRE_WITHDRAW=1 CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24

.PHONY: qualification-cm5-native-barrier
qualification-cm5-native-barrier:
	$(MAKE) qualification-cm5-native-auth CM5_NATIVE_QUORUM=barrier CM5_TEST_WRONG_RESULT=1 CM5_RESTART_MAP=5 CM5_RESTART_AFTER=24 CM5_NATIVE_BOARD="$(abspath $(CM5_LAB))/barrier-image"

cm5_restart_flags = $(if $(filter restart confirm,$(CM5_NATIVE_QUORUM)),-DCM5_NATIVE_RESTART_TEST)
cm5_recovery_test = $(filter restart barrier confirm,$(CM5_NATIVE_QUORUM))

.PHONY: qualification-cm5-native-barrier-replay
qualification-cm5-native-barrier-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	export CM5_RESTART_MAP=5 CM5_RESTART_AFTER=24; \
	for phase in cut resume; do \
		mkdir "$$work/$$phase"; tar -xzf "docs/qualification/dec28/cm5-barrier/$$phase.tar.gz" -C "$$work/$$phase"; \
	done; \
	(cd "$$work/resume"; timeout -k 2 15 ../run --resumed xffffff); \
	cd "$$work/cut"; sha256sum --quiet -c "$(CURDIR)/docs/qualification/dec28/cm5-barrier/checkpoints.sha256"; \
	timeout -k 2 15 ../run --barrier xffffff; \
	for file in job/map-5-offset-192.tile worker-2.log link-2.pcap root.log; do \
		cp "$$file" original; \
		case "$$file" in \
			*.tile) reason='memcmp(words'; printf '\377' | dd of="$$file" bs=1 seek=35 conv=notrunc status=none;; \
			worker*) reason='rejected result'; sed '/^rejected result/d' original >"$$file";; \
			*.pcap) reason='fread(body'; truncate -s -1 "$$file";; \
			root*) reason='policy distribution denied'; sed 's/missing slot 2/missing slot 3/' original >"$$file";; \
		esac; rc=0; timeout -k 2 15 ../run --barrier xffffff 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" error; echo "rejected edited $$file"; mv original "$$file"; \
	done; timeout -k 2 15 ../run --barrier xffffff; echo 'verified 120 saved and 24 fresh tiles'
	@set -eu; report=$$(cargo test -p xtask --lib -- --exact cmd_test::qualification::quorum::cm5::native_barrier_policy_replay); \
	printf '%s\n' "$$report"; printf '%s\n' "$$report" | grep -Fq 'test result: ok. 1 passed; 0 failed'

.PHONY: qualification-cm5-native-restart-replay qualification-cm5-native-later-replay
qualification-cm5-native-restart-replay qualification-cm5-native-later-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	for map in $(if $(filter qualification-cm5-native-later-replay,$@),1 2 3 4 5 6,1); do ( \
	export CM5_RESTART_MAP="$$map" CM5_RESTART_AFTER=1; mkdir "$$work/$$map"; cp "$$work/run" "$$work/$$map/"; \
	tar -xzf "docs/qualification/dec27/$(if $(filter qualification-cm5-native-later-replay,$@),cm5-later/map$$map,cm5-native-restart)/restart.tar.gz" -C "$$work/$$map"; \
	cd "$$work/$$map"; slot=$$(cat slot); \
	(cd cut; timeout -k 2 15 ../run --saved "$$slot"); \
	(cd resume; timeout -k 2 15 ../run --resumed "$$slot"); \
	(cd resume; rc=0; timeout -k 2 15 ../run --resumed "$$(((slot+1)%6))" 2>denial || rc=$$?; \
		test "$$rc" = 1; cat denial; grep -Eq 'seen\[|off == tile' denial); \
	(cd resume; rc=0; CM5_RESTART_MAP=$$((map%6+1)) timeout -k 2 15 ../run --resumed "$$slot" 2>denial || rc=$$?; \
		test "$$rc" = 1; cat denial; grep -Fq 'record) == 1' denial); \
	printf '\377' | dd of="cut/job/map-$$map-offset-$$((slot*96)).tile" bs=1 seek=35 conv=notrunc status=none; \
	(cd cut; rc=0; timeout -k 2 15 ../run --saved "$$slot" 2>denial || rc=$$?; \
		test "$$rc" = 1; cat denial; grep -Fq 'memcmp(words' denial); \
	saved=$$(((map-1)*24+1)); \
	printf '{"map":%d,"saved":%d,"fresh":%d,"wrong_map_denied":true,"wrong_slot_denied":true,"damaged_tile_denied":true}\n' "$$map" "$$saved" "$$((144-saved))"; \
	); done

.PHONY: qualification-cm5-native-cross-replay
qualification-cm5-native-cross-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	for trial in 5-12-6-4 2-24-3-1 1-3-6-23; do ( \
		dir=docs/qualification/dec27/cm5-cross/$$trial; \
		first=$${trial%%-*}; rest=$${trial#*-}; before=$${rest%%-*}; rest=$${rest#*-}; last=$${rest%-*}; after=$${rest#*-}; \
		old=$$(jq -er .second.first_mask "$$dir/result.json"); new=$$(jq -er .saved_mask "$$dir/result.json"); \
		mkdir "$$work/$$trial"; tar -xzf "$$dir/restart.tar.gz" -C "$$work/$$trial"; cd "$$work/$$trial"; \
		export CM5_RESTART_MAP="$$first" CM5_RESTART_AFTER="$$before"; \
		(cd cut; timeout -k 2 15 ../../run --saved "$$old"); \
		for file in cut/job/*.tile; do cmp "$$file" "recut/$${file#cut/}"; done; \
		(cd recut; timeout -k 2 15 ../../run --continued "$$old" "$$last/$$after" "$$new"); \
		(cd resume; CM5_RESTART_MAP="$$last" CM5_RESTART_AFTER="$$after" timeout -k 2 15 ../../run --resumed "$$new"); \
		cd recut; rc=0; wrong=$$((first == 1 ? 2 : first - 1)); \
		CM5_RESTART_MAP=$$wrong timeout -k 2 15 ../../run --continued "$$old" "$$last/$$after" "$$new" 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -Fq 'matches("root.log", record)' denial; cat denial; \
		if test "$$last" -gt $$((first+1)); then file=job/map-$$((first+1))-offset-0.tile; \
		else for file in job/*.tile; do test -e "../cut/$$file" || break; done; fi; \
		test -f "$$file"; test ! -e "../cut/$$file"; \
		truncate -s 35 "$$file"; rc=0; timeout -k 2 15 ../../run --continued "$$old" "$$last/$$after" "$$new" 2>denial || rc=$$?; \
		test "$$rc" = 1; grep -Fq 'fread(words' denial; cat denial; \
		printf '{"trial":"%s","signed_replay":true,"wrong_map_denied":true,"short_tile_denied":true}\n' "$$trial"; \
	); done

.PHONY: qualification-cm5-native-twice-replay
qualification-cm5-native-twice-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	for trial in 5-12-20 6-23-24 1-1-7; do ( \
		dir=docs/qualification/dec27/cm5-twice/$$trial; \
		map=$${trial%%-*}; counts=$${trial#*-}; before=$${counts%-*}; after=$${counts#*-}; \
		old=$$(jq -er .second.first_mask "$$dir/result.json"); new=$$(jq -er .saved_mask "$$dir/result.json"); \
		mkdir "$$work/$$trial"; tar -xzf "$$dir/restart.tar.gz" -C "$$work/$$trial"; cd "$$work/$$trial"; \
		export CM5_RESTART_MAP="$$map" CM5_RESTART_AFTER="$$before"; \
		(cd cut; timeout -k 2 15 ../../run --saved "$$old"); \
		(cd recut; timeout -k 2 15 ../../run --continued "$$old" "$$after" "$$new"); \
		(cd resume; CM5_RESTART_AFTER="$$after" timeout -k 2 15 ../../run --resumed "$$new"); \
		cd recut; a=$$((0$$old)); b=$$((0$$new ^ a)); added=$$((b & -b)); \
		wrong=$$(printf 'x%06x' "$$((a ^ (a & -a) ^ added))"); \
		rc=0; timeout -k 2 15 ../../run --continued "$$wrong" "$$after" "$$new" 2>denial || rc=$$?; \
		test "$$rc" = 1; cat denial; grep -Fq '!seen[' denial; \
		off=0; while test "$$added" -gt 1; do added=$$((added / 2)); off=$$((off + 96)); done; \
		printf '\377' | dd of="job/map-$$map-offset-$$off.tile" bs=1 seek=35 conv=notrunc status=none; \
		rc=0; timeout -k 2 15 ../../run --continued "$$old" "$$after" "$$new" 2>denial || rc=$$?; \
		test "$$rc" = 1; cat denial; grep -Fq 'memcmp(words' denial; \
		printf '{"trial":"%s","signed_replay":true,"wrong_predecessor_denied":true,"damaged_tile_denied":true}\n' "$$trial"; \
	); done

.PHONY: qualification-cm5-native-sparse-replay
qualification-cm5-native-sparse-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_NATIVE_RESTART_TEST -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	for trial in 5-12 6-24 6-23 4-21 5-24 1-1; do ( \
		export CM5_RESTART_MAP="$${trial%-*}" CM5_RESTART_AFTER="$${trial#*-}"; \
		mkdir "$$work/$$trial"; tar -xzf "docs/qualification/dec27/cm5-sparse/$$trial/restart.tar.gz" -C "$$work/$$trial"; \
		cd "$$work/$$trial"; mask=$$(cat mask); \
		(cd cut; timeout -k 2 15 ../../run --saved "$$mask"); \
		(cd resume; timeout -k 2 15 ../../run --resumed "$$mask"); \
		(cd resume; rc=0; timeout -k 2 15 ../../run --resumed "$$(cat ../wrong)" 2>denial || rc=$$?; \
			test "$$rc" = 1; cat denial; grep -Eq 'popcount|seen\[|off == tile' denial); \
		(cd cut; set -- job/map-$$CM5_RESTART_MAP-*.tile; test "$$#" = "$$CM5_RESTART_AFTER"; \
			printf '\377' | dd of="$$1" bs=1 seek=35 conv=notrunc status=none; \
			rc=0; timeout -k 2 15 ../../run --saved "$$mask" 2>denial || rc=$$?; \
			test "$$rc" = 1; cat denial; grep -Fq 'memcmp(words' denial); \
		printf '{"trial":"%s","signed_replay":true,"wrong_mask_denied":true,"damaged_tile_denied":true}\n' "$$trial"; \
	); done

.PHONY: qualification-cm5-board-finish-replay
qualification-cm5-board-finish-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_RANGE_PROBE -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-board-finish/links.tar.gz -C "$$work"; \
	cd "$$work"; \
	cmp finish-current/ca.pem finish-denied/ca.pem; \
	cmp finish-current/cert.pem finish-denied/cert.pem; \
	for mode in finish-current finish-denied before; do ( \
		cd "$$mode"; rc=0; \
		openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem \
			-crl_check -CRLfile local.der cert.pem >verdict 2>&1 || rc=$$?; \
		if test "$$mode" = finish-current; then test "$$rc" = 0; \
		else test "$$rc" = 2; grep -Fq 'error 23 at 0 depth lookup: certificate revoked' verdict; fi; \
		expected=$$mode; if test "$$mode" = before; then expected=finish-current; fi; \
		timeout -k 2 15 ../run --verify "$$expected"; echo "verified $$mode"; \
	); done; \
	cd finish-denied; \
	for file in link-0.pcap board-0.log worker-0.log; do \
		cp "$$file" saved; \
		case "$$file" in \
			*.pcap) printf '\001' >>"$$file"; reason='fgetc(f) == EOF';; \
			board*) echo 'CM5_DONE 1' >>"$$file"; reason='AOS_LINK_DONE';; \
			worker*) sed '/revocation policy denied before finish/d' saved >"$$file"; reason='revocation policy denied';; \
		esac; \
		rc=0; timeout -k 2 15 ../run --verify finish-denied 2>failure || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" failure; mv saved "$$file"; \
	done

.PHONY: qualification-cm5-confirm-replay
qualification-cm5-confirm-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_RANGE_PROBE -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-confirm/boards.tar.gz -C "$$work"; \
	cd "$$work"; cmp confirm-current/cert.pem confirm-denied/cert.pem; \
	cmp confirm-current/ca.pem confirm-denied/ca.pem; \
	for mode in confirm-current confirm-denied; do ( \
		cd "$$mode"; rc=0; \
		openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem \
			-crl_check -CRLfile local.der cert.pem >verdict 2>&1 || rc=$$?; \
		if test "$$mode" = confirm-current; then test "$$rc" = 0; \
		else test "$$rc" = 2; grep -Fq 'error 23 at 0 depth lookup: certificate revoked' verdict; fi; \
		timeout -k 2 15 ../run --verify "$$mode"; tail -1 root.log; \
	); done; \
	cd confirm-denied; sed -i 's/"finish_confirmed":62,"finish_unconfirmed":1/"finish_confirmed":63,"finish_unconfirmed":0/' root.log; \
	rc=0; timeout -k 2 15 ../run --verify confirm-denied 2>failure || rc=$$?; \
	test "$$rc" = 1; grep -F 'matches("root.log", report)' failure

.PHONY: qualification-cm5-terminal-replay
qualification-cm5-terminal-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	for profile in end retire; do \
		flags=; if test "$$profile" = retire; then flags="-DCM5_NATIVE_RESTART_TEST -DCM5_STENCIL_PROBE"; fi; \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
			$$flags -idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/$$profile"; \
	done; \
	tar -xzf docs/qualification/dec29/cm5-terminal/boards.tar.gz -C "$$work"; cd "$$work"; \
	for mode in confirm-end-denied confirm-ack confirm-ack-denied; do \
		for file in ca.pem cert.pem initial.der images.sha256; do cmp "confirm-end/$$file" "$$mode/$$file"; done; \
	done; cmp confirm-end-denied/local.der confirm-ack-denied/local.der; \
	for mode in before confirm-end confirm-end-denied confirm-ack confirm-ack-denied parked; do ( \
		cd "$$mode"; \
		if test "$$mode" != before; then \
			openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem -crl_check -CRLfile initial.der cert.pem; \
		fi; \
		case $$mode in \
			confirm-end|confirm-ack) cmp initial.der local.der;; \
			*) rc=0; openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem \
				-crl_check -CRLfile local.der cert.pem >verdict 2>&1 || rc=$$?; \
				test "$$rc" = 2; grep -F 'error 23 at 0 depth lookup: certificate revoked' verdict;; \
		esac; \
		case $$mode in \
			before) timeout -k 2 15 ../end --verify-before-end; \
				rc=0; timeout -k 2 15 ../end --verify confirm-end-denied 2>why || rc=$$?; \
				test "$$rc" = 1; grep -F 'fread(buf, n, 1, f)' why;; \
			parked) CM5_TEST_CONFIRM=1 CM5_TEST_RETIRE_WITHDRAW=signed CM5_RESTART_MAP=6 CM5_RESTART_AFTER=24 \
				timeout -k 2 15 ../retire --resumed xffffff;; \
			*) timeout -k 2 15 ../end --verify "$$mode";; \
		esac; echo "verified $$mode"; \
	); done; \
	cd confirm-end-denied; \
	for file in link-0.pcap board-0.log worker-0.log root.log; do \
		cp "$$file" original; case $$file in \
			link*) printf X >>"$$file"; pattern='fgetc(f) == EOF';; \
			board*) echo 'CM5_DONE 24' >>"$$file"; pattern='== finished';; \
			worker*) echo resumed >>"$$file"; pattern='fread(buf, n, 1, f)';; \
			root*) sed 's/finish_confirmed":62/finish_confirmed":63/' original >"$$file"; pattern='report';; \
		esac; rc=0; timeout -k 2 15 ../end --verify confirm-end-denied 2>why || rc=$$?; \
		test "$$rc" = 1; grep -F "$$pattern" why; mv original "$$file"; \
	done; timeout -k 2 15 ../end --verify confirm-end-denied

.PHONY: qualification-cm5-terminal
qualification-cm5-terminal:
	$(MAKE) qualification-cm5-native-auth cm5_native_modes="confirm-end confirm-end-denied confirm-ack confirm-ack-denied"

.PHONY: qualification-cm5-confirm
qualification-cm5-confirm:
	$(MAKE) qualification-cm5-native-auth cm5_native_modes="confirm-current confirm-denied"

.PHONY: qualification-cm5-board-finish
qualification-cm5-board-finish:
	$(MAKE) qualification-cm5-native-auth cm5_native_modes="finish-current finish-denied"

.PHONY: qualification-cm5-dispatch-policy-replay
qualification-cm5-dispatch-policy-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-dispatch-policy/dispatch.tar.gz -C "$$work"; \
	for phase in before after; do \
		cd "$$work/$$phase/normal"; timeout -k 2 15 ../../run --verify normal; \
		cd ../dispatch-denied; \
		openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem -crl_check -CRLfile initial.der cert.pem; \
		rc=0; openssl verify -no_check_time -verify_hostname coordinator.cm5 -CAfile ca.pem -crl_check -CRLfile local.der cert.pem >verdict 2>&1 || rc=$$?; \
		test "$$rc" = 2; grep -F 'error 23 at 0 depth lookup: certificate revoked' verdict; \
	done; \
	cd "$$work/before/dispatch-denied"; rc=0; timeout -k 2 15 ../../run --verify dispatch-denied 2>denial || rc=$$?; \
	test "$$rc" = 1; grep -F 'denied before board dispatch' denial; \
	printf '%s\n' 'paused signed tile 2 5 192' 'completed 2 5 192 96 0' 'revocation policy denied before send' >late; \
	tail -3 worker-2.log | cmp late -; \
	: 'Classify the old completion as uncredited for signed replay in scratch only'; \
	sed -i -e '/^paused signed tile 2 5 192$$/d' -e 's/^completed 2 5 192 96 0$$/uncredited 2 5 192 96 0/' worker-2.log; \
	timeout -k 2 15 ../../run --verify unacked; \
	for mode in dispatch-denied dispatch-expired; do \
		cd "$$work/after/$$mode"; timeout -k 2 15 ../../run --verify "$$mode"; \
		cp worker-2.log original; head -n -2 original >worker-2.log; tail -2 original | tac >>worker-2.log; \
		rc=0; timeout -k 2 15 ../../run --verify "$$mode" 2>failure || rc=$$?; \
		test "$$rc" = 1; grep -F 'memcmp(buf, suffix' failure; mv original worker-2.log; \
		rc=0; printf X >>link-2.pcap; timeout -k 2 15 ../../run --verify "$$mode" 2>failure || rc=$$?; \
		test "$$rc" = 1; grep -F 'fgetc(f) == EOF' failure; \
	done

.PHONY: qualification-cm5-dispatch-policy
qualification-cm5-dispatch-policy:
	$(MAKE) qualification-cm5-native-auth cm5_native_modes="normal dispatch-denied dispatch-expired"

.PHONY: qualification-cm5-uart-identity test-cm5-uart-identity
qualification-cm5-uart-identity:
	$(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_AUTH=1 BUILD_DIR="$(abspath $(CM5_LAB))/image"
	$(MAKE) test-cm5-uart-identity CM5_NATIVE_BOARD="$(abspath $(CM5_LAB))/image"

test-cm5-uart-identity:
	@set -eu; umask 077; mkdir -p "$(CM5_LAB)"; \
	out=$$(mktemp -d "$(abspath $(CM5_LAB))/identity.XXXXXXXX"); echo "UART evidence $$out"; \
	for fault in 1 2 3 4; do \
		dir="$$out/$$fault"; mkdir "$$dir"; log="$$dir/run.log"; rc=0; \
		timeout -k 10 300 $(MAKE) test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 \
			CM5_NATIVE_BOARD="$(abspath $(CM5_NATIVE_BOARD))" CM5_LAB="$$dir" \
			cm5_native_modes=normal cm5_uart_fault="$$fault" >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$dir/run.rc"; mode=none; \
		case "$$fault" in \
			1) check='peer.pid == expected';; \
			2) check='!connect(fd, (struct sockaddr *)&addr';; \
			3) check='sent == sizeof(local)'; mode=partial;; \
			4) test "$$rc" = 0 || { tail "$$log"; exit 1; }; \
			   cat "$$dir/native-auth/normal/result.json"; continue;; \
		esac; \
		test "$$rc" = 2 && grep -F "$$check" "$$log" || { tail "$$log"; exit 1; }; \
		for slot in 0 1 2 3 4 5; do test "$$(grep -Fxc "UART reaped board $$slot" "$$log")" = 1; done; \
		(cd "$$dir/native-auth/normal" && timeout -k 2 15 ../run --verify-uart-abort "$$mode"); \
		printf '{"fault":%s,"reaped":6,"delivery":"%s","passed":true}\n' "$$fault" "$$mode" | tee "$$dir/abort.json"; \
	done; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/test_uart_recovery.c -o "$$out/keys"; \
	"$$out/keys" "$$out/3/native-auth/normal" "$$out/4/native-auth/normal"

.PHONY: qualification-cm5-uart-identity-replay
qualification-cm5-uart-identity-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/test_uart_recovery.c -o "$$work/keys"; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_CHECK_BUDGET -idirafter platform/include -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-uart-identity/links.tar.gz -C "$$work"; \
	cd "$$work"; \
	(cd 1 && timeout -k 2 15 ../run --verify-uart-abort none); \
	(cd 2 && timeout -k 2 15 ../run --verify-uart-abort none); \
	(cd 3 && timeout -k 2 15 ../run --verify-uart-abort partial); \
	(cd 4 && timeout -k 2 15 ../run --verify normal); \
	./keys 3 4; \
	for dir in baseline 1 2 3; do \
		mode=none; case "$$dir" in \
			1) touch 1/worker-0.log;; \
			2) printf x >>2/link-2.pcap;; \
			3) mode=partial; sed -i '/^CM5_READY /d' 3/board-1.log;; \
		esac; \
		(cd "$$dir"; rc=0; timeout -k 2 15 ../run --verify-uart-abort "$$mode" || rc=$$?; test "$$rc" = 1); \
	done; \
	cp 3/public-0.bin 4/public-5.bin; rc=0; ./keys 3 4 || rc=$$?; test "$$rc" = 1

.PHONY: qualification-cm5-native-auth
qualification-cm5-native-auth:
	$(MAKE) qualification-cm5-native-ethernet CM5_AUTH=1
.PHONY: qualification-cm5-native-ethernet
qualification-cm5-native-ethernet:
	$(MAKE) qualification-cm5-native-pool CM5_ETHERNET=1
.PHONY: qualification-cm5-parent-faults
qualification-cm5-parent-faults:
	@set -eu; for probe in 1 2 3 4 5 6 7 8 9 10; do \
		$(MAKE) qualification-cm5-native-ethernet CM5_NET_PROBE=$$probe \
			CM5_LAB="$(abspath $(CM5_LAB))/parent-faults/$$probe"; \
	done
CM5_NATIVE_BOARD ?= $(CM5_NATIVE_OUT)/image
.PHONY: qualification-cm5-signed-value
qualification-cm5-signed-value:
	$(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_AUTH=1 CM5_TEST_WRONG_RESULT=0 BUILD_DIR="$(abspath $(CM5_LAB))/control"
	$(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=14 CM5_AUTH=1 CM5_TEST_WRONG_RESULT=1 BUILD_DIR="$(abspath $(CM5_LAB))/fault"
	$(MAKE) test-cm5-native-pool CM5_AUTH=1 CM5_ETHERNET=1 CM5_NATIVE_BOARD="$(abspath $(CM5_LAB))/control" CM5_WRONG_BOARD="$(abspath $(CM5_LAB))/fault"

cm5_native_modes = normal $(if $(CM5_WRONG_BOARD),wrong,$(if $(CM5_NET_PROBE),,loss $(if $(CM5_AUTH),unacked requests padding)))
.PHONY: qualification-cm5-native-pool test-cm5-native-pool
qualification-cm5-native-pool:
	$(MAKE) build BOARD=qemu_virt_aarch64 GUEST_OS=none CHILD_SPAWN_TEST=$(if $(CM5_ETHERNET),14,13) BUILD_DIR="$(CM5_NATIVE_BOARD)"
	$(MAKE) test-cm5-native-pool

ifeq ($(CM5_NATIVE_LISTS),1)
.PHONY: cm5-test-coordinator-cut
cm5-test-coordinator-cut: build-cm5-pinned-gateway
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_ETHERNET -DCM5_AUTH -DCM5_GATEWAY -DCM5_PINNED_V4 \
		-DCM5_TEST_COORDINATOR_CUT -idirafter kernel/agentos-root-task/include tools/cm5-pool/network.c \
		tools/cm5-pool/checkpoint.c tools/cm5-pool/stencil.c -lssl -lcrypto -o "$(CM5_NATIVE_OUT)/coordinator-cut"
	@set -eu; cd "$(CM5_NATIVE_OUT)"; pin=$$(sha256sum gateway-pinned); \
		for i in 0 1 2 3 4 5; do printf '%s\n' "$${pin%% *}"; done >pinned-workers
test-cm5-native-pool: cm5-test-coordinator-cut
endif
test-cm5-native-pool:
	@mkdir -p "$(CM5_NATIVE_OUT)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(if $(CM5_ETHERNET),-DCM5_ETHERNET) $(if $(CM5_AUTH),-DCM5_AUTH) -idirafter kernel/agentos-root-task/include -DCM5_GATEWAY $(cm5_restart_flags) \
		$(if $(CM5_NATIVE_QUORUM),,-DCM5_GATEWAY_DIAGNOSTIC) \
		$(if $(filter finish-% confirm-%,$(cm5_native_modes)),-DCM5_FINISH_PROBE) \
		tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c tools/cm5-pool/stencil.c \
		-lssl -lcrypto -o "$(CM5_NATIVE_OUT)/gateway"
	@if test -n "$(cm5_limit_flags)"; then \
		set -e; $(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_ETHERNET -DCM5_AUTH \
			-idirafter kernel/agentos-root-task/include -DCM5_GATEWAY -DCM5_TEST_FLEET_LIMITS \
			tools/cm5-pool/network.c tools/cm5-pool/checkpoint.c tools/cm5-pool/stencil.c \
			-lssl -lcrypto -o "$(CM5_NATIVE_OUT)/limit-coordinator"; \
		cd "$(CM5_NATIVE_OUT)"; digest=$$(sha256sum gateway); \
		for slot in 0 1 2 3 4 5; do echo "$${digest%% *}"; done >worker-pins; \
	fi
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(if $(cm5_uart_fault),-DCM5_UART_FAULT=$(cm5_uart_fault)) $(if $(CM5_ETHERNET),-DCM5_ETHERNET -DCM5_CHECK_BUDGET -idirafter platform/include) -idirafter kernel/agentos-root-task/include \
		$(if $(CM5_NET_PROBE),-DCM5_NET_PROBE=$(CM5_NET_PROBE)) $(if $(CM5_AUTH),-DCM5_AUTH -DCM5_RANGE_PROBE) $(if $(CM5_NATIVE_QUORUM),-DCM5_STENCIL_PROBE) $(if $(cm5_recovery_test),-DCM5_NATIVE_RESTART_TEST) $(cm5_limit_flags) tools/cm5-pool/test_native_pool.c $(if $(CM5_AUTH),-lcrypto) -o "$(CM5_NATIVE_OUT)/run"
	@set -eu; cd "$(CM5_NATIVE_OUT)"; umask 077; keys=$$(mktemp -d /tmp/cm5-native.XXXXXXXX); \
	trap 'rm -rf -- "$$keys"' EXIT; \
	openssl req -x509 -newkey ed25519 -nodes -days 1 -subj /CN=pool-test \
		-keyout "$$keys/ca.key" -out "$$keys/ca.pem"; \
	for id in coordinator worker-0 worker-1 worker-2 worker-3 worker-4 worker-5 $(if $(CM5_NATIVE_QUORUM),alternate); do \
		dir="$$keys/$$id"; mkdir "$$dir"; cp "$$keys/ca.pem" "$$dir/"; \
		role="$$id"; if test "$$id" = alternate; then role=coordinator; fi; \
		openssl req -new -newkey ed25519 -nodes -subj "/CN=$$role.cm5" -keyout "$$dir/key.pem" -out "$$dir/request"; \
		printf 'subjectAltName=DNS:%s.cm5\nbasicConstraints=critical,CA:FALSE\n' "$$role" >"$$dir/ext"; \
		openssl x509 -req -days 1 -CA "$$keys/ca.pem" -CAkey "$$keys/ca.key" -CAcreateserial \
			-in "$$dir/request" -extfile "$$dir/ext" -out "$$dir/cert.pem"; \
		if test "$$id" = alternate; then openssl verify -CAfile "$$keys/ca.pem" -verify_hostname coordinator.cm5 "$$dir/cert.pem"; fi; \
	done; \
	if test -n "$(CM5_AUTH)"; then \
		( cd "$$keys"; : > index; echo 01 > number; \
		  printf '%s\n' '[ca]' 'default_ca=job' '[job]' 'database=index' 'certificate=ca.pem' \
		    'private_key=ca.key' 'crlnumber=number' 'default_md=default' 'default_crl_days=1' > ca.cnf; \
		  openssl ca -config ca.cnf -gencrl -out list.pem; \
		  openssl crl -in list.pem -outform DER -out live.der; \
		  openssl crl -in live.der -inform DER -noout -verify -CAfile ca.pem -crlnumber -nextupdate; \
		  if test "$(CM5_NATIVE_LISTS)" = 1; then \
		    for number in 2 3 4; do \
		      openssl ca -config ca.cnf -gencrl -out next.pem; \
		      openssl crl -in next.pem -outform DER -out "$$number.der"; \
		      openssl crl -in "$$number.der" -inform DER -noout -verify -CAfile ca.pem -crlnumber -nextupdate; \
		    done; \
		  fi; \
		  if test -n "$(filter finish-denied confirm-denied confirm-%-denied dispatch-denied,$(cm5_native_modes))$(filter 1 signed,$(CM5_RETIRE_WITHDRAW))"; then \
		    openssl ca -config ca.cnf -revoke coordinator/cert.pem; \
		    openssl ca -config ca.cnf -gencrl -out withdrawn.pem; \
		    openssl crl -in withdrawn.pem -outform DER -out withdraw.der; \
		    openssl crl -in withdraw.der -inform DER -noout -verify -CAfile ca.pem -crlnumber -nextupdate; \
		  fi; \
		); export CM5_CRL="$$keys/live.der"; \
	fi; \
	sha256sum gateway run $(if $(filter 1,$(CM5_NATIVE_LISTS)),gateway-pinned coordinator-cut pinned-workers) $(if $(cm5_limit_flags),limit-coordinator worker-pins) "$(CM5_NATIVE_BOARD)/loader.elf" "$(CM5_NATIVE_BOARD)/agentos.img" >images.sha256; \
	if test -n "$(CM5_NATIVE_QUORUM)"; then \
		test -n "$(CM5_AUTH)"; export CM5_KEYS="$$keys" CM5_TEST_LAB="$$PWD" CM5_TEST_BOARD="$(CM5_NATIVE_BOARD)"; \
		export CM5_TEST_CTL=$$(command -v etcdctl); \
		(cd "$(CURDIR)"; timeout -k 10 $(if $(cm5_recovery_test),540,300) cargo test -p xtask --lib -- --exact --ignored --nocapture cmd_test::qualification::quorum::cm5::native_$(if $(cm5_recovery_test),$(cm5_recovery_test),$(if $(cm5_limit_flags),limits,start))) >quorum.log 2>&1 || { cat quorum.log; exit 1; }; \
		cat quorum.log; grep -Fq "test result: ok. 1 passed; 0 failed" quorum.log; \
		sha256sum -c images.sha256; exit 0; \
	fi; \
	if test -n "$(CM5_WRONG_BOARD)"; then \
		sha256sum "$(CM5_WRONG_BOARD)/loader.elf" "$(CM5_WRONG_BOARD)/agentos.img" >>images.sha256; \
	fi; \
	if test -n "$(CM5_CHILD_BOARD)"; then \
		sha256sum "$(CM5_CHILD_BOARD)/loader.elf" "$(CM5_CHILD_BOARD)/agentos.img" >>images.sha256; \
	fi; \
	for mode in $(cm5_native_modes); do \
		image="$(CM5_NATIVE_BOARD)"; test "$$mode" != wrong || image="$(CM5_WRONG_BOARD)"; \
		mkdir -p "$$mode"; printf '{"case":"%s","passed":false}\n' "$$mode" >"$$mode/result.json"; \
		case "$$mode" in finish-*|confirm-*|dispatch-denied) cp "$$keys/live.der" "$$mode/local.der"; \
			cp "$$keys/ca.pem" "$$keys/coordinator/cert.pem" "$$mode/";; esac; \
		case "$$mode" in confirm-end*|confirm-ack*|dispatch-denied) cp "$$keys/live.der" "$$mode/initial.der";; esac; \
		case "$$mode" in finish-denied|confirm-denied|confirm-*-denied|dispatch-denied) cp "$$keys/withdraw.der" "$$mode/";; esac; \
		(cd "$$mode"; ../run "$$keys" "$$image" "$$mode" >result.tmp; mv result.tmp result.json; cat result.json); \
	done; sha256sum -c images.sha256; \
	for mode in $(cm5_native_modes); do \
		(cd "$$mode"; timeout -k 2 15 ../run --verify "$$mode"); \
	done

.PHONY: qualification-cm5-uart-replay
qualification-cm5-uart-replay: test-cm5-link-ranges
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-uart/after.tar.gz -C "$$work"; \
	cd "$$work"; for mode in normal loss wrong; do \
		(cd "$$mode" && timeout -k 2 15 ../run --verify "$$mode"); \
	done; cd wrong; \
	for file in board-2.log worker-2.log; do \
		cp "$$file" saved; \
		for change in corrected suffix; do \
			case "$$change" in \
				corrected) sed '/^CM5_RESULT [0-9]* 5 192 /s/8f$$/8e/' saved >"$$file";; \
				suffix) sed '/^CM5_RESULT [0-9]* 5 192 /s/$$/00/' saved >"$$file";; \
			esac; \
			rc=0; timeout -k 2 15 ../run --verify wrong 2>error || rc=$$?; \
			test "$$rc" = 1; grep -Fq 'strcmp(line, expected)' error; \
		done; mv saved "$$file"; \
	done; \
	echo 'PASS six-board UART normal, loss, rejected result, retry and four transcript mutations'

# Replay the public signed captures without boot credentials or QEMU.
.PHONY: qualification-cm5-tile-responses-replay
qualification-cm5-tile-responses-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-response-revoke/links.tar.gz -C "$$work"; \
	for mode in $(cm5_response_faults); do \
		cd "$$work/$$mode/normal"; timeout -k 2 15 ../../run --verify normal; \
		cd "../$$mode"; timeout -k 2 15 ../../run --verify "$$mode"; \
		cp board-2.log original; cp link-2.pcap packet; \
		for change in reason revoke timeout packet; do \
			cp original board-2.log; cp packet link-2.pcap; \
			case "$$change" in \
				reason) sed -i 's/FAIL .*/FAIL tile payload/' board-2.log;; \
				revoke) sed -i '/^CM5_FAILED_TILE_REVOKED/d' board-2.log;; \
				timeout) sed -i '/^CM5_FAILED_TILE_REVOKED/i CM5_TIMEOUT_REAPED 125000000' board-2.log;; \
				packet) truncate -s -1 link-2.pcap;; \
			esac; \
			rc=0; timeout -k 2 15 ../../run --verify "$$mode" 2>error || rc=$$?; \
			test "$$rc" = 1; printf '%s %s ' "$$mode" "$$change"; cat error; \
		done; \
		cp original board-2.log; cp packet link-2.pcap; \
		timeout -k 2 15 ../../run --verify "$$mode"; \
	done

.PHONY: qualification-cm5-tile-excess-replay
qualification-cm5-tile-excess-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_CHECK_BUDGET -idirafter platform/include -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-budget-refusal/links.tar.gz -C "$$work"; \
	cd "$$work"; (cd normal && timeout -k 2 15 ../run --verify normal); \
	(cd partial; rc=0; timeout -k 2 15 ../run --verify startup 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F 'access(name' error); \
	(cd startup; timeout -k 2 15 ../run --verify startup; \
		cp ../normal/public-0.bin public-0.bin; rc=0; \
		timeout -k 2 15 ../run --verify startup 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F 'access(name' error; rm public-0.bin; \
		printf x >>link-5.pcap; rc=0; timeout -k 2 15 ../run --verify startup 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F 'fgetc(wire)' error); \
	cd excess; timeout -k 2 15 ../run --verify excess; cp board-2.log original; \
	last=$$(grep '^tile-sc ' original | tail -1 | cut -d' ' -f2); \
	for change in below earlier reason revoke; do \
		case "$$change" in \
			below) edit="s/^tile-sc $$last [0-9]* /tile-sc $$last 1 /"; check='charged >';; \
			earlier) edit='s/^tile-sc 1 .*/tile-sc 1 100000 12500000/'; check='charged <=';; \
			reason) edit='s/FAIL tile CPU allowance/FAIL tile RAM allowance/'; check='!memcmp(buf, suffix';; \
			revoke) edit='/^CM5_FAILED_TILE_REVOKED/d'; check='CM5_FAILED_TILE_REVOKED';; \
		esac; \
		sed "$$edit" original >board-2.log; rc=0; \
		timeout -k 2 15 ../run --verify excess 2>error || rc=$$?; test "$$rc" = 1; \
		grep -F "$$check" error; \
	done; \
	cp original board-2.log; timeout -k 2 15 ../run --verify excess

.PHONY: qualification-cm5-native-budget-replay
qualification-cm5-native-budget-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	for reader in historical budget; do \
		flags=; test "$$reader" = historical || flags=-DCM5_CHECK_BUDGET; \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
			$$flags -idirafter platform/include -idirafter kernel/agentos-root-task/include \
			tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/$$reader"; \
	done; \
	tar -xzf docs/qualification/dec28/cm5-native-budget/links.tar.gz -C "$$work"; \
	cd "$$work"; \
	(cd fresh/normal && timeout -k 2 15 ../../historical --verify normal); \
	sed -i 's/^fresh-sc /tile-sc /' fresh/normal/board-?.log; \
	(cd fresh/normal; rc=0; timeout -k 2 15 ../../budget --verify normal 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F 'charged <=' error); \
	for trial in pilot yield short final; do \
		(cd "$$trial/normal" && timeout -k 2 15 ../../budget --verify normal); \
	done; \
	cd final/stalled; timeout -k 2 15 ../../budget --verify stalled; cp board-2.log original; \
	for change in missing extra order excess impossible zero; do \
		case "$$change" in \
			missing) edit='/^tile-sc 22 /d';; \
			extra) edit='/^tile-sc 22 /p';; \
			order) edit='s/^tile-sc 2 /tile-sc 3 /';; \
			excess) edit='s/^tile-sc 22 [0-9]* /tile-sc 22 500000 /';; \
			impossible) edit='s/^tile-sc 22 .*/tile-sc 22 1 1/';; \
			zero) edit='s/^tile-sc 22 [0-9]* /tile-sc 22 0 /';; \
		esac; \
		sed "$$edit" original >board-2.log; rc=0; \
		timeout -k 2 15 ../../budget --verify stalled 2>error || rc=$$?; test "$$rc" = 1; \
		echo "Rejected $$change"; cat error; \
	done; \
	cp original board-2.log; timeout -k 2 15 ../../budget --verify stalled

.PHONY: qualification-cm5-tile-timeout-replay
qualification-cm5-tile-timeout-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	tar -xzf docs/qualification/dec28/cm5-child-deadline/links.tar.gz -C "$$work"; \
	cd "$$work"; (cd normal && timeout -k 2 15 ../run --verify normal); \
	cd stalled; timeout -k 2 15 ../run --verify stalled; \
	cp board-2.log original; \
	for change in early late missing replay; do \
		case "$$change" in \
			early) sed 's/^CM5_TIMEOUT_REAPED .*/CM5_TIMEOUT_REAPED 124999999/' original >board-2.log;; \
			late) sed 's/^CM5_TIMEOUT_REAPED .*/CM5_TIMEOUT_REAPED 187500001/' original >board-2.log;; \
			missing) sed '/^CM5_FAILED_TILE_REVOKED/d' original >board-2.log;; \
			replay) sed '/^CM5_TIMEOUT_REAPED/p' original >board-2.log;; \
		esac; \
		rc=0; timeout -k 2 15 ../run --verify stalled 2>error || rc=$$?; test "$$rc" = 1; \
		cat error; \
	done; \
	cp original board-2.log; \
	rc=0; timeout -k 2 15 ../run --verify child 2>error || rc=$$?; test "$$rc" = 1; \
	grep -Fq CM5_TIMEOUT_REAPED error; \
	timeout -k 2 15 ../run --verify stalled

.PHONY: qualification-cm5-tile-retry-replay
qualification-cm5-tile-retry-replay: test-cm5-link-ranges
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	dir=docs/qualification/dec28/cm5-tile-reply; \
	tar -xzf "$$dir/repeats.tar.gz" -C "$$work"; \
	for mode in normal child; do \
		mkdir -p "$$work/silent/$$mode"; tar -xzf "$$dir/silent-$$mode.tar.gz" -C "$$work/silent/$$mode"; \
	done; \
	for mode in normal child quorum; do \
		mkdir "$$work/$$mode"; tar -xzf "$$dir/$$mode.tar.gz" -C "$$work/$$mode"; \
	done; \
	for variant in diagnostic bound; do \
		flags=; test "$$variant" != bound || flags=-DCM5_STENCIL_PROBE; \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror -DCM5_RANGE_PROBE -DCM5_ETHERNET -DCM5_AUTH $$flags \
			-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/$$variant"; \
	done; \
	cd "$$work"; (cd quorum && timeout -k 2 15 ../bound --verify-bound normal); \
	for trial in 3 4 5 6 7; do \
		(cd "trial-$$trial/normal" && timeout -k 2 15 ../../diagnostic --verify normal); \
		(cd "trial-$$trial/child" && timeout -k 2 15 ../../diagnostic --verify child); \
	done; \
	(cd silent/normal && timeout -k 2 15 ../../diagnostic --verify normal); \
	(cd silent/child; timeout -k 2 15 ../../diagnostic --verify silent; \
		rc=0; timeout -k 2 15 ../../diagnostic --verify child 2>error || rc=$$?; \
		test "$$rc" = 1; grep -Fq CM5_FAILED_TILE_REVOKED error); \
	(cd normal && timeout -k 2 15 ../diagnostic --verify normal); \
	cd child; timeout -k 2 15 ../diagnostic --verify child; \
	rc=0; timeout -k 2 15 ../diagnostic --verify silent 2>error || rc=$$?; \
	test "$$rc" = 1; grep -Fq CM5_FAILED_TILE_REVOKED error; \
	for change in short extra missing suffix signature; do \
		case "$$change" in \
			short) file=link-2.pcap; cp "$$file" saved; truncate -s -1 "$$file"; reason='fread(body';; \
			extra) file=link-2.pcap; cp "$$file" saved; tail -c 1 saved >>"$$file"; reason='fgetc(f)';; \
			missing) file=board-2.log; cp "$$file" saved; sed '/FAIL tile payload/d' saved >"$$file"; reason='== failed';; \
			suffix) file=board-2.log; cp "$$file" saved; sed 's/FAIL tile payload/FAIL tile payloadX/' saved >"$$file"; reason='fgetc(f)';; \
			signature) file=link-2.pcap; cp "$$file" saved; truncate -s -64 "$$file"; \
				tail -c 64 link-0.pcap >>"$$file"; reason='link_valid(peers.board';; \
		esac; \
		rc=0; timeout -k 2 15 ../diagnostic --verify child 2>error || rc=$$?; \
		test "$$rc" = 1; cat error; grep -Fq "$$reason" error; mv saved "$$file"; \
	done; echo 'Verified signed retry, silent timeout, controls, mode separation and five altered captures.'

.PHONY: qualification-cm5-signed-value-replay
qualification-cm5-signed-value-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_ETHERNET -DCM5_AUTH \
		-DCM5_RANGE_PROBE -idirafter kernel/agentos-root-task/include \
		tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	dir=docs/qualification/dec28/cm5-signed-value; \
	for mode in normal wrong; do \
		mkdir -p "$$work/clean/$$mode"; tar -xzf "$$dir/clean-$$mode.tar.gz" -C "$$work/clean/$$mode"; \
		(cd "$$work/clean/$$mode"; timeout -k 2 15 ../../run --verify "$$mode"); \
	done; \
	for mode in before normal wrong; do \
		mkdir "$$work/$$mode"; tar -xzf "$$dir/$$mode.tar.gz" -C "$$work/$$mode"; \
	done; \
	cd "$$work"; (cd before && timeout -k 2 15 ../run --verify-before-value); \
	(cd normal && timeout -k 2 15 ../run --verify normal); \
	cd wrong; timeout -k 2 15 ../run --verify wrong; \
	for file in worker-2.log link-2.pcap public-2.bin; do \
		cp "$$file" saved; \
		case "$$file" in \
			*.log) reason='rejected result'; sed 's/rejected result 2 5 192 96/completed 2 5 192 96 0/' saved >"$$file";; \
			*.pcap) reason='fread(body'; truncate -s -1 "$$file";; \
			*.bin) reason='link_valid(peers.board'; head -c 32 saved >"$$file"; tail -c 32 ../clean/wrong/public-2.bin >>"$$file";; \
		esac; \
		rc=0; timeout -k 2 15 ../run --verify wrong 2>error || rc=$$?; \
		test "$$rc" = 1; grep -F "$$reason" error; echo "rejected edited $$file"; \
		mv saved "$$file"; \
	done; timeout -k 2 15 ../run --verify wrong; echo 'signed tile retry verified'

.PHONY: qualification-cm5-parent-probes-replay
qualification-cm5-parent-probes-replay:
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	tar -xzf docs/qualification/dec26/cm5-parent-ranges/probes.tar.gz -C "$$work"; \
	for probe in 1 2 3 4 5 6 7 8 9 10; do \
		$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) -DCM5_ETHERNET -DCM5_AUTH \
			-DCM5_RANGE_PROBE -DCM5_NET_PROBE=$$probe -idirafter kernel/agentos-root-task/include \
			tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
		(cd "$$work/$$probe/native-auth/normal"; timeout -k 2 15 "$$work/run" --verify normal); \
		printf '{"probe":%d,"boards":6,"verified":true}\n' "$$probe"; \
	done

CM5_SIGNED_REPLAYS = qualification-cm5-unacked-replay qualification-cm5-idle-replay qualification-cm5-padding-replay \
	qualification-cm5-ranges-replay qualification-cm5-parent-ranges-replay
.PHONY: $(CM5_SIGNED_REPLAYS)
qualification-cm5-parent-ranges-replay qualification-cm5-padding-replay: private CM5_PARENT_CHECK = -DCM5_RANGE_PROBE
$(CM5_SIGNED_REPLAYS):
	@set -eu; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror $(CM5_REPLAY_FLAGS) $(CM5_PARENT_CHECK) -DCM5_ETHERNET -DCM5_AUTH \
		-idirafter kernel/agentos-root-task/include tools/cm5-pool/test_native_pool.c -lcrypto -o "$$work/run"; \
	dir=docs/qualification/dec26/$(patsubst qualification-%-replay,%,$@); \
	if test "$@" = qualification-cm5-padding-replay; then \
		mkdir "$$work/before"; tar -xzf "$$dir/before.tar.gz" -C "$$work/before"; \
		(cd "$$work/before"; timeout -k 2 15 ../run --verify-before-padding); \
		mkdir "$$work/dirty"; tar -xzf "$$dir/dirty.tar.gz" -C "$$work/dirty"; \
		(cd "$$work/dirty"; timeout -k 2 15 ../run --verify-dirty-response); \
	fi; \
	if test "$@" = qualification-cm5-parent-ranges-replay; then \
		mkdir "$$work/before"; tar -xzf "$$dir/before.tar.gz" -C "$$work/before"; \
		(cd "$$work/before/normal"; timeout -k 2 15 ../../run --verify-before-overlap); \
	fi; \
	tar -xzf "$$dir/receipts.tar.gz" -C "$$work"; \
	cd "$$work"; \
	for mode in normal loss unacked $(if $(filter %-ranges-replay qualification-cm5-padding-replay,$@),requests) $(if $(filter qualification-cm5-padding-replay,$@),padding); do \
		(cd "$$mode"; timeout -k 2 15 ../run --verify "$$mode"); \
		printf '{"case":"%s","verified":true}\n' "$$mode"; \
	done; \
	if test "$@" = qualification-cm5-padding-replay; then \
		for kind in tile end; do \
			cp padding/worker-0.log saved; sed -i "/^$$kind padding denied/d" padding/worker-0.log; \
			rc=0; (cd padding; timeout -k 2 15 ../run --verify padding) >error 2>&1 || rc=$$?; \
			test "$$rc" = 1 && grep -Fq "$$kind padding denied" error || exit 1; \
			mv saved padding/worker-0.log; \
			printf '{"missing_%s_padding_refusal_rejected":true}\n' "$$kind"; \
		done; \
	fi; \
	if test "$@" = qualification-cm5-parent-ranges-replay; then \
		sed -i '/^overlap denied/d' normal/worker-0.log; \
		rc=0; (cd normal; timeout -k 2 15 ../run --verify normal) >error 2>&1 || rc=$$?; \
		test "$$rc" = 1 && grep -Fq 'overlap denied' error || exit 1; \
		printf '{"missing_overlap_refusal_rejected":true}\n'; \
	fi; \
	if test -n "$(filter %-ranges-replay,$@)"; then \
		cp requests/link-2.pcap saved; printf x >>requests/link-2.pcap; \
		rc=0; (cd requests; timeout -k 2 15 ../run --verify requests) >error 2>&1 || rc=$$?; \
		test "$$rc" = 1 && grep -Fq 'fgetc(f) == EOF' error || exit 1; \
		mv saved requests/link-2.pcap; \
		sed -i '/^rejected request /d' requests/worker-3.log; \
		rc=0; (cd requests; timeout -k 2 15 ../run --verify requests) >error 2>&1 || rc=$$?; \
		test "$$rc" = 1 && grep -Fq 'matches(log, receipt)' error || exit 1; \
		printf '{"missing_refusal_rejected":true,"trailing_wire_byte_rejected":true}\n'; \
	fi; \
	cd unacked; cp root.log original; \
	sed '/^{"map":5,/s/"completed":\[[^]]*\]/"completed":[0,0,24,0,0,0]/' original >root.log; \
	rc=0; timeout -k 2 15 ../run --verify unacked >error 2>&1 || rc=$$?; \
	test "$$rc" = 1 && grep -Fq '!strcmp(line, expected)' error || exit 1; \
	mv original root.log; \
	sed -i '/^uncredited /d' worker-2.log; \
	rc=0; timeout -k 2 15 ../run --verify unacked >error 2>&1 || rc=$$?; \
	test "$$rc" = 1 && grep -Fq 'AOS_LINK_RESULT) == total' error || exit 1; \
	printf '{"altered_credit_rejected":true,"missing_execution_rejected":true}\n'

.PHONY: build-cm5-local-run test-cm5-cleanup
build-cm5-local-run:
	@mkdir -p "$(CM5_LAB)"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror tools/cm5-pool/local_run.c -o "$(CM5_LAB)/local-run"

test-cm5-cleanup: build-cm5-local-run
	@set -eu; run="$(CM5_LAB)/local-run"; log="$(CM5_LAB)/cleanup.log"; rc=0; \
	"$$run" /usr/bin/timeout -s KILL 3 $(CM5_MPI) -n 6 "$$run" --stall >"$$log" 2>&1 || rc=$$?; \
	cat "$$log"; echo "timeout rc=$$rc"; case $$rc in 124|137) ;; *) exit 1;; esac; test "$$(grep -c '^detached ' "$$log")" = 6; \
	grep -Eq '^reaped ([6-9]|[1-9][0-9]+) descendants, none remain$$' "$$log"
	@set -eu; run="$(CM5_LAB)/local-run"; rc=0; \
	"$$run" "$$run" --orphan || rc=$$?; test "$$rc" = 125

.PHONY: qualification-arm-installed
qualification-arm-installed: test-management-uart test-management-node
	cargo test --locked --offline -p xtask --test management -- --exact installed_arm::disk_identity
	ARM_INSTALLED_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact arm_same_disk --nocapture

.PHONY: qualification-management-reboot-replay
qualification-management-reboot-replay:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management reboot::replay -- --exact --nocapture

.PHONY: qualification-installed-pair
qualification-installed-pair: test-management-uart test-management-node
	cargo test --locked --offline -p xtask --test management -- --exact installed_arm::disk_identity
	INSTALLED_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pair::concurrent --nocapture

.PHONY: qualification-installed-pair-replay
qualification-installed-pair-replay:
	timeout -k 5 90 cargo test --locked --offline -p xtask --test management installed_pair::replay -- --exact --nocapture

.PHONY: management-place test-management-place
management-place:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- arm-progress

test-management-place:
	cargo test --locked --offline -p xtask --bin agentos-place

qualification-installed-pair: test-management-place

.PHONY: qualification-placement-replay
qualification-placement-replay:
	timeout -k 5 90 cargo test --locked --offline -p xtask --test management installed_pair::placement_replay -- --exact --nocapture

.PHONY: qualification-pc99-admit
qualification-pc99-admit:
	cargo xtask qualify pc99-admit

.PHONY: qualification-management-history
qualification-management-history: test-management-pc test-management-node test-management-place
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::manager_loss --nocapture

.PHONY: qualification-management-pc-reconcile
qualification-management-pc-reconcile: test-management-pc test-management-node test-management-place
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::discarded --nocapture

.PHONY: management-journal-list
management-journal-list:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- journal-list

.PHONY: management-history-arm management-history-pc
management-history-arm:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- arm-history
management-history-pc:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- pc99-history

.PHONY: management-reconcile-arm
management-reconcile-arm:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- arm-reconcile

.PHONY: management-reconcile-pc
management-reconcile-pc:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- pc99-reconcile

.PHONY: management-place-pc qualification-management-pc
management-place-pc:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- pc99-survivor

qualification-management-pc: test-management-pc test-management-node test-management-place
	timeout -k 5 90 cargo test --locked --offline -p xtask --test management installed_pc::replacement_is_not_an_install -- --exact
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::both --nocapture

.PHONY: qualification-pc99-admit-skip
qualification-pc99-admit-skip:
	cargo xtask qualify pc99-admit-skip

.PHONY: test-management-pc
test-management-pc:
	@set -eu; dir=$$(mktemp -d); trap 'rm -f "$$dir/test-pc"; rmdir "$$dir"' EXIT; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -Ikernel/agentos-root-task/include/contracts tools/management/test_pc.c -o "$$dir/test-pc"; \
	(cd "$$dir" && ./test-pc)

.PHONY: qualification-management-pc-replay
qualification-management-pc-replay:
	timeout -k 5 90 cargo test --locked --offline -p xtask --test management installed_pc::paired_admission_replay -- --exact --nocapture

# Preserve build logs even on failure. The installed test independently
# checks the disk pin, writer output and identity of both installed files.
.PHONY: qualification-pc-arm
qualification-pc-arm:
	@set -eu; umask 077; out=$$(mktemp -d /var/tmp/agentos-pc-arm.XXXXXXXX); \
	echo "PC and Arm evidence: $$out"; \
	for suite in pc99-admit pc99-admit-skip pc99-survive; do \
		log="$$out/$$suite.log"; rc=0; \
		timeout -k 10 540 $(MAKE) GUEST_OS=none "qualification-$$suite" >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$out/$$suite.rc"; cat "$$log"; test "$$rc" = 0 || exit "$$rc"; \
	done; \
	test "$$(grep -c '^Qualification evidence: ' "$$out/pc99-admit.log")" = 1; \
	source_dir=$$(sed -n 's/^Qualification evidence: //p' "$$out/pc99-admit.log"); \
	test -n "$$source_dir"; rc=0; \
	PC99_ADMIT_DISK="$$source_dir/agentos-pc99.raw" MGMT_RESULT="$$out/pair" \
		timeout -k 15 900 $(MAKE) GUEST_OS=none qualification-management-pc >"$$out/pair.log" 2>&1 || rc=$$?; \
	echo "$$rc" >"$$out/pair.rc"; cat "$$out/pair.log"; exit "$$rc"

.PHONY: qualification-trace-status-edges-probe
qualification-trace-status-edges-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		docs/qualification/dec31/trace-status-edges/probe.c -o "$$SCHED_WORK/edges.so"

.PHONY: qualification-trace-status-edges-replay
qualification-trace-status-edges-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-status-edges
qualification-trace-status-edges-replay: BATCH_REPLAY := budget::residency::admission::release::status_edges::replay

.PHONY: qualification-trace-unblock-replay qualification-trace-unblock-screen
qualification-trace-unblock-screen: export UNBLOCK_SCREEN := 1
qualification-trace-unblock-replay qualification-trace-unblock-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-unblock
qualification-trace-unblock-replay qualification-trace-unblock-screen: BATCH_REPLAY := budget::residency::admission::release::unblock::replay
qualification-trace-unblock-replay qualification-trace-unblock-screen: test-trace-group

.PHONY: qualification-trace-queue-edges-probe
qualification-trace-queue-edges-probe:
	@test -n "$$SCHED_WORK"
	(cd "$$SCHED_WORK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256")
	(cd "$$SEL4_SDK" && sha256sum --strict -c "$(CURDIR)/docs/qualification/dec24/trace-scheduler/kernel.sha256")
	gzip -dc docs/qualification/dec31/trace-queue-edges/probe.patch.gz | patch -s --fuzz=0 -o "$$SCHED_WORK/queue.c" docs/qualification/dec31/trace-status-edges/probe.c
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		"$$SCHED_WORK/queue.c" -o "$$SCHED_WORK/queue.so"

.PHONY: qualification-trace-queue-edges-replay
qualification-trace-queue-edges-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-queue-edges
qualification-trace-queue-edges-replay: BATCH_REPLAY := budget::residency::admission::release::status_edges::queue::replay

.PHONY: qualification-trace-budget-edges-probe
qualification-trace-budget-edges-probe: qualification-trace-queue-edges-probe
	gzip -dc docs/qualification/dec31/trace-budget-edges/budget.patch.gz | patch -s --fuzz=0 -o "$$SCHED_WORK/budget.c" "$$SCHED_WORK/queue.c"
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -shared -fPIC -I"$$SCHED_WORK" $$(pkg-config --cflags glib-2.0) \
		"$$SCHED_WORK/budget.c" -o "$$SCHED_WORK/budget.so"

.PHONY: qualification-trace-budget-edges-replay
qualification-trace-budget-edges-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-budget-edges
qualification-trace-budget-edges-replay: BATCH_REPLAY := budget::residency::admission::release::status_edges::queue::budget::replay
.PHONY: qualification-trace-refill-pair-replay qualification-trace-refill-pair-screen
qualification-trace-refill-pair-screen: export RATIO_SCREEN := 1
qualification-trace-refill-pair-replay qualification-trace-refill-pair-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-refill-pair
qualification-trace-refill-pair-replay qualification-trace-refill-pair-screen: BATCH_REPLAY := budget::residency::admission::release::status_edges::queue::budget::refill_pair::replay
qualification-trace-refill-pair-replay qualification-trace-refill-pair-screen: test-trace-group
.PHONY: qualification-trace-serial10-replay qualification-trace-serial10-screen
qualification-trace-serial10-screen: export SERIAL10_SCREEN := 1
qualification-trace-serial10-replay qualification-trace-serial10-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-serial10
qualification-trace-serial10-replay qualification-trace-serial10-screen: BATCH_REPLAY := budget::residency::admission::release::status_edges::queue::budget::refill_pair::serial10
qualification-trace-serial10-replay qualification-trace-serial10-screen: test-trace-group
.PHONY: qualification-trace-pair-words-replay qualification-trace-pair-words-screen
qualification-trace-pair-words-screen: export PAIR_WORDS_SCREEN := 1
qualification-trace-pair-words-replay qualification-trace-pair-words-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-pair-words
qualification-trace-pair-words-replay qualification-trace-pair-words-screen: BATCH_REPLAY := budget::residency::admission::release::pair_words

.PHONY: build-cm5-reserve test-cm5-reserve
build-cm5-reserve:
	cargo build --locked --offline -p xtask --bin agentos-cm5-reserve
test-cm5-reserve: build-cm5-reserve
	cargo test --locked --offline -p xtask --lib cm5_reservation::
	cargo test --locked --offline -p xtask --test cm5_reserve

# Private mixed fleet only. A successful fence mutation loses its client
# reply on both the original and the eighth successor. Verify the public
# CLI against the exact transactions and separately obtained observations.
.PHONY: qualification-cm5-fleet-fence-cut
qualification-cm5-fleet-fence-cut: build-cm5-reserve
	@set -eu; umask 077; mkdir -p "$(CM5_LAB)"; \
	lab=$$(mktemp -d "$(abspath $(CM5_LAB))/cut.XXXXXXXX"); echo "Fence lab: $$lab"; \
	$(MAKE) GUEST_OS=none qualification-cm5-fleet-restart-eight CM5_LAB="$$lab" CM5_FENCE_CUT=1; \
	tool=_build/cargo/debug/agentos-cm5-reserve; dir="$$lab/restart"; \
	for role in original resumed; do \
	    case $$role in original) suffix=; input=reservation.json; idcmd=id;; \
	      resumed) suffix=-resumed; input=unstarted.json-8; idcmd=handoff-id;; esac; \
	    id=$$("$$tool" "$$idcmd" <"$$dir/$$input"); \
	    for op in record inspect; do \
	        case $$op in record) stem=fence-$$role;; inspect) stem=read-$$role-fence;; esac; \
	        "$$tool" "$$op-fence$$suffix" <"$$dir/$$input" >"$$lab/$$stem.cli"; \
	        cmp "$$lab/$$stem.cli" "$$dir/$$stem.txn"; \
	    done; \
	    check=check-inspect-fence$$suffix; \
	    if "$$tool" "$$check" "$$dir/fence-$$role.log" <"$$dir/$$input" >"$$lab/$$role.empty" 2>"$$lab/$$role.err"; then exit 1; fi; \
	    test ! -s "$$lab/$$role.empty"; grep -Fx 'Error: unconfirmed fence record' "$$lab/$$role.err"; \
	    "$$tool" "$$check" "$$dir/read-$$role-fence.log" <"$$dir/$$input" >"$$lab/$$role.observed"; \
	    printf 'observed-fence-record %s\n' "$$id" | cmp - "$$lab/$$role.observed"; \
	    jq -Rse --arg id "$$id" --arg role "fence-$$role" \
	        '[split("\n")[] | fromjson? | objects | select(.fence_cut==$$role)] | length==1 and (.[0] | .exit==1 and .observed==$$id and .stdout_bytes==0 and .withheld_bytes>0)' "$$lab/quorum.log"; \
	done; echo "PASS: both CM5 fence replies lost after commit and reconciled"

.PHONY: test-trace-prefix qualification-trace-prefix-replay qualification-trace-prefix-screen
test-trace-prefix: private PEER_VARIANT := prefix
test-trace-inline: private PEER_VARIANT := inline
test-trace-prefix test-trace-inline:
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	src=docs/qualification/dec31/trace-$(PEER_VARIANT); \
	gzip -dc "$$src/trial.patch.gz" >"$$dir/change"; \
	sed -n '/^+\/\/ SPDX-License-Identifier: BSD-2-Clause/,/^ /s/^+//p' "$$dir/change" >"$$dir/peer_append.h"; \
	cmp "$$src/peer_append.h" "$$dir/peer_append.h"; \
	$(CC) -std=c11 -O2 -Wall -Wextra -Werror -UNDEBUG $(PEER_CHECK_FLAGS) \
		-idirafter kernel/agentos-root-task/include -I platform/include -I "$$dir" tests/platform/test_peer_append.c -o "$$dir/test"; \
	"$$dir/test"
qualification-trace-prefix-screen: export PREFIX_SCREEN := 1
qualification-trace-prefix-replay qualification-trace-prefix-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-prefix
qualification-trace-prefix-replay qualification-trace-prefix-screen: BATCH_REPLAY := budget::residency::admission::release::prefix
qualification-trace-prefix-replay qualification-trace-prefix-screen: test-trace-group test-trace-prefix

.PHONY: test-trace-inline qualification-trace-inline-replay qualification-trace-inline-screen
qualification-trace-inline-screen: export INLINE_SCREEN := 1
qualification-trace-inline-replay qualification-trace-inline-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-inline
qualification-trace-inline-replay qualification-trace-inline-screen: BATCH_REPLAY := budget::residency::admission::release::inline_writer
qualification-trace-inline-replay qualification-trace-inline-screen: test-trace-group test-trace-prefix test-trace-inline

.PHONY: qualification-trace-retry-ranks-replay
qualification-trace-retry-ranks-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31
qualification-trace-retry-ranks-replay: BATCH_REPLAY := budget::residency::admission::release::status_edges::queue::budget::ranks::replay

.PHONY: qualification-trace-four-replay qualification-trace-four-screen
qualification-trace-four-screen: export FOUR_SCREEN := 1
qualification-trace-four-replay qualification-trace-four-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-four
qualification-trace-four-replay qualification-trace-four-screen: BATCH_REPLAY := budget::residency::admission::release::four_calls
qualification-trace-four-replay qualification-trace-four-screen: test-trace-group test-trace-prefix test-trace-four

.PHONY: test-trace-four
test-trace-four: test-trace-inline
	@set -eu; dir=$$(mktemp -d); trap 'rm -rf "$$dir"' EXIT; \
	parent=tests/child-spawn/parent_pd.c; drain=services/log-drain/log_drain.c; \
	for v in inline four; do \
		mkdir -p "$$dir/$$v/tests/child-spawn" "$$dir/$$v/services/log-drain"; \
		cp "$$parent" "$$dir/$$v/$$parent"; cp "$$drain" "$$dir/$$v/$$drain"; \
		gzip -dc "docs/qualification/dec31/trace-$$v/trial.patch.gz" >"$$dir/change"; \
		patch --batch --fuzz=0 -s -d "$$dir/$$v" -p1 <"$$dir/change"; \
	done; \
	cmp "$$dir/inline/$$drain" "$$dir/four/$$drain"; \
	test "$$(grep -Fc 'for (unsigned i = 0; i < AOS_CHILD_BATCH_SIZE; ++i) {' "$$dir/inline/$$parent")" = 1; \
	sed '/for (unsigned i = 0; i < AOS_CHILD_BATCH_SIZE; ++i) {/i\#pragma clang loop unroll_count(4)' "$$dir/inline/$$parent" >"$$dir/expected"; \
	cmp "$$dir/expected" "$$dir/four/$$parent"

.PHONY: qualification-trace-serial37-replay qualification-trace-serial37-screen
qualification-trace-serial37-screen: export SERIAL37_SCREEN := 1
qualification-trace-serial37-replay qualification-trace-serial37-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-serial37
qualification-trace-serial37-replay qualification-trace-serial37-screen: BATCH_REPLAY := budget::residency::admission::release::serial37::rotation

.PHONY: test-trace-serial37
test-trace-serial37:
	@set -eu; dir=docs/qualification/dec31; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-asymmetric/asym.patch.gz" >"$$work/control"; \
	gzip -dc "$$dir/trace-serial37/trial.patch.gz" >"$$work/candidate"; \
	sed '/^+/s|1000/25000|1480/37000|g; /^+/s/ ? 1000u :/ ? 1480u :/g; /^+/s/ ? 25000u :/ ? 37000u :/g' "$$work/control" >"$$work/expected"; \
	cmp "$$work/expected" "$$work/candidate"; \
	test "$$(grep -c '^+.*1480' "$$work/candidate")" = 4; \
	test "$$(grep -c '^+.*37000' "$$work/candidate")" = 4; \
	echo "PASS: serial budget, period, binding checks and marker only"
qualification-trace-serial37-replay qualification-trace-serial37-screen: test-trace-serial37

.PHONY: management-pack-display
management-pack-display:
	@/usr/bin/timeout -k 3 45 cargo run --locked --offline -q -p xtask --bin agentos-console -- --pack-display

.PHONY: management-send-display management-extract-display qualification-management-display
management-send-display:
	@timeout -k 3 45 cargo run --locked --offline -q -p xtask --bin agentos-console -- --send-display
management-extract-display:
	@cargo run --locked --offline -q -p xtask --bin agentos-console -- --extract-display
qualification-management-display:
	timeout -k 10 300 cargo test --locked --offline -p xtask --test management -- --ignored --exact display::live --nocapture

.PHONY: qualification-management-display-install
qualification-management-display-install:
	timeout -k 10 520 cargo test --locked --offline -p xtask --test management -- --ignored --exact display::installed --nocapture

.PHONY: test-management-display
test-management-display:
	timeout -k 5 90 cargo test --locked --offline -p xtask --bin agentos-console --test management display

.PHONY: qualification-management-pc-timeout
qualification-management-pc-timeout: test-management-pc test-management-node test-management-place
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::timeout --nocapture

.PHONY: qualification-management-pc-absent
qualification-management-pc-absent: test-management-pc test-management-place
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 100 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::absent --nocapture

.PHONY: qualification-management-pc-single
qualification-management-pc-single: test-management-pc test-management-node test-management-place
	PC_PAIR_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 10 650 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::single_tcg --nocapture

.PHONY: qualification-management-pc-single-screen
qualification-management-pc-single-screen:
	timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact installed_pc::single_screen --nocapture

.PHONY: qualification-management-late
qualification-management-late:
	MGMT_RESULT="$${MGMT_RESULT:?set MGMT_RESULT}" timeout -k 5 100 cargo test --locked --offline -p xtask --test management -- --ignored --exact reboot::fragments --nocapture

.PHONY: installer-drivers test-installer-drivers
installer-drivers:
	$(MAKE) -C tools/management installer-drivers

test-installer-drivers:
	$(MAKE) -C tools/management test-installer-drivers

.PHONY: install-media
install-media:
	cargo xtask install-media

.PHONY: media-writer test-media-writer
.PHONY: media-readback
media-readback:
	mkdir -p _build/tools
	$(CC) -Wall -Wextra -Werror -O2 -DAOS_READBACK tools/media-writer/writer.c -o _build/tools/agentos-readback -lcrypto

media-writer:
	mkdir -p _build/tools
	$(CC) -Wall -Wextra -Werror -O2 tools/media-writer/writer.c -o _build/tools/agentos-write -lcrypto -lzstd

# Only a new private file is attached as a writable drive.
.PHONY: test-keyboard-usb-install test-control-usb-readback test-control-usb-install test-ssh-usb-install
test-media-writer test-control-usb-readback test-control-usb-install test-ssh-usb-install test-keyboard-usb-install: media-writer media-readback
	@set -eu; umask 077; \
	lab=$$(mktemp -d /var/tmp/agentos-usb.XXXXXXXX); echo "Evidence: $$lab"; \
	writes='changed hidden split cancel fixed nonblank digest capacity io pc99 pi5b'; \
	reads='pc99 pi5b serial stale wrong-size fixed damaged'; \
	setup=; install=; writer=_build/tools/agentos-write; checker=_build/tools/agentos-readback; writer_ram=1536; deadline=45; \
	case "$@" in \
	  test-keyboard-usb-install) setup=keyboard; \
	    : "$${BOOT_RECEIPT:?}" "$${PI_READER:?}" "$${SETUP_BYTES:?}"; \
	    make GUEST_OS=none PRIVATE_OUT="$$lab/tools" export-media-preparation; \
	    make GUEST_OS=none PRIVATE_OUT="$$lab/writer" export-setup-writer; \
	    mkdir "$$lab/kit"; tar -xf "$$lab/tools/preparation.tar" -C "$$lab/kit"; \
	    tar -xf "$$lab/writer/writer.tar" -C "$$lab/writer"; \
	    (cd "$$lab/kit" && sha256sum --strict -c SHA256SUMS); \
	    (cd "$$lab/writer" && sha256sum --strict -c SHA256SUMS); \
	    writer="$$lab/writer/agentos-write"; checker="$$lab/kit/agentos-readback"; \
	    input="$$lab/setup.raw"; \
	    "$$lab/kit/agentos-media" --setup-bytes "$$SETUP_BYTES" unpack "$$TRANSFER_DIR" "$$TRANSFER_SHA256" \
	      "$$PC99_BYTES" "$$PI5B_BYTES" setup "$$input" >"$$lab/setup.json"; \
	    pin=$$(jq -er 'select(.diagnostic_only and .published=="setup") | .setup' "$$lab/setup.json");; \
	  test-control-usb-readback) setup=control;; \
	  test-control-usb-install) setup=control; install=test-pi-control-menu-targets;; \
	  test-ssh-usb-install) setup=diagnostic; install=test-installer-ssh-menu-targets;; \
	esac; \
	if test -n "$$setup"; then \
	  trap 'rm -f "$$lab/root/raw" "$$lab/initrd" "$$lab/$$setup.raw" "$$lab/damaged.raw"' EXIT; \
	  if test "$$setup" != keyboard; then input=$$SSH_SETUP_RAW; pin=$$SSH_SETUP_SHA256; fi; \
	  writes=$$setup; reads="$$setup damaged"; writer_ram=2048; \
	  size=$${SETUP_BYTES-201327104}; \
	  test -f "$$input" && test ! -L "$$input" && \
	    test "$$(stat -c %s -- "$$input")" = "$$size" && \
	    test "$$size" -ge 134217728 && test "$$size" -le 137438953472 && test "$$((size%512))" = 0 || exit 1; \
	  if test "$$size" -gt 201327104; then deadline=$$((45+45*((size+1073741823)/1073741824))); fi; \
	  src=$$(realpath -- "$$input"); \
	  test "$$(sha256sum "$$src" | cut -c1-64)" = "$$pin" || { echo 'Wrong setup pin'; exit 1; }; \
	else src=$$(realpath "$$BOOT_DISKS"); fi; \
	mkdir -p "$$lab/root/dev" "$$lab/root/sys" "$$lab/root/proc"; \
	cp "$$writer" "$$lab/root/write"; \
	cp "$$checker" "$$lab/root/check"; \
	$(CC) -static -Wall -Wextra -Werror -O2 tools/media-writer/test-init.c -o "$$lab/root/init"; \
	ldd "$$lab/root/write" | awk '/=> \// {print $$3} $$1 ~ /^\// {print $$1}' | \
	  xargs -r cp -L --parents -t "$$lab/root"; \
	zstd -dc "$$USB_MODULE" >"$$lab/root/usb.ko"; \
	kernel=$$(realpath "$$USB_KERNEL"); \
	cd "$$lab"; \
	for scenario in $$writes; do \
	  disk="$$scenario.raw"; board=pc99; review=; removable=on; answer='WRITE AOS-SCRATCH'; want=1; \
	  case $$scenario in \
	    changed) review=CHANGE_RAW=1; marker="raw image changed";; \
	    hidden|split) review="REVIEW=$$scenario"; marker="Stopped: confirmation requires one terminal";; \
	    cancel) answer='WRITE OTHER'; marker='cancelled';; \
	    fixed) removable=off; marker='fixed disk refused';; \
	    nonblank) marker='nonblank disk';; \
	    digest) marker='SHA-256 mismatch';; \
	    capacity) marker='wrong capacity or sector size';; \
	    io) printf '[inject-error]\nevent = "write_aio"\nerrno = "5"\nonce = "off"\nimmediately = "on"\n' >fail.conf; disk="blkdebug:fail.conf:$$scenario.raw"; marker='body flush failed';; \
	    pc99|pi5b) board=$$scenario; marker='Verified full disk SHA-256';want=0;; \
	    control|diagnostic|keyboard) marker='Verified full disk SHA-256'; want=0;; \
	  esac; \
	  if test -n "$$setup"; then image=$$src; bytes=$$size; \
	  else image="$$src/agentos-$$board.raw"; test -f "$$image"; \
	    bytes=$$(stat -c %s "$$image"); test "$$bytes" -le 120000000; fi; \
	  if test "$$scenario" = capacity; then bytes=$$((bytes+512)); fi; \
	  truncate -s "$$bytes" "$$scenario.raw"; \
	  if test "$$scenario" = nonblank; then printf X | dd of="$$scenario.raw" bs=1 seek=$$((bytes-1)) conv=notrunc status=none; fi; \
	  sha256sum "$$scenario.raw" >before; \
	  if test -n "$$setup" && test "$$bytes" -gt 201327104; then \
	    mkdir root/stage; head -c 133169152 "$$image" >root/raw; tail -c 16896 "$$image" >>root/raw; \
	    review="FITTED_BYTES=$$bytes"; printf "%s\n" "$$pin" >root/sha; \
	  else cp "$$image" root/raw; sha256sum root/raw >root/sha; fi; \
	  if test -n "$$setup"; then test "$$(cut -c1-64 root/sha)" = "$$pin"; fi; \
	  if test "$$scenario" = digest; then printf X | dd of=root/raw conv=notrunc status=none; fi; \
	  (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initrd; \
	  : >"$$scenario.log"; \
	  (for tick in $$(seq 1 $$((deadline*10))); do \
	    if grep -qF 'Kernel panic - not syncing:' "$$scenario.log"; then break; fi; \
	    if grep -qF "Enter cancels. Type WRITE AOS-SCRATCH" "$$scenario.log"; then \
	      if test "$$scenario" = changed && ! grep -qF "after target open" "$$scenario.log"; then sleep 0.1; continue; fi; \
	      printf "%s\n" "$$answer"; break; \
	    fi; \
	    if grep -qF "writer-exit=" "$$scenario.log"; then break; fi; \
	    sleep 0.1; \
	  done) | /usr/bin/timeout -k 3 "$$deadline" qemu-system-x86_64 \
	    -enable-kvm -cpu host -m "$$writer_ram" -no-reboot -display none -serial stdio -monitor none -nic none \
	    -kernel "$$kernel" -initrd initrd -append "console=ttyS0 rootfstype=ramfs quiet panic=1 $$review" \
	    -device qemu-xhci -drive if=none,id=target,file="$$disk",format=raw,werror=report \
	    -device usb-storage,drive=target,serial=AOS-SCRATCH,removable=$$removable >"$$scenario.log" 2>&1; \
	  grep -F "$$marker" "$$scenario.log";grep -F "writer-exit=$$want" "$$scenario.log"; \
	  if test $$want = 0; then cmp "$$image" "$$scenario.raw"; else sha256sum -c before; fi; \
	  printf '{"scenario":"%s","passed":true}\n' "$$scenario" >>results.jsonl; \
	done; \
	if test -n "$$setup"; then rm -f root/raw; fi; \
	for scenario in $$reads; do \
	  board=pc99; serial=AOS-SCRATCH; removable=on; extra=; want=1; \
	  test "$$scenario" != pi5b || board=pi5b; \
	  if test -n "$$setup"; then board=$$setup; extra=INSPECT_FIRST=1; sha=$$pin; \
	  else sha=$$(sha256sum "$$src/agentos-$$board.raw" | cut -d' ' -f1); fi; \
	  disk="$$board.raw"; bytes=$$(stat -c %s "$$disk"); \
	  case $$scenario in \
	    pc99|pi5b|control|diagnostic|keyboard) want=0; marker='Verified read-only /dev/sda USB AOS-SCRATCH seq ';; \
	    serial) serial=OTHER; marker='wrong USB serial';; \
	    stale) extra=STALE=1; marker='disk changed since listing';; \
	    wrong-size) bytes=$$((bytes+512)); marker='wrong capacity';; \
	    fixed) removable=off; marker='fixed disk refused';; \
	    damaged) cp --reflink=auto "$$disk" damaged.raw; disk=damaged.raw; \
	      printf X | dd of="$$disk" bs=1 seek=$$((bytes-1)) conv=notrunc status=none; \
	      test "$$(sha256sum "$$disk" | cut -d' ' -f1)" != "$$sha"; marker='SHA-256 mismatch';; \
	  esac; \
	  sha256sum "$$disk" >before; printf '%s\n' "$$sha" >root/sha; \
	  (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initrd; \
	  log="readback-$$scenario.log"; \
	  /usr/bin/timeout -k 3 "$$deadline" qemu-system-x86_64 \
	    -enable-kvm -cpu host -m 1536 -no-reboot -display none -serial stdio -monitor none -nic none \
	    -kernel "$$kernel" -initrd initrd -append "console=ttyS0 rootfstype=ramfs quiet panic=1 CHECK_BYTES=$$bytes $$extra" \
	    -device qemu-xhci -drive if=none,id=target,file="$$disk",format=raw,readonly=on \
	    -device usb-storage,drive=target,serial=$$serial,removable=$$removable >"$$log" 2>&1; \
	  grep -F "$$marker" "$$log"; grep -F "writer-exit=$$want" "$$log"; \
	  if test -n "$$setup"; then grep -F "/dev/sda  $$bytes bytes  USB AOS-SCRATCH" "$$log" | grep -F 'read-only'; fi; \
	  if test $$want = 0; then grep -F " bytes $$bytes SHA-256 $$sha" "$$log"; \
	  else ! grep -qF 'Verified read-only' "$$log" || exit 1; fi; \
	  sha256sum -c before; \
	  printf '{"scenario":"readback-%s","passed":true}\n' "$$scenario" >>results.jsonl; \
	done; \
	if test "$$setup" = keyboard; then \
	  make -C "$(CURDIR)" GUEST_OS=none TRANSFER_SETUP_BYTES="$$size" KEYBOARD_USB_RAW="$$lab/keyboard.raw" \
	    MGMT_RESULT="$$lab/write" test-installer-usb-targets; \
	  jq -e --slurpfile image setup.json '.passed and .scratch_removed and .physical==false and .setup==$$image[0].setup and .pc99==$$image[0].pc99 and .pi5b==$$image[0].pi5b' write/result.json; \
	  printf '%s\n' '{"scenario":"keyboard-install","passed":true}' >>results.jsonl; \
	elif test -n "$$setup"; then \
	  debug=test-pi-control-debug; control=true; \
	  if test "$$setup" = diagnostic; then debug=test-installer-fitted-debug; control=false; fi; \
	  if test -n "$$install"; then \
	    make -C "$(CURDIR)" GUEST_OS=none SSH_SETUP_RAW="$$lab/$$setup.raw" SETUP_BYTES="$$size" \
	      MGMT_RESULT="$$lab/write" "$$install"; \
	    printf '{"scenario":"%s-install","passed":true}\n' "$$setup" >>results.jsonl; \
	  fi; \
	  make -C "$(CURDIR)" GUEST_OS=none SSH_SETUP_RAW="$$lab/$$setup.raw" SETUP_BYTES="$$size" \
	    MGMT_RESULT="$$lab/debug" "$$debug"; \
	  jq -e --arg host "$$INSTALLER_HOST_SHA256" --arg pin "$$pin" --argjson control "$$control" \
	    '.passed == true and .physical == false and .pi_uart_control == $$control and .writable_disks == 0 and .host_pub_sha256 == $$host and .installer_sha256 == $$pin' debug/result.json; \
	  printf '{"scenario":"%s-debug","passed":true}\n' "$$setup" >>results.jsonl; \
	fi

.PHONY: test-management-usb
test-management-usb:
	@test -n "$$PAIR_INPUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	cargo test --locked --offline -p xtask --test management -- --exact enrollment_validation_and_failed_exec_race
	/usr/bin/timeout -k 10 420 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb::usb_install --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/cold.stdout"

.PHONY: test-management-usb-full
test-management-usb-full:
	@test -n "$$PAIR_INPUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	cargo test --locked --offline -p xtask --test management -- --exact enrollment_validation_and_failed_exec_race
	/usr/bin/timeout -k 10 3600 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb::usb_full --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/cold.stdout"

.PHONY: test-writer-archive
test-writer-archive:
	mkdir -p _build/tools
	$(CC) -Wall -Wextra -Werror -O2 -UNDEBUG tools/media-writer/test-archive.c -o _build/tools/test-writer-archive -lcrypto -lzstd
	/usr/bin/timeout -k 2 30 _build/tools/test-writer-archive

test-management-usb-full: test-writer-archive

# Local or private x86 UEFI installer. Never write a physical device or publish keys.
.PHONY: installer-usb installer-usb-admission installer-usb-local installer-usb-admission-local installer-usb-primary-local installer-usb-pressure-local installer-usb-pi-control-local installer-usb-pi-control
installer-usb installer-usb-admission installer-usb-local installer-usb-admission-local installer-usb-primary-local installer-usb-pressure-local installer-usb-pi-control-local installer-usb-pi-control:
	@test -n "$$INSTALLER_OUT" && test ! -e "$$INSTALLER_OUT"
	@if test -n "$(filter %-local,$@)"; then test -z "$${MGMT_PUB:-}"; else test -n "$$MGMT_PUB"; fi
	MGMT_STAGE=$(if $(filter installer-usb,$@),usb-menu,$(patsubst installer-%,%,$@)) MGMT_OUT="$$INSTALLER_OUT" $(MAKE) -C tools/management image
	@set -eu; umask 077; cfg="$$PWD/tools/management/menu.cfg"; cd "$$INSTALLER_OUT"; \
	grub-mkstandalone $(if $(filter %-local,$@),--compress=no,) -O x86_64-efi --locales="" --themes="" --fonts="" \
	  --modules="linux memdisk tar normal" -o BOOTX64.EFI "boot/grub/grub.cfg=$$cfg" linux initrd; \
	truncate -s 128M installer.partial; \
	sgdisk -n 1:2048:260095 -t 1:ef00 installer.partial; \
	mkfs.fat -F32 -n AOSSETUP --offset=2048 installer.partial 129024; \
	mmd -i installer.partial@@1048576 ::EFI ::EFI/BOOT; \
	mcopy -i installer.partial@@1048576 BOOTX64.EFI ::EFI/BOOT/; \
	sgdisk -v installer.partial; mv installer.partial installer.raw; \
	sha256sum installer.raw $(if $(filter %-local,$@),,host.pub) >SHA256SUMS
	@if test -n "$(filter installer-usb-admission-local installer-usb-primary-local installer-usb-pressure-local,$@)"; then \
	  INSTALLER_SHA256=$$(cut -d" " -f1 "$$INSTALLER_OUT/SHA256SUMS") $(MAKE) GUEST_OS=none check-installer-admission-local; \
	fi

.PHONY: test-installer-local check-installer-local check-installer-admission-local installer-local-kit
check-installer-local check-installer-admission-local:
	@set -eu; manifest="$$PWD/tools/management/$(if $(filter check-installer-admission-local,$@),admission-local,local).files"; cd "$$INSTALLER_OUT"; \
	for file in host.pub key.info; do test ! -e "$$file"; test ! -L "$$file"; done; \
	for file in installer.raw BOOTX64.EFI initrd; do test -f "$$file"; test ! -L "$$file"; done; \
	test "$$(sha256sum installer.raw | cut -c1-64)" = "$$INSTALLER_SHA256"; \
	work=$$(mktemp -d); trap 'rm -f "$$work/efi" "$$work/files"; rmdir "$$work"' EXIT; \
	mcopy -i installer.raw@@1048576 ::EFI/BOOT/BOOTX64.EFI "$$work/efi"; \
	cmp BOOTX64.EFI "$$work/efi"; \
	test "$$(head -c6 initrd)" = 070701; \
	offset=$$(grep -aFbo "$$(head -c32 initrd)" "$$work/efi" | cut -d: -f1); \
	cmp -n "$$(stat -c%s initrd)" -i "$$offset:0" "$$work/efi" initrd; \
	cpio -it <initrd >"$$work/files"; LC_ALL=C sort "$$work/files" | cmp "$$manifest" -
installer-local-kit: check-installer-local
	cargo xtask qualify installer-local-kit

test-installer-local: check-installer-local
	@set -eu; cd "$$INSTALLER_OUT"; work=$$(mktemp -d); \
	trap 'rm -f "$$work/info"; rmdir "$$work"' EXIT; \
	for board in pc99 pi5b; do \
	  case "$$board" in \
	    pc99) pin=$$PC99_SHA256; bytes=$${PC99_BYTES-8000000000};; \
	    pi5b) pin=$$PI5B_SHA256; bytes=$${PI5B_BYTES-16000000000};; \
	  esac; \
	  cpio -i --quiet --to-stdout "etc/$$board.info" <initrd >"$$work/info"; \
	  printf '%s\t%s\n' "$$pin" "$$bytes" | cmp -s - "$$work/info" || \
	    { echo "$$board installer digest or capacity differs from the requested QEMU target" >&2; exit 1; }; \
	done
	/usr/bin/timeout -k 10 $(if $(or $(PC99_BYTES),$(PI5B_BYTES)),4500,600) cargo test --locked --offline -p xtask --test management -- --ignored --exact local::keyboard --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/verified-pi5b.png"

.PHONY: test-installer-rejections
test-installer-rejections:
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::reject_inputs --nocapture

.PHONY: test-installer-replace
test-installer-replace:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::replace --nocapture
	@test -s "$$MGMT_RESULT/inventory" && test -s "$$MGMT_RESULT/refused"

.PHONY: test-installer-usb
test-installer-usb:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::boot --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/selection"

# No network, serial console or writable storage. Retain display evidence.
.PHONY: test-installer-console test-installer-multiple-nics
INSTALLER_TWO_NICS := -nic user,restrict=on,model=e1000 -nic user,restrict=on,model=e1000
test-installer-console test-installer-multiple-nics:
	@set -eu; umask 077; test -n "$$MGMT_RESULT"; mkdir "$$MGMT_RESULT"; \
	test -f "$$INSTALLER_OUT/installer.raw" && test ! -L "$$INSTALLER_OUT/installer.raw"; \
	cp "$$INSTALLER_OUT/installer.raw" "$$MGMT_RESULT/installer.raw"; \
	cd "$$MGMT_RESULT"; trap 'rm -f installer.raw' EXIT; \
	sha256sum installer.raw >SHA256SUMS; \
	printf '%s\n' '{"passed":false}' >result.json; \
	(sleep 20; echo 'screendump menu.png -f png'; sleep 1; echo 'sendkey 2'; sleep 1; echo 'sendkey ret'; sleep 1; \
	  echo 'screendump selection.png -f png'; sleep 1; echo 'sendkey ret'; sleep 4; echo 'sendkey p'; sleep 1; echo 'sendkey ret') | \
	/usr/bin/timeout -k 5 60 qemu-system-x86_64 -machine q35,accel=kvm -cpu host -m 1536 -bios /usr/share/ovmf/OVMF.fd -display none -no-reboot -device qemu-xhci -device usb-kbd -drive if=none,id=boot,file=installer.raw,format=raw,readonly=on -device usb-storage,drive=boot,bootindex=1,serial=AOS-SETUP,removable=on \
	  $(if $(filter test-installer-multiple-nics,$@),$(INSTALLER_TWO_NICS),-nic none) -serial none -monitor stdio >monitor.log 2>&1; \
	test -s menu.png && test -s selection.png; sha256sum -c SHA256SUMS; \
	printf '%s\n' '{"passed":true,"screen_review_required":true}' >result.json

serve-qemu-pair: export PAIR_RUNTIME_SECONDS := $(or $(PAIR_SECONDS),3600)
.PHONY: test-pair-reviewed-shell
test-pair-reviewed-shell:
	/usr/bin/timeout -k 10 150 cargo test --locked --offline -p xtask --test pair_console -- --ignored --exact reviewed_shell --nocapture

.PHONY: test-pair-console-resume
test-pair-console-resume:
	/usr/bin/timeout -k 10 400 cargo test --locked --offline -p xtask --test pair_console -- --ignored --exact resume --nocapture

.PHONY: debug-qemu-pair pair-shell pair-shell-reviewed pair-status pair-console pair-console-next pair-stop
debug-qemu-pair: export PAIR_DEBUG_SECONDS := $(or $(PAIR_SECONDS),120)
debug-qemu-pair: boot-qemu-pair
# The manifest refers to short-lived credentials in private manager scratch.
pair-shell pair-shell-reviewed: private override PAIR_TIMEOUT :=
pair-status pair-console pair-console-next pair-stop: private override PAIR_TIMEOUT := /usr/bin/timeout -k 2 15
pair-shell pair-shell-reviewed pair-status pair-console pair-console-next pair-stop:
	@cargo build -q --locked --offline -p xtask --bin agentos-ssh
	@exec $(PAIR_TIMEOUT) _build/cargo/debug/agentos-ssh --pair "$${PAIR_STATE:?}" "$${PAIR_ROLE:?}" $(patsubst pair-%,%,$@)

fence-qemu-pair: export AOS_PORT_AUDIT := 1
fence-qemu-pair: export AOS_QUEUE_AUDIT := 1
short-qemu-pair: export AOS_LATE_TX := 1
.PHONY: serve-qemu-pair boot-qemu-pair check-qemu-pair fence-qemu-pair recover-qemu-pair finish-qemu-pair interrupt-qemu-pair short-qemu-pair
serve-qemu-pair boot-qemu-pair check-qemu-pair fence-qemu-pair recover-qemu-pair finish-qemu-pair interrupt-qemu-pair short-qemu-pair:
	@test -n "$$PAIR_STATE"
	@set -eu; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	limit=600; case "$@" in serve-qemu-pair) scenario=serve; limit=87000 ;; short-qemu-pair) scenario=short_progress ;; finish-qemu-pair) scenario=finish ;; interrupt-qemu-pair) scenario=interrupt ;; boot-qemu-pair) scenario=boot ;; fence-qemu-pair) scenario=fence ;; recover-qemu-pair) scenario=recover ;; *) scenario=preflight ;; esac; \
	env -u MGMT_ARM -u PC99_ADMIT_DISK -u USB_MODULE -u BOOT_RECEIPT -u BOOT_DISKS \
	  /usr/bin/timeout -k 10 "$$limit" cargo test --locked --offline -p xtask --test management -- --ignored --exact saved::$$scenario --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF "test saved::$$scenario ... ok" "$$log"

.PHONY: inspect-qemu-install-refusal test-qemu-install-refusal
inspect-qemu-install-refusal:
	@set -eu; test -n "$$PAIR_STATE"; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact saved::progress::inspect_install --nocapture >"$$log" 2>&1 || { cat "$$log" >&2; exit 1; }; \
	grep -qF 'test saved::progress::inspect_install ... ok' "$$log"; \
	grep '^INSTALL_REFUSAL ' "$$log" | cut -d' ' -f2- | jq -ce 'select(.passed == false and .resumable == false and .fence_required)'

test-qemu-install-refusal: export AOS_LATE_TX := 1
test-qemu-install-refusal:
	@test -n "$$PAIR_STATE" && test ! -e "$$PAIR_STATE"
	@umask 077; rc=0; MGMT_RESULT="$$PAIR_STATE" /usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::short_install --nocapture || rc=$$?; test "$$rc" = 101
	@$(MAKE) -s GUEST_OS=none inspect-qemu-install-refusal
	@jq -e '.pause_us >= 480000' "$$PAIR_STATE/install-refusal.json"

.PHONY: test-qemu-pair-media-profiles
test-qemu-pair-media-profiles:
	@set -eu; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	/usr/bin/timeout -k 5 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::pair_media_profiles --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF 'test usb_boot::pair_media_profiles ... ok' "$$log"

.PHONY: install-qemu-pair install-qemu-pair-local install-qemu-pair-media install-qemu-pair-console install-qemu-pair-rebuilt install-qemu-pair-source
install-qemu-pair install-qemu-pair-local install-qemu-pair-media install-qemu-pair-console install-qemu-pair-rebuilt install-qemu-pair-source:
	@test -n "$$PAIR_STATE" && test ! -e "$$PAIR_STATE"
	umask 077; MGMT_RESULT="$$PAIR_STATE" /usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::persist$(if $(filter install-qemu-pair,$@),,_$(patsubst install-qemu-pair-%,%,$@)) --nocapture
	@jq -e '.passed and .persistent_pair and .offline_history$(if $(filter %-local %-media %-console %-rebuilt %-source,$@), and .keyboard,)$(if $(filter %-media %-console %-rebuilt %-source,$@), and .received_media,)' "$$PAIR_STATE/result.json"
	@test -s "$$PAIR_STATE/media/installed.raw" && test -s "$$PAIR_STATE/media/port.raw" && test -s "$$PAIR_STATE/media/port-boot.bin"

.PHONY: test-usb-placement-uart test-usb-placement-uart-replay
.PHONY: test-usb-placement-tx
test-usb-placement-tx: export AOS_LATE_TX := 1
test-usb-placement-tx: test-usb-placement
	@test "$$(wc -c <"$$MGMT_RESULT/arm-runtime-restart/control.tx")" = 624

test-usb-placement-uart: export AOS_LATE_UART := 1
test-usb-placement-uart: test-usb-placement
	$(MAKE) GUEST_OS=none test-usb-placement-uart-replay

test-usb-placement-uart-replay:
	@test -s "$$MGMT_RESULT/arm-runtime-restart/target.qemu"
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact reboot::uart::replay --nocapture

.PHONY: test-usb-placement test-usb-placement-discard test-usb-placement-journal test-usb-placement-restart
test-usb-placement test-usb-placement-discard test-usb-placement-journal test-usb-placement-restart:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::$(if $(filter test-usb-placement,$@),pair,$(patsubst test-usb-placement-%,%,$@)) --nocapture
	@test -s "$$MGMT_RESULT/pc.json" && test -s "$$MGMT_RESULT/arm-runtime.json"
	@if test "$@" = test-usb-placement-restart; then test -s "$$MGMT_RESULT/restart/inventory.json"; fi

.PHONY: test-usb-placement-replay
test-usb-placement-replay:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --exact usb_boot::admission_history --nocapture
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --exact restart::replay --nocapture
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --exact reboot::queue::replay --nocapture

.PHONY: test-installer-debug
test-installer-debug:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::gateway --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/capture"

.PHONY: test-installer-debug-export
test-installer-debug-export:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@test -n "$$INSTALLER_OUT" && test -n "$$INSTALLER_SHA256" && test -n "$$INSTALLER_HOST_SHA256"
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::exported_gateway --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/suffix"

.PHONY: test-arm-port-audit
test-arm-port-audit:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	AOS_PORT_AUDIT=1 /usr/bin/timeout -k 5 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact reboot::port_audit --nocapture
	@test -s "$$MGMT_RESULT/arm-runtime-restart/port-after.stats"

.PHONY: test-usb-placement-fence
test-usb-placement-fence:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	AOS_QUEUE_AUDIT=1 AOS_PORT_AUDIT=1 /usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::fence --nocapture
	@test -s "$$MGMT_RESULT/arm-runtime-restart/target.exit" && test -s "$$MGMT_RESULT/restart/inventory.json"

.PHONY: test-usb-placement-ip
test-usb-placement-ip: export AOS_TEST_ADDRESS := 1
test-usb-placement-ip: test-usb-placement
	@test -s "$$MGMT_RESULT/addresses.json"

.PHONY: test-usb-placement-ip-restart
test-usb-placement-ip-restart: export AOS_TEST_ADDRESS := 1
test-usb-placement-ip-restart: test-usb-placement-restart
	@test -s "$$MGMT_RESULT/addresses.json" && test -s "$$MGMT_RESULT/restart/addresses.json"

.PHONY: test-installer-debug-tap
test-installer-debug-tap: export AOS_EXPORT_TAP := 1
test-installer-debug-tap: test-installer-debug-export
	@test -s "$$MGMT_RESULT/link.json"

.PHONY: test-installer-enrolled-write
test-installer-enrolled-write:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@test -n "$$INSTALLER_OUT" && test -n "$$INSTALLER_SHA256" && test -n "$$INSTALLER_HOST_SHA256"
	@test -n "$$PC99_SHA256" && test -n "$$PI5B_SHA256"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::enrolled_write --nocapture
	@test -s "$$MGMT_RESULT/link.json" && test -s "$$MGMT_RESULT/pi5b" && test -s "$$MGMT_RESULT/result.json"

.PHONY: test-arm-uart-flags
test-arm-uart-flags: export AOS_LATE_FLAGS := 1
test-arm-uart-flags: export AOS_LATE_TX := 1
test-arm-uart-flags: export AOS_QUEUE_AUDIT := 1
test-arm-uart-flags: test-arm-port-audit
	@test -s "$$MGMT_RESULT/arm-runtime-restart/flags.json"

.PHONY: test-arm-stall test-arm-suspend
test-arm-stall: export AOS_PAUSE_TRIAL := abrupt
test-arm-suspend: export AOS_PAUSE_TRIAL := coordinated
test-arm-stall test-arm-suspend: test-arm-uart-flags
	@test -s "$$MGMT_RESULT/arm-runtime-restart/pause.json"

.PHONY: test-arm-short
test-arm-short:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 150 cargo test --locked --offline -p xtask --test management -- --ignored --exact short::refusal --nocapture
	@test -s "$$MGMT_RESULT/result.json" && test -s "$$MGMT_RESULT/again"

.PHONY: test-arm-short-discard
test-arm-short-discard: export AOS_DROP_SHORT := 1
test-arm-short-discard: test-arm-short
	@test -s "$$MGMT_RESULT/inventory.json" && test ! -s "$$MGMT_RESULT/submit"

.PHONY: installer-transfer verify-installer-transfer unpack-installer-transfer fit-installer-transfer test-installer-transfer
installer-transfer: export INSTALLER_TRANSFER := 1
installer-transfer: installer-local-kit

ifeq ($(shell uname -s),Linux)
.PHONY: test-installer-qmp
test-host: test-installer-qmp
test-installer-qmp:
	cargo test --locked --offline -p xtask --test management -- --exact long_qmp_directory
endif

.PHONY: test-installer-written-targets test-installer-menu-targets test-installer-usb-targets
verify-installer-transfer unpack-installer-transfer fit-installer-transfer test-installer-transfer test-installer-written-targets test-installer-menu-targets test-installer-usb-targets:
	@set -eu; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	case "$@" in \
	  verify-*) scenario=verify_transfer ;; unpack-*) scenario=unpack_transfer ;; \
	  fit-*) scenario=fit_setup::keyboard ;; \
	  test-installer-written-targets) : "$${PI_READER:?}"; scenario=written_targets ;; \
	  test-installer-menu-targets) : "$${PI_READER:?}" "$${BOOT_RECEIPT:?}"; scenario=menu_targets ;; \
	  test-installer-usb-targets) : "$${PI_READER:?}" "$${BOOT_RECEIPT:?}" "$${KEYBOARD_USB_RAW:?}"; scenario=usb_targets ;; \
	  test-installer-transfer) scenario=boot_transfer ;; \
	esac; \
	case "$@" in fit-*|test-*) test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT" || exit 2 ;; esac; \
	/usr/bin/timeout -k 10 4500 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::$$scenario --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF "test local::$$scenario ... ok" "$$log"

.PHONY: fit-installer-ssh
fit-installer-ssh:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT" && test -n "$$SSH_SETUP_RAW"
	@set -eu; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::ssh_fit::rotate --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF 'test usb_boot::ssh_fit::rotate ... ok' "$$log"

.PHONY: test-installer-fitted-write
test-installer-fitted-write: export SSH_RECHECK_FIT := 1
test-installer-fitted-write: test-installer-enrolled-write
	@grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"

.PHONY: test-installer-fitted-debug
test-installer-fitted-debug: export SSH_RECHECK_FIT := 1
test-installer-fitted-debug: test-installer-debug-export
	@jq -e --arg pin "$$SSH_SETUP_SHA256" '.passed and .installer_sha256 == $$pin and .writable_disks == 0' "$$MGMT_RESULT/result.json"

.PHONY: test-installer-dual-console
test-installer-dual-console:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 300 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::dual_console::paired --nocapture
	@jq -e '.passed and .arm_bytes > 0 and .pc_bytes > 0 and .survivor_bytes > 0' "$$MGMT_RESULT/result.json"

.PHONY: test-installer-no-com
test-installer-no-com: export SSH_RECHECK_FIT := 1
test-installer-no-com:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::no_com_write --nocapture
	@test -s "$$MGMT_RESULT/ports" && test -s "$$MGMT_RESULT/usb" && test -s "$$MGMT_RESULT/link.json" && test ! -e "$$MGMT_RESULT/serial"
	@grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"
	@jq -e '.passed and .direct and (.physical == false)' "$$MGMT_RESULT/result.json"
	@test -s "$$MGMT_RESULT/pc.ppm" && test -s "$$MGMT_RESULT/display.json"

.PHONY: test-installer-com-control
test-installer-com-control: export SSH_RECHECK_FIT := 1
test-installer-com-control:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 300 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::com_control --nocapture
	@jq -e --arg pin "$$SSH_SETUP_SHA256" '.passed and .installer == $$pin and (.refusal | startswith("unexpected UART: 0: uart:16550A "))' "$$MGMT_RESULT/result.json"

.PHONY: test-installer-stay test-installer-combined
test-installer-stay test-installer-combined: export SSH_RECHECK_FIT := 1
test-installer-stay test-installer-combined:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::stay::$(if $(filter test-installer-combined,$@),combined,installed) --nocapture
	@grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"
	@$(MAKE) GUEST_OS=none $(if $(filter test-installer-combined,$@),check-installer-combined,check-installer-stay)

.PHONY: check-installer-stay
check-installer-stay:
	@test -n "$$MGMT_RESULT"
	@cd "$$MGMT_RESULT" && jq -es '.[0].passed and .[0].direct and .[1].released and .[1].root_before_after and .[1].revoked_new_login and .[1].manager == .[2].boot and .[1].collector != .[1].manager and .[0].disks.pc99.sha256 == .[4].pc_sha256 and .[4].bars == 64 and (.[3]|length)==2 and (.[1].collector as $$id | all(.[3][]; .received.boot_id == $$id and .sent.ppm_sha256 == .received.ppm_sha256)) and .[3][0].sent.packet_sha256 != .[3][1].sent.packet_sha256' result.json observer.json link.json frames.json display.json
	@/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::stay::replay

.PHONY: check-installer-combined
check-installer-combined: check-installer-stay
	@/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::stay::arm_archive

.PHONY: inventory-installer-transfer inventory-rebuilt-transfer inventory-terminal-transfer inventory-writer-transfer inventory-fitted-transfer
inventory-installer-transfer inventory-rebuilt-transfer inventory-terminal-transfer inventory-writer-transfer inventory-fitted-transfer:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@/usr/bin/timeout -k 10 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::inventory::$(patsubst installer,standard,$(word 2,$(subst -, ,$@))) --nocapture
	@jq -e '.passed == true and .embedded_match == true and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: fetch-installer-sources verify-installer-sources unpack-installer-sources export-installer-notices
fetch-installer-sources verify-installer-sources unpack-installer-sources export-installer-notices:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@/usr/bin/timeout -k 10 3600 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::sources::$(if $(filter export-installer-notices,$@),notices,$(firstword $(subst -, ,$@))) --nocapture
	@jq -e '.passed == true and (.packages|length)==9 and (.files|length)==35' "$$MGMT_RESULT/result.json"
	@if test "$@" = export-installer-notices; then cd "$$MGMT_RESULT/notices" && sha256sum --strict -c SHA256SUMS; fi

.PHONY: export-pi-notices
export-pi-notices:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::pi_notices::standard --nocapture
	@jq -e '.passed and .notice_files==39 and (.sdk_inputs|length)==6 and (.distribution_review_complete==false)' "$$MGMT_RESULT/result.json"
	@cd "$$MGMT_RESULT/notices" && sha256sum --strict -c SHA256SUMS

# Private offline Pi build inputs. Keep the SDK, firmware and sources
# outside release assets. Publish only into a fresh output directory.
.PHONY: export-pi-sources
export-pi-sources:
	@set -eu; umask 077; : "$${ARM_INPUTS:?set ARM_INPUTS}" "$${PI_SOURCE_OUT:?set PI_SOURCE_OUT}"; \
	mkdir -- "$$PI_SOURCE_OUT"; dest=$$(realpath "$$PI_SOURCE_OUT"); \
	stage=$$(mktemp -d); trap 'rm -rf "$$stage"' EXIT; \
	mkdir -p "$$stage/inputs/fw"; \
	cp --parents LICENSE boards/rpi5/admission.c boards/rpi5/admission.caps \
		boards/rpi5/admission.mk boards/rpi5/admission.system boards/rpi5/config.txt \
		boards/rpi5/inputs.sha256 boards/rpi5/media.mk boards/rpi5/rebuild.sha256 \
		kernel/agentos-root-task/include/contracts/arm_admission.h "$$stage"; \
	cp boards/rpi5/rebuild.mk "$$stage/Makefile"; \
	for name in sdk.tar.gz boot.tar.gz fw/LICENCE.broadcom fw/bcm2712-rpi-5-b.dtb fw/fixup4.dat fw/start4.elf; do \
		src="$$ARM_INPUTS/$$name"; test -f "$$src" && test ! -L "$$src"; \
		/usr/bin/timeout 60 cp -- "$$src" "$$stage/inputs/$$name"; \
	done; \
	cd "$$stage"; export LC_ALL=C; \
	sha256sum LICENSE Makefile boards/rpi5/* kernel/agentos-root-task/include/contracts/arm_admission.h >sources.sha256; \
	sha256sum --strict -c sources.sha256; (cd inputs && sha256sum --strict -c ../boards/rpi5/inputs.sha256); \
	tar --format=gnu --sort=name --owner=0 --group=0 --numeric-owner --mode=u=rwX,go= --mtime=@1720396800 -cf "$$dest/kit.partial" .; \
	cd "$$dest"; mv kit.partial pi-sources.tar; sha256sum pi-sources.tar >SHA256SUMS; cat SHA256SUMS

# PC99 desktop survivor profile, development key only. Export the tested
# commit instead of copying ignored build products or local signing keys.
.PHONY: export-pc-sources
export-pc-sources: SHELL := /bin/bash
export-pc-sources:
	@set -euo pipefail; umask 077; export LC_ALL=C; : "$${PC_SOURCE_OUT:?set PC_SOURCE_OUT}" "$${SEL4_SDK:?set SEL4_SDK}"; \
	mkdir -- "$$PC_SOURCE_OUT"; dest=$$(realpath "$$PC_SOURCE_OUT"); \
	stage=$$(mktemp -d); trap 'rm -rf "$$stage"' EXIT; \
	mkdir "$$stage/src"; \
	git archive -o "$$stage/src.tar" b5e3354c54a7556e016f0b9f215deb931fbbc0a8 -- . ':!docs' ':!vendor'; \
	tar xf "$$stage/src.tar" -C "$$stage/src"; rm "$$stage/src.tar"; \
	cp boards/installer/pc-rebuild.lock "$$stage/src/Cargo.lock"; cp -a "$$SEL4_SDK" "$$stage/sdk"; \
	cp boards/installer/pc-rebuild.mk "$$stage/Makefile"; cp boards/installer/pc-rebuild.sha256 "$$stage"; \
	cd "$$stage"; test -z "$$(find sdk ! -type d ! -type f -print -quit)"; \
	(cd sdk; find . -type f -print0 | sort -z | xargs -0 sha256sum) >sdk.sha256; \
	echo '04e3786e33a84ffcf34770a04c9159b8334b5b5ccd73dcc3abc90b64d5420881  sdk.sha256' | sha256sum -c -; \
	cd src; echo 'ef3c26021fc280c6f2f6cf62441c435749cf9122652402928a0e53f82a53fd10  Cargo.lock' | sha256sum -c -; \
	cargo vendor --locked --offline --versioned-dirs ../crates >/dev/null; \
	printf '\n%s\n' '[source.crates-io]' 'replace-with = "vendored-sources"' '[source.vendored-sources]' 'directory = "../crates"' >>.cargo/config.toml; \
	cd ..; test -z "$$(find . ! -type d ! -type f -print -quit)"; \
	find . -type f -print0 | sort -z | xargs -0 sha256sum >"$$dest/inputs"; mv "$$dest/inputs" inputs.sha256; \
	tar --format=gnu --sort=name --owner=0 --group=0 --numeric-owner --mode=u=rwX,go= --mtime=@1720396800 -cf "$$dest/kit.tar" .; \
	cd "$$dest"; zstd -q -T1 -3 --rm kit.tar -o pc-sources.tar.zst; sha256sum pc-sources.tar.zst >SHA256SUMS; cat SHA256SUMS

.PHONY: test-rebuilt-pc-usb
test-rebuilt-pc-usb:
	@set -eu; : "$${MGMT_RESULT:?set MGMT_RESULT}" "$${PC_REBUILT:?set PC_REBUILT}"; test ! -e "$$MGMT_RESULT"
	@/usr/bin/timeout -k 10 240 cargo test --locked --offline -p xtask --test management -- --ignored --exact display::rebuilt_usb --nocapture
	@jq -e '.passed == true and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: qualification-trace-group37-replay qualification-trace-group37-screen test-trace-group37
qualification-trace-group37-screen: export GROUP37_SCREEN := 1
qualification-trace-group37-replay qualification-trace-group37-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-group37
qualification-trace-group37-replay qualification-trace-group37-screen: BATCH_REPLAY := budget::residency::admission::release::group37::rotation
qualification-trace-group37-replay qualification-trace-group37-screen: test-trace-group37

test-trace-group37: test-trace-serial37 test-trace-group
	@set -eu; dir=docs/qualification/dec31; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-serial37/trial.patch.gz" "$$dir/trace-group/trial.patch.gz" >"$$work/expected"; \
	gzip -dc "$$dir/trace-group37/trial.patch.gz" >"$$work/joint"; \
	cmp "$$work/expected" "$$work/joint"; echo "PASS: exact scheduling and collector patches"

.PHONY: qualification-trace-frame-group-replay qualification-trace-frame-group-screen test-trace-frame-group
qualification-trace-frame-group-screen: export FRAME_GROUP_SCREEN := 1
qualification-trace-frame-group-replay qualification-trace-frame-group-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-frame-group
qualification-trace-frame-group-replay qualification-trace-frame-group-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::rotation
qualification-trace-frame-group-replay qualification-trace-frame-group-screen: test-trace-frame-group

test-trace-frame-group: test-trace-group
	@set -eu; dir=docs/qualification/dec31; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	for variant in trial fault dirty; do \
		gzip -dc "$$dir/trace-status-frame/$$variant.patch.gz" "$$dir/trace-group/trial.patch.gz" >"$$work/expected"; \
		gzip -dc "$$dir/trace-frame-group/$$variant.patch.gz" >"$$work/joint"; \
		cmp "$$work/expected" "$$work/joint"; \
	done; echo "PASS: exact STATUS frame and grouped collector patches"

.PHONY: qualification-trace-frame-phases-live qualification-trace-fifo-slices-live
qualification-trace-fifo-slices-live: test-trace-fifo25 test-trace-fifo32
qualification-trace-frame-phases-live qualification-trace-fifo-slices-live qualification-trace-fifo-drain-live: test-trace-frame-group
	@set -eu; umask 077; test -n "$(TRACE_FRAME_LAB)" && test -n "$(SCHED_WORK)" || exit 2; \
	src="$(CURDIR)/docs/qualification/dec31"; profile=frame-phases; runs="joint-1 frame-1 frame-2 joint-2 joint-3 frame-3 restored"; \
	if test "$@" = qualification-trace-fifo-slices-live; then src="$(CURDIR)/docs/qualification/jan02"; profile=fifo32; runs="fifo32-1 fifo25-1 fifo25-2 fifo32-2 fifo32-3 fifo25-3 restored"; fi; \
	if test "$@" = qualification-trace-fifo-drain-live; then src="$(CURDIR)/docs/qualification/jan02"; profile=fifo-drain; runs="fifohalf-1 fifo25-1 fifo25-2 fifohalf-2 fifohalf-3 fifo25-3 restored"; fi; \
	out=$$(realpath -m "$(SCHED_WORK)"); \
	cd "$(TRACE_FRAME_LAB)"; exec 9<.; flock -n 9; \
	test "$$(pwd -P)" = "$$(git rev-parse --show-toplevel)"; \
	test "$$(git rev-parse HEAD)" = "$$(cat "$$src/trace-$$profile/base")"; \
	mkdir "$$out"; mkdir "$$out/paired"; applied=; \
	restore() { if test -n "$$applied"; then git apply -R "$$applied" || exit 2; applied=; fi; }; \
	trap restore EXIT; trap 'exit 130' INT TERM HUP; \
	unset SCHED_WORK MAKEFLAGS MAKELEVEL MFLAGS MAKEOVERRIDES; \
	for n in $$runs; do \
		test -z "$$(git status --porcelain)"; target=test-trace-slices; \
		case "$$n" in fifo*) v=$${n%-*};; joint-*) v=frame-group;; frame-*) v=status-frame;; restored) v=; target=test-trace-paired;; esac; \
		if test -n "$$v"; then \
			patch="$$src/trace-$$v/trial.patch.gz"; if test "$$profile" = fifo-drain; then patch="$$src/trace-fifo-drain/$$v.patch.gz"; fi; \
			gzip -dc "$$patch" >"$$out/$$v.patch"; \
			git apply "$$out/$$v.patch"; applied="$$out/$$v.patch"; \
		fi; \
		echo "$$n $$(date -u +%FT%TZ)" | tee -a "$$out/order"; f="$$out/paired/$$n"; rc=0; \
		timeout -k 10 580 make -j4 "$$target" QEMU_TEST_TIMEOUT=300 >"$$f.log" 2>&1 || rc=$$?; \
		restore; echo "$$rc" >"$$f.rc"; gzip -n "$$f.log"; \
		test -z "$$(git status --porcelain)"; test "$$rc" = 0; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$f.sha256"; \
		sha256sum _build/qemu_virt_aarch64/child_spawn_parent.elf _build/qemu_virt_aarch64/log_drain.elf _build/qemu_virt_aarch64/serial_pd.elf >"$$f.elf"; \
	done

.PHONY: qualification-trace-fifo-slices-replay
qualification-trace-fifo-slices-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo-slices
qualification-trace-fifo-slices-replay: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo_slices_rotation
qualification-trace-fifo-slices-replay: test-trace-fifo25 test-trace-fifo32

.PHONY: qualification-trace-frame-phases-replay
qualification-trace-frame-phases-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/dec31/trace-frame-phases
qualification-trace-frame-phases-replay: BATCH_REPLAY := budget::residency::admission::release::frame_group::phases::rotation
qualification-trace-frame-phases-replay: test-trace-frame-group

override FRAME_TRIAL_DATE := jan01
.PHONY: qualification-trace-fifo32-tail
qualification-trace-fifo32-tail: test-trace-fifo32
qualification-trace-fifo28-live qualification-trace-fifo15-live qualification-trace-fifo3-live qualification-trace-fifohalf-live qualification-trace-fifo32-tail qualification-trace-fifo32-live qualification-trace-fifo25-live qualification-trace-rq20-live: private override FRAME_TRIAL_DATE := jan02
.PHONY: qualification-trace-fifo32-live qualification-trace-fifo28-live qualification-trace-fifo15-live qualification-trace-fifo3-live qualification-trace-fifohalf-live qualification-trace-fifo25-live qualification-trace-rq20-live qualification-trace-serial32-live qualification-trace-midcarry-live qualification-trace-midfifo-live qualification-trace-serial17-live qualification-trace-frame-period-live qualification-trace-frame-flip-live qualification-trace-frame-five-live qualification-trace-trio-live qualification-trace-fifo16-live qualification-trace-serial-seven-live qualification-trace-serial-half-live qualification-trace-requester-half-live qualification-trace-batch-register-live qualification-trace-batch-register-rx-live qualification-trace-frame-mid-live qualification-trace-all25-live
qualification-trace-fifo28-live qualification-trace-fifo15-live qualification-trace-fifo3-live qualification-trace-fifohalf-live qualification-trace-fifo32-tail qualification-trace-fifo32-live qualification-trace-fifo25-live qualification-trace-rq20-live qualification-trace-serial32-live qualification-trace-midcarry-live qualification-trace-midfifo-live qualification-trace-serial17-live qualification-trace-all25-live qualification-trace-frame-mid-live qualification-trace-batch-register-rx-live qualification-trace-batch-register-live qualification-trace-requester-half-live qualification-trace-serial-half-live qualification-trace-serial-seven-live qualification-trace-fifo16-live qualification-trace-trio-live qualification-trace-frame-five-live qualification-trace-frame-flip-live qualification-trace-frame-period-live: test-trace-frame-group
	@set -eu; umask 077; test -n "$(TRACE_FRAME_LAB)" && test -n "$(SCHED_WORK)" || exit 2; \
	src="$(CURDIR)/docs/qualification/dec31"; out=$$(realpath -m "$(SCHED_WORK)"); \
	cd "$(TRACE_FRAME_LAB)"; exec 9<.; flock -n 9; \
	test "$$(pwd -P)" = "$$(git rev-parse --show-toplevel)"; \
	test "$$(git rev-parse HEAD)" = "$$(cat "$$src/../$(FRAME_TRIAL_DATE)/$(patsubst qualification-%-live,%,$(subst -tail,-live,$(subst -rx-live,-live,$@)))/base")"; \
	mkdir "$$out"; mkdir "$$out/paired"; applied=; \
	restore() { if test -n "$$applied"; then git apply -R "$$applied" || exit 2; applied=; fi; }; \
	trap restore EXIT; trap 'exit 130' INT TERM HUP; \
	unset SCHED_WORK MAKEFLAGS MAKELEVEL MFLAGS MAKEOVERRIDES; \
	runs="serial20-1 framegroup-1 deepgroup-1 framegroup-2 deepgroup-2 serial20-2 deepgroup-3 serial20-3 framegroup-3 rx restored"; \
	if test "$@" = qualification-trace-frame-flip-live; then runs="normal-1 flip-1 flip-2 normal-2 normal-3 flip-3 restored"; fi; \
	if test "$@" = qualification-trace-frame-five-live; then runs="five-1 framegroup-1 framegroup-2 five-2 five-3 framegroup-3 rx restored"; fi; \
	if test "$@" = qualification-trace-frame-mid-live; then runs="mid-1 framegroup-1 framegroup-2 mid-2 mid-3 framegroup-3 rx restored"; fi; \
	series="$(patsubst qualification-trace-%-live,%,$@)"; mid_trial=; \
	if test "$@" = qualification-trace-fifo32-tail; then series=fifo32; fi; \
	case "$$series" in fifohalf|fifo28|fifo15|fifo3) mid_trial=$$series; runs="$$series-1 fifo25-1 fifo25-2 $$series-2 $$series-3 fifo25-3 rx restored";; esac; \
	case "$$series" in serial17|serial32|fifo25|fifo32|rq20|midcarry|midfifo|all25) \
		mid_trial=$$series; runs="$$series-1 mid-1 mid-2 $$series-2 $$series-3 mid-3 rx restored";; esac; \
	if test "$@" = qualification-trace-fifo32-tail; then runs="mid-3 rx restored"; fi; \
	if test "$@" = qualification-trace-trio-live; then runs="trio-1 five-1 five-2 trio-2 trio-3 five-3 rx restored"; fi; \
	if test "$@" = qualification-trace-serial-seven-live; then runs="seven-1 five-1 five-2 seven-2 seven-3 five-3 rx restored"; fi; \
	if test "$@" = qualification-trace-serial-half-live; then runs="half-1 five-1 five-2 half-2 half-3 five-3 rx restored"; fi; \
	if test "$@" = qualification-trace-requester-half-live; then runs="rqhalf-1 five-1 five-2 rqhalf-2 rqhalf-3 five-3 rx restored"; fi; \
	if test "$@" = qualification-trace-batch-register-live; then runs="regbatch-1 five-1 five-2 regbatch-2 regbatch-3 five-3 rx restored"; fi; \
	if test "$@" = qualification-trace-batch-register-rx-live; then runs="rx restored"; fi; \
	if test "$@" = qualification-trace-fifo16-live; then runs="fifo16-1 trio-1 trio-2 fifo16-2 fifo16-3 trio-3 rx restored"; fi; \
	for n in $$runs; do \
		test -z "$$(git status --porcelain)"; target=test-trace-paired; \
		case "$$n" in "$$mid_trial"-*) v=$$mid_trial;; fifo25-*) v=fifo25;; mid-*) v=mid;; regbatch-*) v=regbatch;; rqhalf-*) v=rqhalf;; half-*) v=half;; seven-*) v=seven;; fifo16-*) v=fifo16;; trio-*) v=trio;; five-*) v=five;; flip-*) v=flip;; normal-*) v=serial20;; framegroup-*) v=frame-group;; deepgroup-*) v=deep-group;; serial20-*) v=serial20;; rx) v=serial20; target=test-serial-rx-pressure;; restored) v=;; esac; \
		if test "$@" = qualification-trace-frame-five-live && test "$$n" = rx; then v=five; fi; \
		if test "$@" = qualification-trace-frame-mid-live && test "$$n" = rx; then v=mid; fi; \
		if test -n "$$mid_trial" && test "$$n" = rx; then v=$$mid_trial; fi; \
		if test "$@" = qualification-trace-trio-live && test "$$n" = rx; then v=trio; fi; \
		if test "$@" = qualification-trace-requester-half-live && test "$$n" = rx; then v=rqhalf; fi; \
		if test "$@" = qualification-trace-batch-register-live && test "$$n" = rx; then v=regbatch; fi; \
		if test "$@" = qualification-trace-batch-register-rx-live && test "$$n" = rx; then v=regbatch; fi; \
	if test "$@" = qualification-trace-serial-seven-live && test "$$n" = rx; then v=seven; fi; \
	if test "$@" = qualification-trace-serial-half-live && test "$$n" = rx; then v=half; fi; \
		if test "$@" = qualification-trace-fifo16-live && test "$$n" = rx; then v=fifo16; fi; \
		if test -n "$$v"; then \
			archive="$$src/trace-$$v/trial.patch.gz"; if test "$$v" = flip; then archive="$$src/../jan01/trace-frame-flip/flip.patch.gz"; fi; \
			if test "$$v" = five; then archive="$$src/../jan01/trace-frame-five/trial.patch.gz"; fi; \
			if test "$$v" = mid; then archive="$$src/../jan01/trace-frame-mid/trial.patch.gz"; fi; \
			if test "$$v" = "$$mid_trial" || test "$$v" = fifo25; then archive="$$src/../$(FRAME_TRIAL_DATE)/trace-$$v/trial.patch.gz"; fi; \
			if test "$$v" = trio; then archive="$$src/../jan01/trace-trio/trial.patch.gz"; fi; \
			if test "$$v" = rqhalf; then archive="$$src/../jan01/trace-requester-half/trial.patch.gz"; fi; \
			if test "$$v" = regbatch; then archive="$$src/../jan01/trace-batch-register/trial.patch.gz"; fi; \
		if test "$$v" = seven; then archive="$$src/../jan01/trace-serial-seven/trial.patch.gz"; fi; \
		if test "$$v" = half; then archive="$$src/../jan01/trace-serial-half/trial.patch.gz"; fi; \
			if test "$$v" = fifo16; then archive="$$src/../jan01/trace-fifo16/trial.patch.gz"; fi; \
			gzip -dc "$$archive" >"$$out/$$v.patch"; \
			case "$$v" in deep-group|serial20) gzip -dc "$$src/trace-status-frame/trial.patch.gz" >>"$$out/$$v.patch";; esac; \
			if test "$$v" = regbatch && test "$$n" = rx; then sed -i "s/lab compact batch parity/probe compact batch parity/g" "$$out/$$v.patch"; fi; \
			git apply "$$out/$$v.patch"; applied="$$out/$$v.patch"; \
		fi; \
		echo "$$n $$(date -u +%FT%TZ)" | tee -a "$$out/order"; f="$$out/paired/$$n"; rc=0; \
		/usr/bin/timeout -k 10 580 make -j4 "$$target" QEMU_TEST_TIMEOUT=300 >"$$f.log" 2>&1 || rc=$$?; \
		restore; echo "$$rc" >"$$f.rc"; gzip -n "$$f.log"; \
		test -z "$$(git status --porcelain)"; test "$$rc" = 0; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$f.sha256"; \
		sha256sum _build/qemu_virt_aarch64/child_spawn_parent.elf _build/qemu_virt_aarch64/log_drain.elf _build/qemu_virt_aarch64/serial_pd.elf >"$$f.elf"; \
	done

.PHONY: qualification-trace-frame-period-replay qualification-trace-frame-period-screen
qualification-trace-frame-period-screen: export FRAME_PERIOD_SCREEN := 1
qualification-trace-frame-period-replay qualification-trace-frame-period-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-frame-period
qualification-trace-frame-period-replay qualification-trace-frame-period-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::period::rotation
qualification-trace-frame-period-replay qualification-trace-frame-period-screen: test-trace-frame-group

.PHONY: qualification-trace-frame-flip-replay
qualification-trace-frame-flip-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-frame-flip
qualification-trace-frame-flip-replay: BATCH_REPLAY := budget::residency::admission::release::frame_group::flip::rotation
qualification-trace-frame-flip-replay: test-trace-frame-group

.PHONY: qualification-trace-fold-live
qualification-trace-fold-live: test-trace-fold
	@set -eu; umask 077; test -n "$(TRACE_FRAME_LAB)" && test -n "$(SCHED_WORK)" || exit 2; \
	src="$(CURDIR)/docs/qualification/jan01/trace-fold"; out=$$(realpath -m "$(SCHED_WORK)"); \
	cd "$(TRACE_FRAME_LAB)"; exec 9<.; flock -n 9; \
	test "$$(pwd -P)" = "$$(git rev-parse --show-toplevel)"; \
	test "$$(git rev-parse HEAD)" = "$$(cat "$$src/base")"; \
	mkdir "$$out"; mkdir "$$out/paired"; applied=; \
	restore() { if test -n "$$applied"; then git apply -R "$$applied" || exit 2; applied=; fi; }; \
	trap restore EXIT; trap 'exit 130' INT TERM HUP; \
	unset SCHED_WORK MAKEFLAGS MAKELEVEL MFLAGS MAKEOVERRIDES; \
	for n in fold-1 framegroup-1 framegroup-2 fold-2 fold-3 framegroup-3 rx fault dirty restored; do \
		test -z "$$(git status --porcelain)"; target=test-trace-paired; expected=0; archive="$$src/trial.patch.gz"; \
		case "$$n" in framegroup-*) archive="$$src/../../dec31/trace-frame-group/trial.patch.gz";; \
		rx) target=test-serial-rx-pressure;; fault|dirty) archive="$$src/$$n.patch.gz"; expected=2;; restored) archive=;; esac; \
		if test -n "$$archive"; then \
			gzip -dc "$$archive" >"$$out/variant.patch"; \
			git apply "$$out/variant.patch"; applied="$$out/variant.patch"; git apply -R --check "$$applied"; \
		fi; \
		echo "$$n $$(date -u +%FT%TZ)" | tee -a "$$out/order"; f="$$out/paired/$$n"; rc=0; \
		/usr/bin/timeout -k 10 580 make -j4 "$$target" QEMU_TEST_TIMEOUT=300 >"$$f.log" 2>&1 || rc=$$?; \
		restore; echo "$$rc" >"$$f.rc"; gzip -n "$$f.log"; \
		test -z "$$(git status --porcelain)"; test "$$rc" = "$$expected"; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$f.sha256"; \
		sha256sum _build/qemu_virt_aarch64/child_spawn_parent.elf _build/qemu_virt_aarch64/log_drain.elf _build/qemu_virt_aarch64/serial_pd.elf >"$$f.elf"; \
		if test "$$n" = fold-1; then llvm-objdump -d _build/qemu_virt_aarch64/child_spawn_parent.elf >"$$out/requester.asm"; fi; \
	done

.PHONY: test-trace-fold
test-trace-fold: test-trace-frame-group
	@set -eu; dir=docs/qualification/jan01/trace-fold; tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	for n in trial fault dirty; do \
		gzip -dc "$$dir/$$n.patch.gz" >"$$tmp/patch"; \
		sed -n '/^+    const seL4_MessageInfo_t ok =/,/^+        mr\[4\]/s/^+//p' "$$tmp/patch" >"$$tmp/$$n"; \
		cmp "$$tmp/trial" "$$tmp/$$n"; \
	done; cp "$$tmp/trial" "$$tmp/fold.inc"; \
	sed -n '/^struct seL4_MessageInfo {/,/^}$$/p' "$(SEL4_SDK)/board/qemu_virt_aarch64/release/include/sel4/shared_types_gen.h" >"$$tmp/info.inc"; \
	$(CC) -O2 -Wall -Werror -std=c11 \
		-iquote kernel/agentos-root-task/include -iquote "$$tmp" "$$dir/check.c" -o "$$tmp/check"; \
	timeout 10 "$$tmp/check"

.PHONY: qualification-trace-fold-replay qualification-trace-fold-screen
qualification-trace-fold-screen: export TRACE_FOLD_SCREEN := 1
qualification-trace-fold-replay qualification-trace-fold-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-fold
qualification-trace-fold-replay qualification-trace-fold-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::fold::rotation
qualification-trace-fold-replay qualification-trace-fold-screen: test-trace-fold

.PHONY: qualification-trace-frame-five-replay qualification-trace-frame-five-screen
qualification-trace-frame-five-screen: export FRAME_FIVE_SCREEN := 1
qualification-trace-frame-five-replay qualification-trace-frame-five-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-frame-five
qualification-trace-frame-five-replay qualification-trace-frame-five-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::rotation
qualification-trace-frame-five-replay qualification-trace-frame-five-screen: test-trace-frame-group

.PHONY: test-rebuilt-menu
test-rebuilt-menu:
	@test -n "$$PC_REBUILT" && test -n "$$PI_REBUILT"
	/usr/bin/timeout -k 5 180 cargo test --locked --offline -p xtask --test rebuilt_menu -- --include-ignored

.PHONY: export-local-installer-programs
export-local-installer-programs:
	@set -eu; umask 077; test -n "$$LOCAL_SOURCE_OUT"; mkdir -m 700 "$$LOCAL_SOURCE_OUT"; \
	out=$$(realpath "$$LOCAL_SOURCE_OUT"); work=$$(mktemp -d "$$out/.build.XXXXXXXX"); trap 'rm -rf -- "$$work"' EXIT; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --mode=0644 --format=ustar \
	  --transform='s|^boards/installer/local-rebuild.mk$$|Makefile|' \
	  --transform='s|^boards/installer/local-rebuild.sha256$$|programs.sha256|' \
	  -cf "$$work/setup-programs.tar" LICENSE tools/management/installer.c tools/media-writer/writer.c \
	    boards/installer/local-rebuild.mk boards/installer/local-rebuild.sha256; \
	tar -xf "$$work/setup-programs.tar" -C "$$work"; \
	$(MAKE) -C "$$work" all; \
	mv "$$work/setup-programs.tar" "$$out/"; \
	cd "$$out"; sha256sum setup-programs.tar
.PHONY: qualification-trace-trio-replay qualification-trace-trio-screen
qualification-trace-trio-screen: export TRIO_SCREEN := 1
qualification-trace-trio-replay qualification-trace-trio-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-trio
qualification-trace-trio-replay qualification-trace-trio-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::trio::rotation
qualification-trace-trio-replay qualification-trace-trio-screen: test-trace-frame-group

.PHONY: test-trace-fifo16 qualification-trace-fifo16-replay qualification-trace-fifo16-screen
.PHONY: test-trace-midfifo qualification-trace-midfifo-replay qualification-trace-midfifo-screen
trace_fifo_sources := kernel/agentos-root-task/include/contracts/child_spawn_contract.h \
  kernel/agentos-root-task/src/main.c services/log-drain/log_drain.c \
  services/serial-mux/serial_pd.c tests/child-spawn/parent_pd.c \
  tests/platform/test_serial_stall.c xtask/src/cmd_test.rs
test-trace-fifo16: private FIFO_PAIR := trio fifo16
test-trace-midfifo: private FIFO_PAIR := frame-mid midfifo
test-trace-fifo25: private FIFO_PAIR := all25 fifo25
test-trace-fifo32: private FIFO_PAIR := serial32 fifo32
test-trace-fifo16 test-trace-midfifo test-trace-fifo25 test-trace-fifo32: test-trace-frame-group
	@set -eu; umask 077; dir=docs/qualification/jan01; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	files='$(trace_fifo_sources)'; \
	set -- $(FIFO_PAIR); for profile in "$$@"; do \
		dst="$$work/$$profile"; mkdir "$$dst"; cp --parents $$files "$$dst"; \
		day="$$dir"; if test "$$profile" = fifo25 || test "$$profile" = fifo32; then day="$$dir/../jan02"; fi; \
		gzip -dc "$$day/trace-$$profile/trial.patch.gz" | patch -s -p1 -F0 -d "$$dst"; \
		$(CC) -O2 -std=c11 -Wall -Wextra -Werror -Wno-unused-function -iquote kernel/agentos-root-task/include "$$dst/tests/platform/test_serial_stall.c" -o "$$dst/stall"; \
		/usr/bin/timeout 10 "$$dst/stall"; \
	done; \
	gzip -dc "$$dir/trace-fifo16/extra.patch.gz" | patch -s -p1 -F0 -d "$$work/$$1"; \
	for f in $$files; do cmp "$$work/$$1/$$f" "$$work/$$2/$$f"; done; \
	$(CC) -O2 -std=c11 -Wall -Wextra -Werror -Wno-unused-function -iquote "$$work/$$2" -iquote kernel/agentos-root-task/include tests/platform/test_trace_fifo_space.c -o "$$work/space"; \
	/usr/bin/timeout 10 "$$work/space"; \
	echo "PASS: FIFO16 delta over $$1 and bounded PL011 stalls"
qualification-trace-fifo16-live: test-trace-fifo16
qualification-trace-fifo16-screen: export FIFO16_SCREEN := 1
qualification-trace-fifo16-replay qualification-trace-fifo16-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-fifo16
qualification-trace-fifo16-replay qualification-trace-fifo16-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::trio::fifo16::rotation
qualification-trace-fifo16-replay qualification-trace-fifo16-screen: test-trace-fifo16

.PHONY: test-keyboard-menu
test-keyboard-menu:
	/usr/bin/timeout -k 15 540 cargo test --locked --offline -p xtask --test keyboard_menu -- --include-ignored --skip ssh_installer --nocapture

.PHONY: test-ssh-menu
test-ssh-menu:
	/usr/bin/timeout -k 15 1200 cargo test --locked --offline -p xtask --test keyboard_menu -- --ignored --exact ssh_installer --nocapture

.PHONY: test-installer-fitted-loopback test-installer-ssh-targets test-installer-ssh-control-targets
test-installer-fitted-loopback test-installer-ssh-targets test-installer-ssh-control-targets: export SSH_RECHECK_FIT := 1
test-installer-ssh-targets: private override SSH_FITTED_TEST := fitted_targets
test-installer-ssh-control-targets: private override SSH_FITTED_TEST := fitted_control_targets
test-installer-fitted-loopback: private override SSH_FITTED_TEST := fitted_loopback
test-installer-fitted-loopback test-installer-ssh-targets test-installer-ssh-control-targets:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@if test "$@" != test-installer-fitted-loopback; then test -n "$$PI_READER"; fi
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::$(SSH_FITTED_TEST) --nocapture
	@test -s "$$MGMT_RESULT/attached" && test -s "$$MGMT_RESULT/pi5b"
	@grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"
	@if test "$@" != test-installer-fitted-loopback; then \
	  $(MAKE) $(patsubst test-%,check-%,$@); \
	fi

.PHONY: check-installer-ssh-targets check-installer-ssh-control-targets
check-installer-ssh-targets: private override SSH_TARGET_REPLAY := diagnostic_targets_archive
check-installer-ssh-control-targets: private override SSH_TARGET_REPLAY := control_targets_archive
check-installer-ssh-targets check-installer-ssh-control-targets:
	@test -n "$$MGMT_RESULT"
	@set -eu; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::stay::$(SSH_TARGET_REPLAY) >"$$log" || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -Fx 'test usb_boot::stay::$(SSH_TARGET_REPLAY) ... ok' "$$log"

.PHONY: test-installer-monitored check-installer-monitored test-installer-ssh-menu-targets test-pi-control-menu-targets test-ssh-local-keys-targets
test-installer-monitored: private override MONITOR_TEST := monitored_loopback
test-installer-ssh-menu-targets: private override MONITOR_TEST := menu_diagnostic
test-pi-control-menu-targets: private override MONITOR_TEST := menu_control
test-ssh-local-keys-targets: private override MONITOR_TEST := menu_keys
test-ssh-local-keys-targets: export AOS_EXPECT_PROMPT := 1
test-installer-monitored test-installer-ssh-menu-targets test-pi-control-menu-targets test-ssh-local-keys-targets: export SSH_RECHECK_FIT := 1
test-installer-monitored test-installer-ssh-menu-targets test-pi-control-menu-targets test-ssh-local-keys-targets:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@if test "$@" != test-installer-monitored; then test -n "$$PI_READER" && test -n "$$BOOT_RECEIPT"; fi
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::$(MONITOR_TEST) --nocapture
	@if test "$@" != test-installer-monitored; then test -s "$$MGMT_RESULT/targets.json"; fi
	@$(MAKE) GUEST_OS=none check-installer-monitored

check-installer-monitored:
	@test -n "$$MGMT_RESULT"
	@grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"
	@grep -Fx -- "$$INSTALLER_HOST_SHA256  host.pub" "$$MGMT_RESULT/SHA256SUMS"
	@set -eu; umask 077; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::stay::monitored_archive >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF 'test usb_boot::stay::monitored_archive ... ok' "$$log"

.PHONY: test-trace-serial-periods qualification-trace-serial-half-replay qualification-trace-serial-half-screen
test-trace-serial-periods: test-trace-frame-group
	@set -eu; dir=docs/qualification/jan01; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-frame-five/trial.patch.gz" >"$$work/base"; \
	for variant in seven half; do \
		case "$$variant" in seven) b=280; p=7000;; half) b=100; p=2500;; esac; \
		sed -e "s|200/5000 200/5000 2000/50000|200/5000 $$b/$$p 2000/50000|g" \
		    -e "s/serial ? 200u/serial ? $${b}u/" -e "s/serial ? 5000u/serial ? $${p}u/" \
		    -e "s/SVC_ID_SERIAL ? 200u/SVC_ID_SERIAL ? $${b}u/" -e "s/SVC_ID_SERIAL ? 5000u/SVC_ID_SERIAL ? $${p}u/" \
		    "$$work/base" >"$$work/expected"; \
		gzip -dc "$$dir/trace-serial-$$variant/trial.patch.gz" >"$$work/trial"; \
		cmp "$$work/expected" "$$work/trial"; \
	done; echo "PASS: serial budget, period, binding checks and markers only"
qualification-trace-serial-seven-live qualification-trace-serial-half-live: test-trace-serial-periods
qualification-trace-serial-half-screen: export HALF_SCREEN := 1
qualification-trace-serial-half-replay qualification-trace-serial-half-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-serial-half
qualification-trace-serial-half-replay qualification-trace-serial-half-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::trio::fifo16::half::rotation
qualification-trace-serial-half-replay qualification-trace-serial-half-screen: test-trace-serial-periods

.PHONY: media-unpack test-media-unpack
media-unpack:
	cargo build --locked --offline -p xtask --bin agentos-media
	mkdir -p _build/tools
	install -s -m 755 _build/cargo/debug/agentos-media _build/tools/agentos-media

test-media-unpack:
	cargo test --locked --offline -p xtask --test media_unpack

.PHONY: test-trace-requester-period
qualification-trace-requester-half-live: test-trace-requester-period
test-trace-requester-period: test-trace-frame-group
	@set -eu; dir=docs/qualification/jan01; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-frame-five/trial.patch.gz" >"$$work/base"; \
	sed -e 's|200/5000 200/5000 2000/50000|100/2500 200/5000 2000/50000|g' \
	    -e '/^+ .*sc_budget/s/? 200u :/? 100u :/' -e '/^+ .*sc_period/s/? 5000u :/? 2500u :/' \
	    "$$work/base" >"$$work/expected"; \
	gzip -dc "$$dir/trace-requester-half/trial.patch.gz" >"$$work/trial"; \
	cmp "$$work/expected" "$$work/trial"; echo "PASS: requester budget, period, checks and markers only"
.PHONY: qualification-trace-requester-half-replay qualification-trace-requester-half-screen
qualification-trace-requester-half-screen: export RQHALF_SCREEN := 1
qualification-trace-requester-half-replay qualification-trace-requester-half-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-requester-half
qualification-trace-requester-half-replay qualification-trace-requester-half-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::trio::fifo16::requester_half::stopped
qualification-trace-requester-half-replay qualification-trace-requester-half-screen: test-trace-requester-period

# Private Arm lab. The padding fault must be caught before any successful
# series receipt. A separate stock boot verifies patch removal.
.PHONY: qualification-trace-batch-register-fault
qualification-trace-batch-register-fault: test-trace-frame-group
	@set -eu; umask 077; test -n "$(TRACE_FRAME_LAB)" && test -n "$(SCHED_WORK)"; \
	src="$(CURDIR)/docs/qualification/jan01/trace-batch-register"; out=$$(realpath -m "$(SCHED_WORK)"); \
	cd "$(TRACE_FRAME_LAB)"; exec 9<.; flock -n 9; \
	test "$$(pwd -P)" = "$$(git rev-parse --show-toplevel)"; \
	test "$$(git rev-parse HEAD)" = "$$(cat "$$src/base")"; test -z "$$(git status --porcelain)"; \
	mkdir "$$out"; unset SCHED_WORK MAKEFLAGS MAKELEVEL MFLAGS MAKEOVERRIDES; \
	applied=; restore() { for p in $$applied; do git apply -R "$$out/$$p.patch" || exit 2; done; applied=; }; \
	trap restore EXIT; trap 'exit 130' INT TERM HUP; \
	for p in trial corrupt; do gzip -dc "$$src/$$p.patch.gz" >"$$out/$$p.patch"; \
		git apply "$$out/$$p.patch"; applied="$$p $$applied"; done; \
	for n in corrupt restored; do \
		f="$$out/$$n"; rc=0; \
		/usr/bin/timeout -k 10 580 make -j4 test-trace-paired QEMU_TEST_TIMEOUT=300 >"$$f.log" 2>&1 || rc=$$?; \
		restore; echo "$$rc" >"$$f.rc"; gzip -n "$$f.log"; \
		sha256sum _build/qemu_virt_aarch64/agentos.img >"$$f.sha256"; \
		sha256sum _build/qemu_virt_aarch64/child_spawn_parent.elf _build/qemu_virt_aarch64/log_drain.elf _build/qemu_virt_aarch64/serial_pd.elf >"$$f.elf"; \
		test -z "$$(git status --porcelain)"; \
		if test "$$n" = corrupt; then test "$$rc" = 2; \
			zgrep -Fxq 'FAIL [board=qemu_virt_aarch64]: [child-spawn-parent] FAIL compact batch shape' "$$f.log.gz"; \
		else test "$$rc" = 0; fi; \
	done

# Reconstruct both source paths without touching the launch checkout.
.PHONY: test-trace-batch-register
qualification-trace-batch-register-rx-live qualification-trace-batch-register-live qualification-trace-batch-register-fault: test-trace-batch-register
test-trace-batch-register:
	@set -eu; src="$$PWD/docs/qualification/jan01/trace-batch-register"; \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	git archive "$$(cat "$$src/base")" kernel/agentos-root-task/include/contracts/child_spawn_contract.h kernel/agentos-root-task/include/contracts/serial_contract.h \
	    kernel/agentos-root-task/src/main.c services/log-drain/log_drain.c services/serial-mux/serial_pd.c \
	    tests/child-spawn/parent_pd.c xtask/src/cmd_test.rs >"$$tmp/base.tar"; \
	cd "$$tmp"; mkdir trial delta; tar xf base.tar -C trial; tar xf base.tar -C delta; \
	gzip -dc "$$src/trial.patch.gz" >trial.patch; gzip -dc "$$src/delta.patch.gz" >delta.patch; \
	gzip -dc "$$src/../trace-frame-five/trial.patch.gz" >five.patch; \
	(cd trial && git apply ../trial.patch); \
	(cd delta && git apply ../five.patch && git apply ../delta.patch); \
	diff -r trial delta; gzip -dc "$$src/corrupt.patch.gz" >corrupt.patch; \
	(cd trial && git apply ../corrupt.patch); \
	test "$$(grep -Fc "d = clients[slot].err_flags | (UINT64_C(1) << 32);" trial/services/serial-mux/serial_pd.c)" = 1; \
	sed -i 's/d = clients\[slot\]\.err_flags | (UINT64_C(1) << 32);/d = clients[slot].err_flags;/' trial/services/serial-mux/serial_pd.c; \
	diff -r trial delta; echo "PASS: five plus compact batch delta and isolated padding injection"
.PHONY: qualification-trace-batch-register-replay qualification-trace-batch-register-screen
qualification-trace-batch-register-screen: export REGBATCH_SCREEN := 1
qualification-trace-batch-register-replay qualification-trace-batch-register-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-batch-register
qualification-trace-batch-register-replay qualification-trace-batch-register-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::trio::fifo16::batch_register::rotation
qualification-trace-batch-register-replay qualification-trace-batch-register-screen: test-trace-batch-register test-trace-frame-group

.PHONY: management-client test-management-client
.PHONY: test-management-ssh
test-host: test-management-ssh
test-management-ssh:
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --bin agentos-ssh --bin agentos-console --test pair_console

management-client:
	cargo build --locked --offline -p xtask --bin agentos-ssh --bin agentos-place --bin agentos-console
	mkdir -p _build/tools
	install -s -m 755 _build/cargo/debug/agentos-ssh _build/tools/agentos-ssh
	install -s -m 755 _build/cargo/debug/agentos-place _build/tools/agentos-place
	install -s -m 755 _build/cargo/debug/agentos-console _build/tools/agentos-console

test-management-client: management-client
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	SSH_RECHECK_FIT=1 /usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::access::operator --nocapture
	@jq -e '.passed and .writable_disks == 0 and .revoked' "$$MGMT_RESULT/result.json"
	sha256sum -c "$$MGMT_RESULT/client.sha256"

.PHONY: test-management-client-handoff
test-management-client test-management-client-handoff: export AOS_ACCESS_INSTALLED := 1
test-management-client-handoff: management-client
	$(MAKE) GUEST_OS=none test-installer-monitored
	@jq -e '.revoked and .stale_denied and .display_frames == 1 and .uart_frames == 2 and .text_frames == 2' "$$MGMT_RESULT/operator.json"
	sha256sum -c "$$MGMT_RESULT/client.sha256"
.PHONY: qualification-trace-frame-mid-replay qualification-trace-frame-mid-screen
qualification-trace-frame-mid-screen: export FRAME_MID_SCREEN := 1
qualification-trace-frame-mid-replay qualification-trace-frame-mid-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-frame-mid
qualification-trace-frame-mid-replay qualification-trace-frame-mid-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::mid_rotation
qualification-trace-frame-mid-replay qualification-trace-frame-mid-screen: test-trace-frame-group test-trace-frame-mid

.PHONY: test-trace-frame-mid
qualification-trace-frame-mid-live: test-trace-frame-mid
test-trace-frame-mid:
	@set -eu; dir="$(CURDIR)/docs/qualification/jan01"; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-frame-five/trial.patch.gz" >"$$work/base"; \
	sed 's/200\/5000 200\/5000/1000\/25000 1000\/25000/g;s/ 200u / 1000u /g;s/ 5000u / 25000u /g' "$$work/base" >"$$work/expected"; \
	gzip -dc "$$dir/trace-frame-mid/trial.patch.gz" >"$$work/trial"; \
	test "$$(grep -Ec '1000u|25000u|1000/25000' "$$work/trial")" = 6; cmp "$$work/expected" "$$work/trial"

# Replay the private fitted transfer. Supply no host disk or unverified path
# to QEMU. Each input is freshly unpacked under a private temporary directory.
.PHONY: test-fitted-readback
test-fitted-readback: media-unpack media-readback
	@set -eu; umask 077; \
	lab=$$(mktemp -d /var/tmp/agentos-cold.XXXXXXXX); echo "Evidence: $$lab"; \
	mkdir -p "$$lab/root/dev" "$$lab/root/sys"; \
	cp _build/tools/agentos-readback "$$lab/root/check"; \
	$(CC) -static -Wall -Wextra -Werror -O2 tools/media-writer/test-init.c -o "$$lab/root/init"; \
	ldd "$$lab/root/check" | awk '/=> \// {print $$3} $$1 ~ /^\// {print $$1}' | \
	  xargs -r cp -L --parents -t "$$lab/root"; \
	zstd -dc "$$USB_MODULE" >"$$lab/root/usb.ko"; \
	kernel=$$(realpath "$$USB_KERNEL"); receiver=$$(realpath _build/tools/agentos-media); \
	pins=docs/qualification/jan01/fitted-transfer/full; \
	manifest=$$(awk '$$2=="transfer/media.json"{print $$1}' "$$pins/kit.sha256"); \
	cp "$$pins/fitted-boot.json" "$$lab/pins"; cd "$$lab"; \
	for board in setup pc99 pi5b swapped; do \
	  disk=$$board; role=$$board; bytes=8000000000; \
	  if test "$$board" = swapped; then disk=setup; role=pc99; \
	  else "$$receiver" --setup-bytes 8000000000 unpack "$$TRANSFER_DIR" "$$manifest" 8000000000 16000000000 "$$board" "$$lab/$$board.raw" >"$$board.json"; fi; \
	  if test "$$board" = pi5b; then bytes=16000000000; fi; \
	  if test "$$role" = setup; then sha=$$(jq -er .installer pins); \
	  else sha=$$(jq -er --arg id "$$role" '.targets[]|select(.board==$$id)|.sha256' pins); fi; \
	  printf '%s\n' "$$sha" >root/sha; (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initrd; \
	  log="$$board.log"; \
	  /usr/bin/timeout -k 5 600 qemu-system-x86_64 \
	    -enable-kvm -cpu host -m 1536 -no-reboot -display none -serial stdio -monitor none -nic none \
	    -kernel "$$kernel" -initrd initrd -append "console=ttyS0 rootfstype=ramfs quiet panic=1 CHECK_BYTES=$$bytes INSPECT_FIRST=1" \
	    -device qemu-xhci -drive if=none,id=target,file="$$disk.raw",format=raw,readonly=on \
	    -device usb-storage,drive=target,serial=AOS-SCRATCH,removable=on >"$$log" 2>&1; \
	  grep -F "/dev/sda  $$bytes bytes  USB AOS-SCRATCH" "$$log" | grep -F 'read-only'; \
	  if test "$$board" = swapped; then grep -F 'Stopped: SHA-256 mismatch' "$$log"; \
	    grep -F 'writer-exit=1' "$$log"; ! grep -qF 'Verified read-only' "$$log" || exit 1; \
	  else grep -F 'Verified read-only /dev/sda USB AOS-SCRATCH seq ' "$$log" | grep -F " bytes $$bytes SHA-256 $$sha"; \
	    grep -F 'writer-exit=0' "$$log"; fi; \
	  printf '{"scenario":"%s","passed":true}\n' "$$board" >>results.jsonl; \
	done

# Private, exact fitted diagnostic replay only. Do not include arbitrary
# contents of the operator directory or any SSH enrollment files.
.PHONY: export-fitted-readback
export-fitted-readback: media-writer media-readback media-unpack
	@set -eu; umask 077; test -n "$$TRANSFER_DIR"; test -n "$$PRIVATE_OUT"; \
	mkdir -m700 -- "$$PRIVATE_OUT"; out=$$(realpath "$$PRIVATE_OUT"); \
	e="$(CURDIR)/docs/qualification/jan01/media-readback"; \
	$(MAKE) GUEST_OS=none LOCAL_SOURCE_OUT="$$out/src" export-local-installer-programs; \
	root="$$out/files"; mkdir -m700 "$$root" "$$root/transfer"; \
	for name in media.json agentos-setup-x86_64.raw.zst agentos-pc99.raw.zst agentos-pi5b.raw.zst; do \
	  f="$$TRANSFER_DIR/$$name"; test -f "$$f" && test ! -L "$$f" || exit 1; \
	  test "$$(stat -c %s -- "$$f")" -le 33554432; \
	  install -m600 -- "$$f" "$$root/transfer/$$name"; \
	done; \
	install -m700 _build/tools/agentos-write _build/tools/agentos-readback _build/tools/agentos-media "$$root/"; \
	install -m600 LICENSE "$$e/START.md" "$$e/capacities.json" "$$e/SHA256SUMS" "$$out/src/setup-programs.tar" "$$root/"; \
	install -m600 "$$e/OPERATOR.md" "$$root/READBACK.md"; \
	install -m600 "$$e/../fitted-transfer/OPERATOR.md" "$$root/UNPACK.md"; \
	install -m600 "$$e/../fitted-transfer/full/fitted-boot.json" "$$root/tested.json"; \
	install -m600 tools/media-writer/README.md "$$root/WRITER.md"; \
	cd "$$root"; sha256sum --strict -c SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf ../private.tar .; \
	cd ..; sha256sum --strict -c "$$e/kit.sha256"

# Build with make -f boards/qemu-aarch64/control.mk after private extraction.
.PHONY: export-arm-control-sources
export-arm-control-sources:
	@set -eu; umask 077; test -n "$$CONTROL_SOURCE_OUT"; \
	mkdir -- "$$CONTROL_SOURCE_OUT"; dest=$$(realpath "$$CONTROL_SOURCE_OUT"); \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	$(MAKE) GUEST_OS=none PI_SOURCE_OUT="$$tmp/pi" export-pi-sources; \
	(cd "$$tmp/pi" && sha256sum --strict -c "$(CURDIR)/docs/qualification/jan01/usb-rebuild/kit.sha256"); \
	mkdir "$$tmp/src"; tar xf "$$tmp/pi/pi-sources.tar" -C "$$tmp/src"; \
	set -- boards/qemu-aarch64/control.mk boards/qemu-aarch64/admission.sha256 \
	  boards/rpi5/port.c boards/rpi5/port.caps boards/rpi5/port.xml \
	  kernel/agentos-root-task/include/contracts/arm_port.h platform/include/platform/arm_port.h \
	  libvmm/dep/sddf/LICENSE.md libvmm/dep/sddf/LICENSES/BSD-2-Clause.txt \
	  libvmm/dep/sddf/include/sddf/serial/queue.h libvmm/dep/sddf/include/sddf/util/fence.h \
	  libvmm/dep/sddf/include/sddf/util/util.h libvmm/dep/sddf/include/sddf/util/custom_libc/string.h; \
	cp --parents "$$@" "$$tmp/src/"; cd "$$tmp/src"; \
	sha256sum sources.sha256 "$$@" >control.sha256; \
	tar --format=gnu --sort=name --owner=0 --group=0 --numeric-owner --mode=u=rwX,go= --mtime=@1720396800 -cf "$$dest/kit.partial" .; \
	cd "$$dest"; mv kit.partial control-sources.tar; sha256sum control-sources.tar >SHA256SUMS; cat SHA256SUMS

# Offline admission builds only. No SSH identities, installer or runtime files.
.PHONY: export-qemu-pair-sources
export-qemu-pair-sources:
	@set -eu; umask 077; test -n "$$PAIR_SOURCE_OUT"; \
	mkdir -- "$$PAIR_SOURCE_OUT"; dest=$$(realpath "$$PAIR_SOURCE_OUT"); \
	tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	$(MAKE) GUEST_OS=none PC_SOURCE_OUT="$$tmp/pc" export-pc-sources; \
	$(MAKE) GUEST_OS=none CONTROL_SOURCE_OUT="$$tmp/arm" export-arm-control-sources; \
	mkdir "$$tmp/files"; \
	cp "$$tmp/pc/pc-sources.tar.zst" "$$tmp/arm/control-sources.tar" boards/installer/pc-admission.sha256 "$$tmp/files"; \
	cp boards/installer/pair-control.mk "$$tmp/files/Makefile"; \
	cd "$$tmp/files"; sha256sum --strict -c "$(CURDIR)/docs/qualification/jan01/usb-pcbuild/SHA256SUMS"; \
	sha256sum --strict -c "$(CURDIR)/docs/qualification/jan01/arm-control-rebuild/kit.sha256"; \
	sha256sum Makefile pc-admission.sha256 pc-sources.tar.zst control-sources.tar >SHA256SUMS; \
	tar --format=gnu --sort=name --owner=0 --group=0 --numeric-owner --mode=u=rwX,go= --mtime=@1720396800 -cf "$$dest/kit.partial" .; \
	cd "$$dest"; mv kit.partial pair-sources.tar; sha256sum pair-sources.tar >SHA256SUMS; cat SHA256SUMS

# Separate lab profiles. Require a pristine verified Pi kit build.
.PHONY: arm-primary-images test-arm-primary
arm-primary-images:
	@set -eu; umask 077; test -n "$$PRIMARY_OUT"; test -n "$$ARM_LINK_BUILD"; \
	mkdir -m700 "$$PRIMARY_OUT"; \
	(cd "$$ARM_LINK_BUILD" && sha256sum --strict -c "$(CURDIR)/boards/rpi5/rebuild.sha256"); \
	cp "$$ARM_LINK_BUILD/sdk.tar.gz" "$$PRIMARY_OUT/"; \
	(cd "$$PRIMARY_OUT" && grep "  sdk.tar.gz$$" "$(CURDIR)/boards/rpi5/inputs.sha256" | sha256sum --strict -c - && tar xf sdk.tar.gz); \
	dtb="$$ARM_LINK_BUILD/fw/bcm2712-rpi-5-b.dtb"; uart=/soc@107c000000/serial@7d001000; \
	test "$$(fdtget "$$dtb" /aliases serial10)" = "$$uart"; \
	test "$$(fdtget -tx "$$dtb" /soc@107c000000 ranges)" = "0 10 0 80000000"; \
	test "$$(fdtget -tx "$$dtb" "$$uart" reg)" = '7d001000 200'; \
	test "$$(fdtget "$$dtb" "$$uart" status)" = okay; \
	test "$$(fdtget -tx "$$dtb" "$$uart" clocks)" = 'e f'; \
	test "$$(fdtget -tx "$$dtb" /clocks/clk-uart phandle)" = e; \
	test "$$(fdtget -tu "$$dtb" /clocks/clk-uart clock-frequency)" = 9216000; \
	for t in qemu_virt_aarch64 rpi5b_2gb; do \
	  $(MAKE) -f boards/rpi5/primary.mk SDK_ROOT="$$PRIMARY_OUT" TARGET=$$t OUT="$$PRIMARY_OUT/$$t"; \
	done
	/usr/bin/timeout -k 10 600 $(MAKE) -C "$$PRIMARY_OUT" -f "$(CURDIR)/boards/rpi5/primary-media.mk" REPO="$(CURDIR)" primary-media
	@cd "$$PRIMARY_OUT" && sha256sum --strict -c "$(CURDIR)/boards/rpi5/primary.sha256"

test-arm-primary:
	@set -eu; test -n "$$PRIMARY_OUT"; cd "$$PRIMARY_OUT"; sha256sum --strict -c "$(CURDIR)/boards/rpi5/primary.sha256"
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --lib -- --ignored --exact cmd_test::qualification::arm::port::primary::handoff --nocapture
	@jq -e '.passed and .exchanges == 520 and .corrupt_refused and (.physical == false)' "$$PRIMARY_OUT/test/result.json"

.PHONY: test-arm-primary-ssh
test-arm-primary-ssh:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --exact primary::framing uart::serial_input_guards
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::handoff --nocapture
	@jq -e '.passed and .revoked and .disconnect and .replies == 14 and .physical == false' "$$MGMT_RESULT/result.json"

# Separate from the receive-only management-uart. FD 0 carries write authority.
.PHONY: management-primary
management-primary:
	@cargo run --locked --offline -q -p xtask --bin agentos-primary

.PHONY: test-primary-install
test-primary-install: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 480 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::keyboard --nocapture
	@jq -e '.passed and .same_disks and .arm_replies == 14 and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: test-primary-placement test-primary-host-pair test-primary-pressure
test-primary-placement: private PRIMARY_CASE := pair
test-primary-host-pair: private PRIMARY_CASE := host_pair
test-primary-pressure: private PRIMARY_CASE := pressure_pair
test-primary-placement test-primary-host-pair test-primary-pressure: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::$(PRIMARY_CASE) --nocapture
	@jq -e '.passed and .same_disks and .arm_replies == 14 and .pc_boot and .withheld_reconciled and (.managers|length)==4 and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: test-primary-manager-loss
test-primary-manager-loss: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::manager_loss --nocapture
	@jq -e '.passed and .same_disks and .manager_loss and (.managers|length)==3 and .pc_boot and .physical == false' "$$MGMT_RESULT/result.json"
	@jq -e 'length == 5 and ([.[]|select(.unconfirmed)]|length)==3 and ([.[]|select(.historical)]|length)==2' "$$MGMT_RESULT/runtime/inventory.json"

.PHONY: test-trace-all25
qualification-trace-all25-live: test-trace-all25
test-trace-all25: test-trace-frame-mid
	@set -eu; dir="$(CURDIR)/docs/qualification/jan01"; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-trio/trial.patch.gz" >"$$work/base"; \
	sed 's@200/5000@1000/25000@g;s/ 200u/ 1000u/g;s/ 5000u/ 25000u/g' "$$work/base" >"$$work/expected"; \
	gzip -dc "$$dir/trace-all25/trial.patch.gz" >"$$work/trial"; \
	test "$$(grep -Ec '1000u|25000u|1000/25000' "$$work/trial")" = 6; cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"
.PHONY: qualification-trace-all25-replay qualification-trace-all25-screen
qualification-trace-all25-screen: export ALL25_SCREEN := 1
qualification-trace-all25-replay qualification-trace-all25-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-all25
qualification-trace-all25-replay qualification-trace-all25-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::all25_rotation
qualification-trace-all25-replay qualification-trace-all25-screen: test-trace-frame-group test-trace-all25

# Exact keyboard diagnostic profiles. Keep the transfer and its
# matching source replay together. Publish only after all checks succeed.
.PHONY: export-writer-rehearsal export-fitted-rehearsal
export-writer-rehearsal export-fitted-rehearsal:
	@if test "$${REHEARSAL_SHA256+x}" = x; then \
	  case "$$REHEARSAL_SHA256" in *[!0123456789abcdef]*) valid=no ;; *) valid=yes ;; esac; \
	  test "$$valid" = yes && test "$${#REHEARSAL_SHA256}" = 64 || \
	    { echo "Expected a lowercase SHA-256 for private.tar" >&2; exit 1; }; fi
	# Debug paths can affect the build ID even when stripped after linking.
	# Keep private exports separate from the historical readback build.
	CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0 cargo build --locked --offline -p xtask --bin agentos-media --target-dir _build/receiver-cargo
	@set -eu; umask 077; test -n "$$PRIVATE_OUT"; mkdir -m700 -- "$$PRIVATE_OUT"; \
	out=$$(realpath "$$PRIVATE_OUT"); work=$$(mktemp -d "$$out/.work.XXXXXXXX"); \
	trap 'rm -rf -- "$$work"' EXIT; \
	case "$@" in \
	  export-writer-rehearsal) profile=writer; guide=writer-rebuild; pc=136315392; pi=251659776; set -- ;; \
	  export-fitted-rehearsal) profile=fitted; guide=fitted-inventory; pc=8000000000; pi=16000000000; set -- --setup-bytes 8000000000 ;; \
	esac; \
	$(MAKE) GUEST_OS=none MGMT_RESULT="$$work/check" inventory-$$profile-transfer; \
	$(MAKE) GUEST_OS=none LOCAL_SOURCE_OUT="$$work/src" export-local-installer-programs; \
	root="$$work/files"; mkdir "$$root"; mv "$$work/check/transfer" "$$root/"; \
	install -s -m700 _build/receiver-cargo/debug/agentos-media "$$root/"; \
	guide=docs/qualification/jan01/$$guide; \
	install -m600 LICENSE "$$work/src/setup-programs.tar" "$$guide/START.md" "$$root/"; \
	test -s "$$root/START.md"; \
	if test "$$profile" = fitted; then \
	  install -m600 "$$work/check/tested.json" "$$work/check/disks.sha256" "$$root/"; \
	else install -m600 "$$guide/disks.sha256" "$$root/"; fi; \
	cd "$$root"; ./agentos-media "$$@" verify transfer "$$TRANSFER_SHA256" "$$pc" "$$pi"; \
	set -- LICENSE START.md disks.sha256 agentos-media setup-programs.tar; \
	if test "$$profile" = fitted; then set -- "$$@" tested.json; fi; \
	sha256sum "$$@" transfer/* >SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf "$$work/private.tar" .; \
	if test "$${REHEARSAL_SHA256+x}" = x; then \
	  digest=$$(sha256sum <"$$work/private.tar"); \
	  test "$${digest%% *}" = "$$REHEARSAL_SHA256" || { echo "Rebuilt private.tar digest mismatch" >&2; exit 1; }; fi; \
	mv "$$work/private.tar" "$$out/"; cd "$$out"; sha256sum private.tar

.PHONY: installer-pi-control-kit qualification-rehearse-pi-control
installer-pi-control-kit: check-installer-local
	AOS_PI_CONTROL=1 cargo xtask qualify installer-local-kit
qualification-rehearse-pi-control:
	AOS_PI_CONTROL=1 cargo xtask qualify rehearse

.PHONY: test-installer-pi-control-ssh
test-installer-pi-control-ssh:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::pi_control --nocapture
	@jq -e '.passed and .physical == false and .pi_executed == false and (.disks.pi5b.source_sha256 == "7fd07cf4b6de33e593473a3c8e9700135f4fe9512bae2d46d7708c1a7b496aef")' "$$MGMT_RESULT/result.json"
	@jq -e '.root_pty and .menu_cancel and .wrong_host_denied and .wrong_operator_denied and .revoked and .pi_uart_control' "$$MGMT_RESULT/access.json"

.PHONY: enroll-pi-control test-fitted-pi-control
enroll-pi-control: private_case := export_control
test-fitted-pi-control: private_case := fitted_control
test-fitted-pi-control: export SSH_RECHECK_FIT := 1
enroll-pi-control test-fitted-pi-control:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::$(private_case) --nocapture
	@jq -e '.passed and .physical == false and .pi_executed == false' "$$MGMT_RESULT/result.json"
	@jq -e '.pi_uart_control and .revoked and .root_pty' "$$MGMT_RESULT/access.json"
	@if test "$@" = test-fitted-pi-control; then grep -Fx -- "$$SSH_SETUP_SHA256  installer.raw" "$$MGMT_RESULT/SHA256SUMS"; else test -f "$$INSTALLER_PRIVATE_EXPORT/installer.raw"; fi

.PHONY: fit-pi-control-ssh
fit-pi-control-ssh:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT" && test -n "$$SSH_SETUP_RAW"
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::ssh_fit::rotate_control --nocapture
	@jq -e '.passed and .pi_uart_control and .physical == false and (.sessions | length == 3)' "$$MGMT_RESULT/result.json"

.PHONY: test-primary-auto-fence
test-primary-auto-fence: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::auto_fence --nocapture
	@jq -e '.passed and .same_disks and .manager_loss and .automatic_fence and (.managers|length)==3 and .pc_boot and .physical == false' "$$MGMT_RESULT/result.json"
	@jq -e '.pidfd and .signal == 9 and .qmp_quit == false and (.exit_observed_us | type == "number" and . >= 0 and . < 2000000)' "$$MGMT_RESULT/runtime/cut/fence.json"
	@jq -e 'length == 5 and ([.[]|select(.unconfirmed)]|length)==3 and ([.[]|select(.historical)]|length)==2' "$$MGMT_RESULT/runtime/inventory.json"

.PHONY: test-pi-control-monitored test-pi-control-debug
test-pi-control-monitored test-pi-control-debug: export SSH_RECHECK_FIT := 1
test-pi-control-monitored:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 3000 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::monitored_control --nocapture
	@jq -e '.pi_uart_control' "$$MGMT_RESULT/result.json"
	@$(MAKE) GUEST_OS=none check-installer-monitored

test-pi-control-debug:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::control_gateway --nocapture
	@test -s "$$MGMT_RESULT/suffix"
	@jq -e --arg pin "$$SSH_SETUP_SHA256" '.passed and .pi_uart_control and .installer_sha256 == $$pin and .writable_disks == 0' "$$MGMT_RESULT/result.json"
.PHONY: test-trace-serial17 test-trace-serial32
qualification-trace-serial17-live: test-trace-serial17
qualification-trace-serial32-live: test-trace-serial32
test-trace-serial17 test-trace-serial32: test-trace-frame-mid
	@set -eu; dir="$(CURDIR)/docs/qualification/jan01"; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	case "$@" in test-trace-serial17) period=17000 ;; test-trace-serial32) period=32000 ;; *) exit 2 ;; esac; \
	budget=$$((period / 25)); \
	gzip -dc "$$dir/trace-frame-mid/trial.patch.gz" >"$$work/base"; \
	sed -e "s@1000/25000 2000/50000@$$budget/$$period 2000/50000@g" \
	    -e "s/serial ? 1000u/serial ? $${budget}u/g" -e "s/serial ? 25000u/serial ? $${period}u/g" \
	    -e "s/SVC_ID_SERIAL ? 1000u/SVC_ID_SERIAL ? $${budget}u/g" -e "s/SVC_ID_SERIAL ? 25000u/SVC_ID_SERIAL ? $${period}u/g" \
	    "$$work/base" >"$$work/expected"; \
	gzip -dc "$$dir/$(patsubst test-%,%,$@)/trial.patch.gz" >"$$work/trial"; \
	test "$$(grep -Ec "$${budget}u|$${period}u|$$budget/$$period" "$$work/trial")" = 6; \
	cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"
.PHONY: qualification-trace-serial17-replay qualification-trace-serial17-screen
qualification-trace-serial17-screen: export SERIAL17_SCREEN := 1
qualification-trace-serial17-replay qualification-trace-serial17-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-serial17
qualification-trace-serial17-replay qualification-trace-serial17-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::serial17_rotation
qualification-trace-serial17-replay qualification-trace-serial17-screen: test-trace-frame-group test-trace-serial17
.PHONY: qualification-trace-serial32-replay qualification-trace-serial32-screen
qualification-trace-serial32-screen: export SERIAL32_SCREEN := 1
qualification-trace-serial32-replay qualification-trace-serial32-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-serial32
qualification-trace-serial32-replay qualification-trace-serial32-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::serial32_rotation
qualification-trace-serial32-replay qualification-trace-serial32-screen: test-trace-frame-group test-trace-serial32

.PHONY: test-primary-bridge-loss
test-primary-bridge-loss: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::bridge_loss --nocapture
	@jq -e '.passed and .same_disks and .manager_loss == false and .automatic_fence and (.managers|length)==3 and .pc_boot and .physical == false' "$$MGMT_RESULT/result.json"
	@jq -e 'length == 5 and ([.[]|select(.unconfirmed)]|length)==3 and ([.[]|select(.historical)]|length)==2' "$$MGMT_RESULT/runtime/inventory.json"

.PHONY: test-control-usb-progress
test-control-usb-progress: export SSH_RECHECK_FIT := 1
test-control-usb-progress:
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::usb_progress::exercise --nocapture
	@jq -e '.passed and .replies == 6 and .physical == false and .pi_executed == false' "$$MGMT_RESULT/result.json"

.PHONY: test-control-usb-uncertain
test-control-usb-uncertain: export SSH_RECHECK_FIT := 1
test-control-usb-uncertain:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::usb_progress::uncertain --nocapture
	@jq -e '.passed and .injected and .replay_denied and .inspection_denied and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: management-place-usb management-reconcile-usb management-history-usb
management-place-usb:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- usb-progress
management-reconcile-usb:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- usb-reconcile
management-history-usb:
	cargo run --locked --offline -q -p xtask --bin agentos-place -- usb-history

.PHONY: test-control-usb-portable test-control-usb-recovery test-control-usb-enrolled test-control-usb-submit test-control-usb-interrupted
test-control-usb-portable test-control-usb-recovery test-control-usb-enrolled test-control-usb-submit test-control-usb-interrupted: export SSH_RECHECK_FIT := 1
test-control-usb-portable test-control-usb-recovery test-control-usb-enrolled test-control-usb-submit test-control-usb-interrupted:
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::usb_progress::placement::$(patsubst test-control-usb-%,%,$@) --nocapture
	@jq -e '.passed and .replies == 6 and .physical == false and .pi_executed == false' "$$MGMT_RESULT/result.json"
	@jq -e '.historical and .intent.job=="usb-progress" and .intent.serial=="AOS-LAB" and .intent.manager_request==.receipt.request' "$$MGMT_RESULT/history.json"

qualification-trace-midfifo-live: test-trace-midfifo
qualification-trace-midfifo-screen: export MIDFIFO_SCREEN := 1
qualification-trace-midfifo-replay qualification-trace-midfifo-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-midfifo
qualification-trace-midfifo-replay qualification-trace-midfifo-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::midfifo_rotation
qualification-trace-midfifo-replay qualification-trace-midfifo-screen: test-trace-midfifo

.PHONY: test-control-usb-manager-loss
test-control-usb-manager-loss: export SSH_RECHECK_FIT := 1
test-control-usb-manager-loss:
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::usb_progress::placement::manager_loss --nocapture
	@jq -e '.passed and .automatic_fence and .unconfirmed and .replies == 3 and .reap_us < 2000000 and .physical == false' "$$MGMT_RESULT/result.json"
	@cmp "$$MGMT_RESULT/reserved.json" "$$MGMT_RESULT/after.json"
	@cmp "$$MGMT_RESULT/observed.tx" "$$MGMT_RESULT/wire.tx"

.PHONY: test-installed-usb-pair
test-installed-usb-pair: export SSH_RECHECK_FIT := 1
test-installed-usb-pair: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$USB_INSTALLER_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 780 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::usb_pair --nocapture
	@jq -e '.passed and .same_disks and .pc_boot and .withheld_reconciled and (.managers|length)==5 and .physical == false' "$$MGMT_RESULT/result.json"
	@jq -e '.passed and .replies == 6 and .physical == false and .pi_executed == false' "$$MGMT_RESULT/usb/result.json"
	@jq -e '.historical and .intent.job=="usb-progress" and .intent.manager_request==.receipt.request' "$$MGMT_RESULT/usb/history.json"

.PHONY: test-primary-host-replay test-primary-host-screen
test-primary-host-screen: export PRIMARY_HOST_SCREEN := 1
test-primary-host-replay test-primary-host-screen:
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --exact primary::host::replay --nocapture

.PHONY: test-primary-pressure-replay
test-primary-pressure-replay:
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- primary::host::pressure_ --nocapture

.PHONY: test-primary-pressure-held
test-primary-pressure-held: check-installer-admission-local
	@test -n "$$PRIMARY_OUT" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 5 600 taskset -c 0,2,4,6 cargo test --locked --offline -p xtask --test management -- --ignored --exact primary::host::held --nocapture
	@jq -e '.passed and .held and .observations == 2 and .placement_confirmed == false and .physical == false' "$$MGMT_RESULT/result.json"

.PHONY: test-primary-inspection-replay
test-primary-inspection-replay:
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --exact primary::host::inspection_replay installed_pc::failed_submission_identity installed_pc::completed_inspection archive_member_bounds

# Isolated direct-loader screen. Never replace a reviewed disk or its pins.
.PHONY: arm-progress-images test-arm-progress-period arm-progress-half-images test-arm-progress-half
.PHONY: arm-progress-uart-images test-arm-progress-uart
arm-progress-images: private override ARM_VARIANT := burst
arm-progress-half-images: private override ARM_VARIANT := half
arm-progress-uart-images: private override ARM_VARIANT := uart
arm-progress-images: private override ARM_PIN := 34d9a6aabfd0218e89c2fa67b9d62858e48ba32704ea51320b802ddaa05aeecd
arm-progress-half-images: private override ARM_PIN := f05f4c05c13b272250312fe086ec6643208cfaf9323cb5d61f3dd370b3bc285e
arm-progress-uart-images: private override ARM_PIN := be52cc6e0a2c65dc4f896ff8ae8445d52f7febb7c1608422b360079c3bce59c4
arm-progress-images arm-progress-half-images arm-progress-uart-images:
	@set -eu; umask 077; : "$${ARM_INPUTS:?}" "$${ARM_PERIOD_OUT:?}"; \
	mkdir -m700 "$$ARM_PERIOD_OUT"; root=$$(realpath "$$ARM_PERIOD_OUT"); \
	cp "$$ARM_INPUTS/sdk.tar.gz" "$$root/"; \
	head -1 boards/rpi5/inputs.sha256 >"$$root/sdk.sha256"; \
	(cd "$$root"; sha256sum --strict -c sdk.sha256; tar xzf sdk.tar.gz); \
	candidate=$(ARM_VARIANT); \
	for variant in stock $$candidate; do \
	  out="$$root/$$variant"; \
	  $(MAKE) -f boards/rpi5/admission.mk all SDK="$$root/microkit-sdk-2.3.1" OUT="$$out" TARGET=qemu_virt_aarch64; \
	  sed -e '/^<system>$$/r boards/rpi5/port.xml' \
	    -e 's|<protection_domain name="controller" priority="100">|<protection_domain name="controller" priority="97" budget="1000" period="10000">\n        <map mr="front" vaddr="0x5002000" perms="rw"/>|' \
	    boards/rpi5/admission.system >"$$out/port.system"; \
	  if test "$$variant" = half; then \
	    sed -i '/name="first" priority=/s/budget="2000" period="10000"/budget="1000" period="5000"/' "$$out/port.system"; \
	    grep -F 'name="first" priority="103" id="1" budget="1000" period="5000"' "$$out/port.system"; \
	  elif test "$$variant" = uart; then \
	    sed -i -e '/name="serial_.*" priority=/s/budget="500" period="10000"/budget="250" period="5000"/' \
	      -e '/name="controller" priority=/s/budget="1000" period="10000"/budget="500" period="5000"/' "$$out/port.system"; \
	    test "$$(grep -c 'name="serial_.*" priority=.*budget="250" period="5000"' "$$out/port.system")" = 2; \
	    grep -F 'name="controller" priority="97" budget="500" period="5000"' "$$out/port.system"; \
	  elif test "$$variant" = burst; then \
	    sed -i '/name="first" priority=/s/budget="2000" period="10000"/budget="5000" period="25000"/' "$$out/port.system"; \
	    grep -F 'name="first" priority="103" id="1" budget="5000" period="25000"' "$$out/port.system"; fi; \
	  $(MAKE) -f boards/rpi5/admission.mk port SDK="$$root/microkit-sdk-2.3.1" OUT="$$out" TARGET=qemu_virt_aarch64; \
	  sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$$out/port-report.txt" >"$$out/caps"; \
	  grep -Fx '# CNode Details' "$$out/caps"; \
	done; cd "$$root"; cmp stock/caps $$candidate/caps; \
	for file in stock/*.elf; do cmp "$$file" "$$candidate/$${file#stock/}"; done; \
	sha256sum stock/port.img $$candidate/port.img
	printf '%s\n' '981323a19b10e8f4d637299729651d3fcf945cfb6711970c2212b44705122436  stock/port.img' '$(ARM_PIN)  $(ARM_VARIANT)/port.img' | (cd "$$ARM_PERIOD_OUT" && sha256sum --strict -c -)

.PHONY: arm-progress-release-image test-arm-progress-release
arm-progress-release-image:
	@set -eu; umask 077; : "$${ARM_PERIOD_OUT:?}"; root=$$(realpath "$$ARM_PERIOD_OUT"); \
	out="$$root/release"; mkdir "$$out"; cp "$$root/stock/port.system" "$$out/"; \
	sed -e 's|/debug$$|/release|' -e 's/--config debug/--config release/g' boards/rpi5/admission.mk >"$$out/release.mk"; \
	$(MAKE) -j1 -f "$$out/release.mk" all port here="$(CURDIR)/boards/rpi5/" SDK="$$root/microkit-sdk-2.3.1" OUT="$$out" TARGET=qemu_virt_aarch64; \
	sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$$out/port-report.txt" >"$$out/caps"; \
	cmp "$$root/stock/caps" "$$out/caps"; cd "$$out"; \
	echo 'f6f9ab141bd618ed5fb34db2bb49cfc8e454f026dfde936b4aff93b630a4ab0a  port.img' | sha256sum --strict -c -

.PHONY: collect-arm-progress-stores test-arm-fixed-manager
.PHONY: test-arm-tcg-threads test-arm-tcg-util test-arm-release-uart
test-arm-progress-period test-arm-progress-release test-arm-progress-half collect-arm-progress-stores test-arm-fixed-manager test-arm-progress-uart test-arm-tcg-threads test-arm-tcg-util test-arm-release-uart:
	@set -eu; umask 077; : "$${ARM_PERIOD_OUT:?}" "$${MGMT_RESULT:?}"; \
	mkdir -m700 "$$MGMT_RESULT"; root=$$(realpath "$$MGMT_RESULT"); \
	case "$@" in *release-uart) a=debug; b=release-uart ;; *tcg-util) a=util-0; b=util-1024 ;; *tcg-threads) a=tcg-multi; b=tcg-single ;; *uart) a=stock; b=uart ;; *fixed-manager) a=set-a; b=set-b ;; *stores) a=stock; b=stores ;; *release) a=debug; b=release ;; *half) a=stock; b=half ;; *) a=stock; b=burst ;; esac; \
	export ARM_PERIOD_CANDIDATE=$$b; \
	set -- $$a $$b $$b $$a $$b $$a $$a $$b; \
	if test "$$b" = release-uart; then set -- debug release $$b $$b release debug release $$b debug debug $$b release; fi; \
	i=0; for profile in "$$@"; do \
	  i=$$((i+1)); name=$$i-$$profile; rc=0; \
	  ARM_PERIOD_PROFILE=$$profile MGMT_RESULT="$$root/$$name" timeout -k 5 150 \
	    cargo test --locked --offline -p xtask --test management -- --ignored --exact period::placement --nocapture >"$$root/$$name.log" 2>&1 || rc=$$?; \
	  echo "$$rc" >"$$root/$$name.rc"; echo "$$name $$rc"; \
	done; \
	if test "$$b" = stores; then $(MAKE) GUEST_OS=none report-arm-progress-stores; exit 0; fi; \
	timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::screen --nocapture; \
	jq -e '.passed == true' "$$root/screen.json"

.PHONY: test-arm-progress-topology test-arm-progress-affinity
test-arm-progress-topology test-arm-progress-affinity:
	@set -eu; umask 077; : "$${ARM_PERIOD_OUT:?}" "$${MGMT_RESULT:?}" "$${MGMT_ARM:?}" "$${PC99_ADMIT_DISK:?}"; \
	mkdir -m700 "$$MGMT_RESULT"; root=$$(realpath "$$MGMT_RESULT"); \
	case "$@" in *affinity) export ARM_TOPOLOGY_AFFINITY=first ;; *) export ARM_TOPOLOGY_AFFINITY=inherit ;; esac; \
	i=0; fail=0; for mode in direct disk-pc disk direct-pc direct-pc disk disk-pc direct; do \
	  i=$$((i+1)); name=$$i-$$mode; rc=0; \
	  ARM_TOPOLOGY=$$mode MGMT_RESULT="$$root/$$name" timeout -k 5 180 \
	    cargo test --locked --offline -p xtask --test management -- --ignored --exact period::topology::placement --nocapture >"$$root/$$name.log" 2>&1 || rc=$$?; \
	  echo "$$rc" >"$$root/$$name.rc"; echo "$$name $$rc"; \
	  if test "$$rc" != 0 || ! jq -e '.passed==true' "$$root/$$name/result.json" >/dev/null; then fail=1; fi; \
	done; timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::topology::summarize --nocapture; \
	test "$$fail" = 0 && jq -e '.passed == true' "$$root/summary.json"

.PHONY: test-arm-progress-comparison
test-arm-progress-comparison:
	@test -n "$$MGMT_RESULT"
	@set -eu; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::topology::comparison --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF 'test period::topology::comparison ... ok' "$$log"

.PHONY: arm-progress-store-probe
arm-progress-store-probe:
	@set -eu; umask 077; : "$${ARM_PROBE_WORK:?}" "$${QEMU_PLUGIN_INCLUDE:?}"; \
	pin="$(CURDIR)/docs/qualification/dec24/trace-scheduler/header.sha256"; \
	(cd "$$QEMU_PLUGIN_INCLUDE" && sha256sum --strict -c "$$pin"); \
	test ! -e "$$ARM_PROBE_WORK/stores.so"; \
	$(CC) -std=c11 -Wall -Wextra -Werror -O2 -shared -fPIC -I"$$QEMU_PLUGIN_INCLUDE" \
	  $$(pkg-config --cflags glib-2.0) docs/qualification/jan01/arm-progress-stores/probe.c \
	  -o "$$ARM_PROBE_WORK/stores.so"

.PHONY: test-arm-store-pilot
test-arm-store-pilot:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	ARM_PERIOD_PROFILE=stores timeout -k 5 150 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::placement --nocapture

.PHONY: report-arm-progress-stores
report-arm-progress-stores:
	@test -n "$$MGMT_RESULT"
	@set -eu; log=$$(mktemp); trap 'rm -f "$$log"' EXIT; \
	timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::stores::summarize --nocapture >"$$log" 2>&1 || { cat "$$log"; exit 1; }; \
	cat "$$log"; grep -qF 'test period::stores::summarize ... ok' "$$log"

.PHONY: test-trace-midcarry qualification-trace-midcarry-replay qualification-trace-midcarry-screen
qualification-trace-midcarry-live: test-trace-midcarry
test-trace-midcarry: test-trace-frame-mid test-trace-scalar
	@set -eu; dir="$(CURDIR)/docs/qualification"; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/dec30/trace-carry/scalar/trial.patch.gz" >"$$work/scalar"; \
	gzip -dc "$$dir/jan01/trace-frame-mid/trial.patch.gz" >"$$work/expected"; \
	sed '/^@@ -818,/,$$d' "$$work/scalar" >>"$$work/expected"; \
	gzip -dc "$$dir/jan01/trace-midcarry/shared/trial.patch.gz" >"$$work/shared"; \
	cmp "$$work/expected" "$$work/shared"; git apply --check "$$work/shared"; \
	sed '/^@@ -818,/,$$d' "$$work/scalar" >"$$work/writer"; \
	mkdir -p "$$work/tests/child-spawn" "$$work/platform/include/platform"; \
	parent=tests/child-spawn/parent_pd.c; header=tests/child-spawn/trace_ring.h; \
	cp "$$parent" "$$work/$$parent"; cp platform/include/platform/log_ring.h "$$work/platform/include/platform/"; \
	(cd "$$work" && git apply writer); \
	mv "$$work/platform/include/platform/log_ring.h" "$$work/$$header"; \
	sed -i 's|<platform/log_ring.h>|"trace_ring.h"|' "$$work/$$parent"; \
	gzip -dc "$$dir/jan01/trace-frame-mid/trial.patch.gz" >"$$work/expected"; \
	diff -u --label "a/$$parent" --label "b/$$parent" "$$parent" "$$work/$$parent" >>"$$work/expected" || test $$? = 1; \
	diff -u --label /dev/null --label "b/$$header" /dev/null "$$work/$$header" >>"$$work/expected" || test $$? = 1; \
	gzip -dc "$$dir/jan01/trace-midcarry/trial.patch.gz" >"$$work/trial"; \
	test "$$(grep -c '^+    _Alignas(4)' "$$work/trial")" = 2; \
	! grep -q TURN_YIELD "$$work/trial" || exit 2; \
	cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"

qualification-trace-midcarry-screen: export MIDCARRY_SCREEN := 1
qualification-trace-midcarry-replay qualification-trace-midcarry-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan01/trace-midcarry
qualification-trace-midcarry-replay qualification-trace-midcarry-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::midcarry_rotation
qualification-trace-midcarry-replay qualification-trace-midcarry-screen: test-trace-midcarry

.PHONY: test-trace-rq20 qualification-trace-rq20-replay qualification-trace-rq20-screen
qualification-trace-rq20-live: test-trace-rq20
test-trace-rq20: test-trace-frame-mid
	@set -eu; dir="$(CURDIR)/docs/qualification"; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/jan01/trace-frame-mid/trial.patch.gz" >"$$work/base"; \
	sed -e 's@1000/25000 1000/25000@800/20000 1000/25000@g' \
	    -e 's/? 1000u : serial/? 800u : serial/g;s/? 25000u : serial/? 20000u : serial/g' \
	    -e 's/? 1000u : pd->/? 800u : pd->/g;s/? 25000u : pd->/? 20000u : pd->/g' \
	    "$$work/base" >"$$work/expected"; \
	gzip -dc "$$dir/jan02/trace-rq20/trial.patch.gz" >"$$work/trial"; \
	test "$$(grep -Ec '800u|20000u|800/20000' "$$work/trial")" = 6; \
	cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"
qualification-trace-rq20-screen: export RQ20_SCREEN := 1
qualification-trace-rq20-replay qualification-trace-rq20-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-rq20
qualification-trace-rq20-replay qualification-trace-rq20-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::rq20_rotation
qualification-trace-rq20-replay qualification-trace-rq20-screen: test-trace-frame-group test-trace-rq20
qualification-trace-fifo25-live: test-trace-fifo25
.PHONY: test-trace-fifo25 qualification-trace-fifo25-replay qualification-trace-fifo25-screen
qualification-trace-fifo25-screen: export FIFO25_SCREEN := 1
qualification-trace-fifo25-replay qualification-trace-fifo25-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo25
qualification-trace-fifo25-replay qualification-trace-fifo25-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo25_rotation
qualification-trace-fifo25-replay qualification-trace-fifo25-screen: test-trace-fifo25
qualification-trace-fifo32-live: test-trace-fifo32
.PHONY: test-trace-fifo32 qualification-trace-fifo32-replay qualification-trace-fifo32-screen
qualification-trace-fifo32-screen: export FIFO32_SCREEN := 1
qualification-trace-fifo32-replay qualification-trace-fifo32-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo32
qualification-trace-fifo32-replay qualification-trace-fifo32-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo32_rotation
qualification-trace-fifo32-replay qualification-trace-fifo32-screen: test-trace-fifo32

.PHONY: media-plan test-media-plan export-media-plan
media-plan: media-readback
	cargo build --locked --offline -p xtask --bin agentos-media-plan
	install -s -m755 _build/cargo/debug/agentos-media-plan _build/tools/agentos-media-plan

export-media-plan: media-plan
	@set -eu; umask 077; test -n "$$PRIVATE_OUT"; mkdir -m700 -- "$$PRIVATE_OUT"; \
	install -m700 _build/tools/agentos-media-plan _build/tools/agentos-readback "$$PRIVATE_OUT/"; \
	install -m600 LICENSE docs/qualification/jan02/usb-plan/OPERATOR.md "$$PRIVATE_OUT/"; \
	cd "$$PRIVATE_OUT"; sha256sum agentos-media-plan agentos-readback LICENSE OPERATOR.md >SHA256SUMS; \
	sha256sum --strict -c SHA256SUMS; sha256sum SHA256SUMS

test-host: test-media-plan
test-media-plan:
	cargo test --locked --offline -p xtask --bin agentos-media-plan

# No host devices or writer in this initrd. Check roles by path and the
# size by serial separately, since Linux can enumerate USB drives in any order.
.PHONY: test-media-plan-usb
test-media-plan-usb: private override PLAN_CHECK := length==1 and (.[0] | .schema==1 and .inventory_only==true and \
    ([.pc99,.pi5b,.setup] | map(.path)==["/dev/sdc","/dev/sda","/dev/sdb"] and \
    (map(.sequence)|unique|length)==3 and all(.sequence>0) and \
    (map({key:.serial,value:.bytes})|from_entries)=={"ONE":136315904,"TWO":251660288,"THREE":$$size}))
test-media-plan-usb: test-media-plan media-plan
	@set -eu; umask 077; \
	lab=$$(mktemp -d /var/tmp/agentos-plan.XXXXXXXX); echo "Evidence: $$lab"; \
	mkdir -p "$$lab/root/dev" "$$lab/root/sys" "$$lab/root/proc"; \
	cp _build/tools/agentos-media-plan _build/tools/agentos-readback "$$lab/root/"; \
	$(CC) -static -Wall -Wextra -Werror -O2 tools/media-writer/test-init.c -o "$$lab/root/init"; \
	ldd "$$lab/root/agentos-media-plan" "$$lab/root/agentos-readback" | \
	  awk '/=> \// {print $$3} $$1 ~ /^\// && $$1 !~ /:$$/ {print $$1}' | sort -u | xargs -r cp -L --parents -t "$$lab/root"; \
	zstd -dc "$$USB_MODULE" >"$$lab/root/usb.ko"; kernel=$$(realpath "$$USB_KERNEL"); \
	cd "$$lab"; (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initrd; \
	for scenario in distinct equal duplicate fixed readonly small; do \
	  want=1; size=201327104; serial=THREE; removable=on; ro=off; \
	  case $$scenario in \
	    distinct) want=0;; equal) want=0; size=136315904;; \
	    duplicate) serial=ONE; marker='ambiguous USB identity';; \
	    fixed) removable=off; marker='USB inspection refused';; \
	    readonly) ro=on; marker='is read-only';; \
	    small) size=33554432; marker='invalid sequence or capacity';; \
	  esac; \
	  for disk in a b c; do printf 'preserve %s %s\n' "$$scenario" "$$disk" >"$$disk.raw"; done; \
	  truncate -s 136315904 a.raw; truncate -s 251660288 b.raw; truncate -s "$$size" c.raw; \
	  sha256sum a.raw b.raw c.raw >"$$scenario.sha256"; log="$$scenario.log"; \
	  /usr/bin/timeout -k 3 35 qemu-system-x86_64 -enable-kvm -cpu host -m 1536 \
	    -no-reboot -display none -serial stdio -monitor none -nic none \
	    -kernel "$$kernel" -initrd initrd -append 'console=ttyS0 rootfstype=ramfs quiet panic=1 MEDIA_PLAN=1' \
	    -device qemu-xhci -drive if=none,id=a,file=a.raw,format=raw -device usb-storage,drive=a,serial=ONE,removable=on \
	    -drive if=none,id=b,file=b.raw,format=raw -device usb-storage,drive=b,serial=TWO,removable=on \
	    -drive if=none,id=c,file=c.raw,format=raw,readonly=$$ro -device usb-storage,drive=c,serial=$$serial,removable=$$removable >"$$log" 2>&1; \
	  sha256sum -c "$$scenario.sha256"; grep -F "plan-exit=$$want" "$$log"; \
	  if test $$want = 0; then \
	    grep '^{' "$$log" | jq -es --argjson size "$$size" '$(PLAN_CHECK)'; \
	  else grep -F "$$marker" "$$log"; ! grep -q '^{' "$$log" || exit 1; fi; \
	  printf '{"scenario":"%s","passed":true}\n' "$$scenario" >> results.jsonl; \
	done

.PHONY: export-menu-transfer test-menu-transfer
test-host: test-menu-transfer test-media-unpack
test-menu-transfer:
	cargo test --locked --offline -p xtask --bin agentos-menu-kit

export-menu-transfer: media-unpack
	cargo build --locked --offline -p xtask --bin agentos-menu-kit
	@set -eu; umask 077; test -n "$$MENU_DIR"; test -n "$$MENU_SHA256"; test -n "$$PRIVATE_OUT"; \
	mkdir -m700 -- "$$PRIVATE_OUT"; out=$$(realpath "$$PRIVATE_OUT"); \
	work=$$(mktemp -d "$$out/.work.XXXXXXXX"); trap 'rm -rf -- "$$work"' EXIT; \
	root="$$work/files"; KIT_STAGE="$$root" _build/cargo/debug/agentos-menu-kit; \
	$(MAKE) GUEST_OS=none LOCAL_SOURCE_OUT="$$work/src" export-local-installer-programs; \
	install -m700 _build/tools/agentos-media "$$root/"; \
	install -m600 LICENSE "$$work/src/setup-programs.tar" "$$root/"; \
	cd "$$root"; sha256sum LICENSE START.md disks.sha256 agentos-media setup-programs.tar transfer/* >SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf "$$work/private.tar" .; \
	ln "$$work/private.tar" "$$out/private.tar"; cd "$$out"; sha256sum private.tar

.PHONY: export-ssh-menu-transfer
export-ssh-menu-transfer:
	cargo build --locked --offline -p xtask --bin agentos-menu-kit
	@umask 077; _build/cargo/debug/agentos-menu-kit --ssh

.PHONY: arm-release-uart-image
arm-release-uart-image:
	@set -eu; umask 077; : "$${ARM_PERIOD_OUT:?}"; root=$$(realpath "$$ARM_PERIOD_OUT"); \
	out="$$root/release-uart"; mkdir "$$out"; \
	cmp "$$root/stock/port.system" docs/qualification/jan01/arm-uart-period/stock.system; \
	cp docs/qualification/jan01/arm-uart-period/uart.system "$$out/port.system"; \
	$(MAKE) -j1 -f "$$root/release/release.mk" all port here="$(CURDIR)/boards/rpi5/" SDK="$$root/microkit-sdk-2.3.1" OUT="$$out" TARGET=qemu_virt_aarch64; \
	sed -n '/^# CNode Details$$/,/^# Architecture Specific Details$$/{s/[[:space:]]*$$//;p;}' "$$out/port-report.txt" >"$$out/caps"; \
	cd "$$root"; cmp release/caps release-uart/caps; \
	for file in release/*.elf; do cmp "$$file" "release-uart/$${file#release/}"; done; \
	echo "0ac7cfad488895f20e453b119532813268cb2f2e8f7e4c34d1852a31b0dc8309  release-uart/port.img" | sha256sum --strict -c -

.PHONY: arm-release-uart-disk
arm-release-uart-disk:
	@set -eu; umask 077; : "$${ARM_DISK_INPUT:?}" "$${ARM_DISK_OUT:?}" "$${ARM_PERIOD_OUT:?}"; \
	mkdir -m700 "$$ARM_DISK_OUT"; root=$$(realpath "$$ARM_DISK_OUT"); \
	mkdir "$$root/port" "$$root/virtboot"; cp "$$ARM_DISK_INPUT/boot.tar.gz" "$$ARM_DISK_INPUT/pi.raw" "$$root/"; \
	cp "$$ARM_PERIOD_OUT/release-uart/port.img" "$$root/port/agentos.img"; \
	grep '  boot.tar.gz$$' boards/rpi5/inputs.sha256 >"$$root/pins"; \
	grep '  pi.raw$$' boards/rpi5/rebuild.sha256 >>"$$root/pins"; \
	cd "$$root"; echo '0ac7cfad488895f20e453b119532813268cb2f2e8f7e4c34d1852a31b0dc8309  port/agentos.img' >>pins; \
	sha256sum --strict -c pins; tar xf boot.tar.gz -C virtboot --strip-components=1; \
	$(MAKE) -C virtboot CROSS_COMPILE=aarch64-linux-gnu- qemu_arm64_defconfig; \
	$(MAKE) -f "$(CURDIR)/boards/rpi5/media.mk" port-boot; \
	cp virtboot/u-boot.bin port-boot.bin; mv pi.raw port.raw; \
	mdel -i port.raw@@1048576 ::agentos.img; \
	TZ=UTC SOURCE_DATE_EPOCH=1720396800 mcopy -i port.raw@@1048576 port/agentos.img ::agentos.img; \
	sha256sum --strict -c "$(CURDIR)/docs/qualification/jan02/arm-release-disk/candidate.sha256"

.PHONY: test-arm-release-disk test-arm-disk-clock test-arm-pair-affinity test-arm-pair-cores
test-arm-release-disk test-arm-disk-clock test-arm-pair-affinity test-arm-pair-cores:
	@set -eu; umask 077; : "$${MGMT_RESULT:?}" "$${MGMT_ARM:?}" "$${ARM_PERIOD_OUT:?}" "$${PC99_ADMIT_DISK:?}"; \
	if test "$@" != test-arm-pair-affinity && test "$@" != test-arm-pair-cores; then : "$${ARM_DISK_OUT:?}"; fi; \
	mkdir -m700 "$$MGMT_RESULT"; root=$$(realpath "$$MGMT_RESULT"); i=0; \
	reader=clock; export ARM_CLOCK_SERIES=release; \
	case "$@" in \
	  test-arm-pair-affinity) a=narrow; b=full; ARM_CLOCK_SERIES=paired-affinity ;; \
	  test-arm-pair-cores) a=full; b=two-cores; ARM_CLOCK_SERIES=two-cores ;; \
	  test-arm-disk-clock) a=shared; b=split ;; \
	  test-arm-release-disk) reader=disk; a=debug; b=release-uart ;; \
	esac; \
	for p in $$a $$b $$b $$a $$b $$a $$a $$b; do \
	  i=$$((i+1)); image=$$p; rc=0; set --; \
	  case "$$p" in \
	    shared|split) image=release-uart ;; \
	    narrow) image=debug; set -- taskset -c 0,2,4,6,8,10,12,14 ;; \
	    full|two-cores) image=debug; set -- taskset -c 0-31 ;; \
	  esac; \
	  name=$$i-$$image; \
	  ARM_DISK_PROFILE=$$p MGMT_RESULT="$$root/$$name" /usr/bin/timeout -k 10 300 "$$@" \
	    cargo test --locked --offline -p xtask --test management -- --ignored --exact period::$${reader}::placement --nocapture >"$$root/$$name.log" 2>&1 || rc=$$?; \
	  echo "$$rc" >"$$root/$$name.rc"; echo "$$name $$rc"; \
	done; \
	/usr/bin/timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::$${reader}::screen --nocapture; \
	jq -e '.passed == true' "$$root/screen.json"

.PHONY: test-arm-release-disk-refusal
test-arm-release-disk-refusal:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact period::disk::refusals --nocapture
	@jq -e '.passed == true and .physical == false' "$$MGMT_RESULT/result.json"

# Keep images, enrollment credentials and the disk writer out of this kit.
.PHONY: export-media-preparation export-management-operator
export-media-preparation: media-readback
export-media-preparation: private override KIT_BINS := agentos-media agentos-media-plan
export-management-operator: private override KIT_BINS := agentos-place agentos-ssh agentos-console
export-media-preparation: private override KIT_ARCHIVE := preparation.tar
export-management-operator: private override KIT_ARCHIVE := operator.tar
export-media-preparation export-management-operator:
	@set -eu; : "$${PRIVATE_OUT:?set PRIVATE_OUT}"; \
	RUSTFLAGS="$${RUSTFLAGS:-} --remap-path-prefix=$${CARGO_HOME:-$$HOME/.cargo}=/cargo --remap-path-prefix=$$PWD=/agentos" \
	  cargo build --locked --offline --target-dir _build/preparation -p xtask $(addprefix --bin ,$(KIT_BINS))
	@set -eu; umask 077; mkdir -m700 -- "$${PRIVATE_OUT:?set PRIVATE_OUT}"; \
	out=$$(realpath "$$PRIVATE_OUT"); work=$$(mktemp -d "$$out/.kit.XXXXXXXX"); \
	trap 'rm -rf -- "$$work"' EXIT; mkdir "$$work/files"; \
	install -s -m700 $(addprefix _build/preparation/debug/,$(KIT_BINS)) $(if $(filter export-media-preparation,$@),_build/tools/agentos-readback) "$$work/files/"; \
	for tool in "$$work/files"/agentos-*; do \
	  if LC_ALL=C grep -aFq -e "$$PWD/" -e "$$HOME/" "$$tool"; then echo "Embedded builder path in $$tool" >&2; exit 1; fi; \
	done; \
	install -m600 LICENSE "$$work/files/"; \
	if test "$@" = export-management-operator; then \
	  install -m600 tools/management/OPERATOR.md "$$work/files/START.md"; \
	else \
	  install -m600 tools/media-writer/PREPARATION.md "$$work/files/START.md"; \
	  install -m600 docs/qualification/jan02/usb-plan/OPERATOR.md "$$work/files/INVENTORY.md"; \
	fi; cd "$$work/files"; sha256sum LICENSE START.md $(if $(filter export-media-preparation,$@),INVENTORY.md) agentos-* >SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf "$$work/$(KIT_ARCHIVE)" .; \
	ln "$$work/$(KIT_ARCHIVE)" "$$out/$(KIT_ARCHIVE)"; cd "$$out"; sha256sum "$(KIT_ARCHIVE)"

# Explicitly opt into the private, image-bearing version. Resolve and check
# menu paths on the builder. The receiving side has no build dependencies.
.PHONY: export-keyboard-preparation
export-keyboard-preparation:
	cargo build --locked --offline -p xtask --bin agentos-menu-kit
	@set -eu; umask 077; : "$${MENU_DIR:?}" "$${MENU_SHA256:?}"; \
	mkdir -m700 -- "$${PRIVATE_OUT:?set PRIVATE_OUT}"; out=$$(realpath "$$PRIVATE_OUT"); \
	work=$$(mktemp -d "$$out/.kit.XXXXXXXX"); trap 'rm -rf -- "$$work"' EXIT; \
	KIT_STAGE="$$work/files" _build/cargo/debug/agentos-menu-kit; \
	mv "$$work/files/START.md" "$$work/files/KEYBOARD.md"; \
	$(MAKE) GUEST_OS=none PRIVATE_OUT="$$work/tools" export-media-preparation; \
	$(MAKE) GUEST_OS=none LOCAL_SOURCE_OUT="$$work/src" export-local-installer-programs; \
	cd "$$work/files"; tar -xf "$$work/tools/preparation.tar"; sha256sum --strict -c SHA256SUMS; \
	cp "$$work/src/setup-programs.tar" .; \
	sha256sum KEYBOARD.md disks.sha256 setup-programs.tar transfer/* >>SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf "$$work/keyboard.tar" .; \
	ln "$$work/keyboard.tar" "$$out/keyboard.tar"; cd "$$out"; sha256sum keyboard.tar

# Rehearse the exported kit in scratch and a networkless Linux guest.
# Inputs are a trusted fitted keyboard transfer with three distinct sizes.
.PHONY: test-media-preparation
test-media-preparation:
	@set -eu; umask 077; lab=$$(mktemp -d /var/tmp/agentos-prep.XXXXXXXX); echo "Evidence: $$lab"; \
	$(MAKE) GUEST_OS=none PRIVATE_OUT="$$lab/export" export-media-preparation; \
	mkdir "$$lab/kit" "$$lab/root"; \
	tar -xf "$$lab/export/preparation.tar" -C "$$lab/kit"; \
	(cd "$$lab/kit" && sha256sum --strict -c SHA256SUMS); \
	cp "$$lab/kit/agentos-media-plan" "$$lab/kit/agentos-readback" "$$lab/root/"; \
	$(CC) -static -Wall -Wextra -Werror -O2 tools/media-writer/test-init.c -o "$$lab/root/init"; \
	ldd "$$lab/root/agentos-media-plan" "$$lab/root/agentos-readback" | \
	  awk '/=> \// {print $$3} $$1 ~ /^\// && $$1 !~ /:$$/ {print $$1}' | sort -u | xargs -r cp -L --parents -t "$$lab/root"; \
	zstd -dc "$$USB_MODULE" >"$$lab/root/usb.ko"; kernel=$$(realpath "$$USB_KERNEL"); \
	transfer=$$(realpath "$$TRANSFER_DIR"); cd "$$lab"; \
	mkdir root/dev root/proc root/sys; (cd root && find . -print0 | cpio --null --quiet -o -H newc) >initrd; \
	for role in pc99 pi5b setup; do \
	  ./kit/agentos-media --setup-bytes "$$SETUP_BYTES" unpack "$$transfer" "$$TRANSFER_SHA256" \
	    "$$PC99_BYTES" "$$PI5B_BYTES" "$$role" "$$lab/$$role.raw" >"$$role.json"; \
	  jq -e --arg r "$$role" '.published==$$r and .diagnostic_only' "$$role.json"; \
	done; \
	pc=$$(jq -er .pc99 pc99.json); pi=$$(jq -er .pi5b pi5b.json); setup=$$(jq -er .setup setup.json); \
	printf '%s  pc99.raw\n%s  pi5b.raw\n%s  setup.raw\n' "$$pc" "$$pi" "$$setup" >original.sha256; sha256sum -c original.sha256; \
	for scenario in valid swapped damaged; do \
	  p=$$pc; a=$$pi; log="$$scenario.log"; \
	  if test "$$scenario" = swapped; then p=$$pi; a=$$pc; fi; \
	  if test "$$scenario" = damaged; then \
	    printf 'bad sector' | dd of=setup.raw conv=notrunc bs=1 seek=$$((SETUP_BYTES-512)) status=none; \
	    test "$$(sha256sum setup.raw|cut -c1-64)" != "$$setup"; \
	  fi; \
	  sha256sum *.raw >"$$scenario.sha256"; \
	  /usr/bin/timeout -k 3 50 qemu-system-x86_64 -enable-kvm -cpu host -m 1536 \
	    -no-reboot -display none -serial stdio -monitor none -nic none \
	    -kernel "$$kernel" -initrd initrd -append "console=ttyS0 rootfstype=ramfs quiet panic=1 MEDIA_PLAN=1 MEDIA_VERIFY=1 PC_SIZE=$$PC99_BYTES PI_SIZE=$$PI5B_BYTES SETUP_SIZE=$$SETUP_BYTES PC_PIN=$$p PI_PIN=$$a SETUP_PIN=$$setup" \
	    -device qemu-xhci -drive if=none,id=a,file=pc99.raw,format=raw,readonly=on -device usb-storage,drive=a,serial=PC,removable=on \
	    -drive if=none,id=b,file=pi5b.raw,format=raw -device usb-storage,drive=b,serial=PI,removable=on \
	    -drive if=none,id=c,file=setup.raw,format=raw -device usb-storage,drive=c,serial=SETUP,removable=on >"$$log" 2>&1; \
	  sha256sum -c "$$scenario.sha256"; \
	  if test "$$scenario" = valid; then \
	    grep -F 'plan-exit=0' "$$log"; \
	    grep '^{' "$$log" | jq -es --arg pc "$$pc" --arg pi "$$pi" --arg setup "$$setup" \
	      'length==1 and (.[0] | .verified==true and .sha256=={pc99:$$pc,pi5b:$$pi,setup:$$setup} and ([.inventory.pc99,.inventory.pi5b,.inventory.setup]|map(.serial))==["PC","PI","SETUP"])'; \
	  else grep -F 'plan-exit=1' "$$log"; grep -F 'full readback refused' "$$log"; ! grep -q '^{' "$$log" || exit 1; fi; \
	  printf '{"scenario":"%s","passed":true}\n' "$$scenario" >>results.jsonl; \
	done

# Standalone pre-boot experiment. Never repack the ordinary diagnostic in place.
.PHONY: pc-consent-image test-pc-consent
pc-consent-image:
	@set -eu; umask 077; mkdir -m700 -- "$${CONSENT_OUT:?}"; \
	out=$$(realpath "$$CONSENT_OUT"); work=$$(mktemp -d "$$out/.build.XXXXXXXX"); \
	trap 'rm -rf -- "$$work"' EXIT; \
	test -f "$${PC_REBUILT:?}" && test -f "$${GNU_EFI_SOURCE:?}"; \
	cp "$$GNU_EFI_SOURCE" "$$work/headers.tar.gz"; cp "$$PC_REBUILT" "$$work/agentos-pc99.raw"; \
	cp boards/installer/consent.c boards/installer/consent.sha256 boards/installer/pc-rebuild.sha256 "$$work/"; cd "$$work"; \
	echo 'b03f559d7c9f21d2bf5fb1bc6e84da1e98345abe49f062a80d81255e73f280f8  headers.tar.gz' | sha256sum --strict -c -; \
	tar xzf headers.tar.gz --strip-components=1; \
	grep '  agentos-pc99.raw$$' pc-rebuild.sha256 | sha256sum --strict -c -; \
	export TZ=UTC SOURCE_DATE_EPOCH=1720396800; esp=agentos-pc99.raw@@1048576; \
	mcopy -i "$$esp" ::/EFI/BOOT/BOOTX64.EFI agentos-pc99.efi; \
	grep '  agentos-pc99.efi$$' pc-rebuild.sha256 | sha256sum --strict -c -; \
	printf '%s\n' '.section .rdata,"dr"' '.balign 8' '.global payload, payload_end' 'payload:' '.incbin "agentos-pc99.efi"' 'payload_end:' >payload.s; \
	clang --target=x86_64-windows-gnu -ffreestanding -fshort-wchar -Wall -Werror -O2 -Iinc -Iinc/x86_64 -c consent.c -o consent.obj; \
	clang --target=x86_64-windows-gnu -c payload.s -o payload.obj; \
	lld-link /subsystem:efi_application /entry:efi_main /nodefaultlib /timestamp:0 /out:BOOTX64.EFI consent.obj payload.obj; \
	mformat -i "$$esp" -N 0x414f5335 -T 131072 -F ::; mmd -i "$$esp" ::/EFI ::/EFI/BOOT; \
	mcopy -i "$$esp" BOOTX64.EFI ::/EFI/BOOT/BOOTX64.EFI; \
	mcopy -i "$$esp" ::/EFI/BOOT/BOOTX64.EFI check.efi; cmp BOOTX64.EFI check.efi; \
	sgdisk -v agentos-pc99.raw; mv agentos-pc99.raw consent.raw; sha256sum --strict -c consent.sha256; \
	ln consent.raw "$$out/consent.raw"; cd "$$out"; sha256sum consent.raw

test-pc-consent: pc-consent-image
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 360 cargo test --locked --offline -p xtask --test management -- --ignored --exact display::consent::boot --nocapture
	@jq -e '.passed and .same_inode and .physical == false and (.trials|map(.marker)) == [true,false,false,false,false,true]' "$$MGMT_RESULT/result.json"

.PHONY: test-fitted-partitions fit-pc-consent
test-fitted-partitions:
	/usr/bin/timeout -k 5 90 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::fit_setup::corrupt_backup local::fit_setup::distinct_layouts

fit-pc-consent:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 15 5400 cargo test --locked --offline -p xtask --test management -- --ignored --exact display::consent::fitted --nocapture
	@jq -e '.passed and .physical == false and .refused.marker == false and .granted.marker == true' "$$MGMT_RESULT/result.json"

.PHONY: test-pc-consent-display
test-pc-consent-display:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	SSH_RECHECK_FIT=1 /usr/bin/timeout -k 10 240 cargo test --locked --offline -p xtask --test management -- --ignored --exact usb_boot::consent_display --nocapture
	@jq -e '.passed and .physical == false and .revoked and (.capture.frames | length) == 2' "$$MGMT_RESULT/result.json"

.PHONY: test-trace-fifohalf qualification-trace-fifohalf-live
qualification-trace-fifohalf-live: test-trace-fifohalf
test-trace-fifohalf: test-trace-fifo25
	@set -eu; dir=docs/qualification/jan02; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-fifo25/trial.patch.gz" | sed \
	-e 's@1000/25000 1000/25000 1000/25000@1000/25000 500/12500 1000/25000@g' \
	-e 's/^+                sc_budget = 1000u;/+                sc_budget = pd->self_svc_id == SVC_ID_SERIAL ? 500u : 1000u;/' \
	-e 's/^+                sc_period = 25000u;/+                sc_period = pd->self_svc_id == SVC_ID_SERIAL ? 12500u : 25000u;/' \
	-e 's/^+                sc_budget == 1000u/+                sc_budget == (pd->self_svc_id == SVC_ID_SERIAL ? 500u : 1000u)/' \
	-e 's/^+                sc_period == 25000u/+                sc_period == (pd->self_svc_id == SVC_ID_SERIAL ? 12500u : 25000u)/' \
	>"$$work/expected"; gzip -dc "$$dir/trace-fifohalf/trial.patch.gz" >"$$work/trial"; \
	cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"

.PHONY: qualification-trace-fifohalf-replay qualification-trace-fifohalf-screen
qualification-trace-fifohalf-screen: export FIFOHALF_SCREEN := 1
qualification-trace-fifohalf-replay qualification-trace-fifohalf-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifohalf
qualification-trace-fifohalf-replay qualification-trace-fifohalf-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifohalf_rotation
qualification-trace-fifohalf-replay qualification-trace-fifohalf-screen: test-trace-fifohalf

# Retrieve historical SDK source candidates without changing submodule refs.
.PHONY: fetch-pi-sdk-sources
fetch-pi-sdk-sources:
	@set -eu; umask 077; mkdir -- "$${PI_SDK_SOURCES:?set PI_SDK_SOURCES}"; \
	pins="$(CURDIR)/docs/qualification/jan01/usb-rebuild/sdk-sources.sha256"; \
	cd "$$PI_SDK_SOURCES"; work=$$(mktemp -d .fetch.XXXXXXXX); trap 'rm -rf -- "$$work"' EXIT; \
	curl -q -fsSL --max-time 60 --max-filesize 65536 --proto '=https' \
	  https://raw.githubusercontent.com/seL4/microkit-manifest/62206754f47f485aa5ad1604808463bb26fd53d9/default.xml -o "$$work/default.xml"; \
	for project in microkit sel4; do \
	  case "$$project" in \
	    microkit) repo=microkit; rev=ec86afdcd662b5976d11d4994acf1b11a2979882;; \
	    sel4) repo=seL4; rev=6e7c3b733d296cfd88d5fbf635c96e447a882374;; \
	  esac; \
	  git init --bare -q "$$work/$$project.git"; \
	  GIT_TERMINAL_PROMPT=0 timeout -k 5 180 git -C "$$work/$$project.git" fetch --no-tags --depth=1 "https://github.com/seL4/$$repo.git" "$$rev"; \
	  git -C "$$work/$$project.git" archive --format=tar --prefix="$$project/" "$$rev" >"$$work/$$project.tar"; \
	done; (cd "$$work" && sha256sum --strict -c "$$pins"); \
	mv "$$work/microkit.tar" "$$work/sel4.tar" "$$work/default.xml" .

# Run the authenticated upstream SDK build in a fresh private directory.
# Keep payload identity and strict SDK verification separate.
pi_sdk_checks := compare-pi-sdk-rebuild verify-pi-sdk-rebuild compare-pi-sdk-paths verify-pi-sdk-layout verify-pi-admission-image
.PHONY: $(pi_sdk_checks)
compare-pi-sdk-rebuild verify-pi-sdk-rebuild: private pi_sdk_case := standard
compare-pi-sdk-paths: private pi_sdk_case := paths
verify-pi-sdk-layout verify-pi-admission-image: private pi_sdk_case := board_layout
$(pi_sdk_checks):
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	timeout -k 10 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::pi_notices::sdk::$(pi_sdk_case) --nocapture
	@jq -e '.build_completed == true' "$$MGMT_RESULT/result.json"
	@jq -e '.files | length == 6' "$$MGMT_RESULT/comparison.json"
	@if test "$(pi_sdk_case)" = board_layout; then jq -e '.layout == "board" and .payload.identical == true and .payload.reference == .reference_substitutions.none' "$$MGMT_RESULT/comparison.json"; fi
	@if test "$@" = verify-pi-sdk-rebuild || test "$@" = verify-pi-sdk-layout; then jq -e '.exact == true' "$$MGMT_RESULT/comparison.json"; fi

.PHONY: test-pi-sdk-comparison
test-pi-sdk-comparison:
	timeout -k 5 120 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::pi_notices::sdk::detect_changes --nocapture

.PHONY: rebuild-pi-source-disk
rebuild-pi-source-disk:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::pi_notices::sdk::disk::source_disk --nocapture
	@jq -e '.passed == true and .prebuilt_sdk == false and (.verified | length == 10)' "$$MGMT_RESULT/result.json"

# Keep the historical kernel compilers scoped to sdk-candidate. Host and
# root-task builds use the usual toolchain. No installed SDK supplies files.
.PHONY: rebuild-pc-source-disk
rebuild-pc-source-disk:
	@set -eu; umask 077; \
	test -z "$${AGENTOS_BUNDLE_SIGNING_KEY-}$${AGENTOS_MOK_SIGNING_KEY-}"; \
	mkdir -- "$${MGMT_RESULT:?set MGMT_RESULT}"; out=$$(realpath "$$MGMT_RESULT"); \
	printf '%s\n' '{"passed":false,"error":"incomplete"}' > "$$out/result.json"; \
	case "$$out" in *' '*) echo "Use a path without spaces"; exit 1;; esac; \
	sdk="microkit-sdk-$(SDK_CANDIDATE_VERSION)"; \
	(if test -n "$${PC_SDK_BIN-}"; then export PATH="$$PC_SDK_BIN:$$PATH"; fi; \
	  if test -n "$${PC_SDK_LIB-}"; then export LD_LIBRARY_PATH="$$PC_SDK_LIB$${LD_LIBRARY_PATH:+:$$LD_LIBRARY_PATH}"; fi; \
	  /usr/bin/timeout -k 10 600 make GUEST_OS=none sdk-candidate \
	  SDK_CANDIDATE_DIR="$$out/candidate") >"$$out/sdk.log" 2>&1; \
	/usr/bin/timeout -k 10 180 make GUEST_OS=none sdk-candidate-package \
	  SEL4_SDK="$$out/candidate/microkit/release/$$sdk" SDK_CANDIDATE_PACKAGE_DIR="$$out/package" >"$$out/package.log" 2>&1; \
	(cd "$$out/package" && printf '%s  agentos-sdk-targets.tar.gz\n' '$(SDK_CANDIDATE_ARCHIVE_SHA256)' | sha256sum --strict -c -); \
	pins="$(CURDIR)/docs/qualification/jan01/usb-pcbuild"; \
	(cd "$$out/package/stage/$$sdk" && sha256sum --strict -c "$$pins/sdk.sha256") >"$$out/files.log"; \
	/usr/bin/timeout -k 10 180 make GUEST_OS=none export-pc-sources \
	  SEL4_SDK="$$out/package/stage/$$sdk" PC_SOURCE_OUT="$$out/kit" >"$$out/export.log" 2>&1; \
	cd "$$out/kit"; sha256sum --strict -c "$$pins/SHA256SUMS"; \
	mkdir "$$out/work"; env -u TAR_OPTIONS tar xf pc-sources.tar.zst -C "$$out/work"; \
	env -u MAKEFLAGS -u MAKEOVERRIDES -u MFLAGS -u GNUMAKEFLAGS -u SEL4_SDK -u MICROKIT_SDK \
	  /usr/bin/timeout -k 10 600 make -C "$$out/work" -j4 >"$$out/disk.log" 2>&1; \
	cd "$$out/work/build"; sha256sum --strict -c "$(CURDIR)/boards/installer/pc-rebuild.sha256"; \
	sha256sum agentos-pc99.raw agentos-pc99.efi boot/sel4_32.elf > "$$out/disk.sha256"; \
	jq -n --arg sdk '$(SDK_CANDIDATE_ARCHIVE_SHA256)' --arg disk "$$(awk 'NR==1{print $$1}' "$$out/disk.sha256")" \
	  '{passed:true,physical:false,development_key:true,sdk_sha256:$$sdk,disk_sha256:$$disk}' >"$$out/verified.json"; \
	mv "$$out/verified.json" "$$out/result.json"

.PHONY: fetch-pc-grub rebuild-pc-efi
fetch-pc-grub rebuild-pc-efi:
	@test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	@/usr/bin/timeout -k 10 1800 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::sources::grub::$(if $(filter fetch-pc-grub,$@),fetch,build) --nocapture
	@jq -e '.passed == true and (.packages|length)==2 and (.files|length)==14' "$$MGMT_RESULT/result.json"
	@if test "$@" = rebuild-pc-efi; then set -e; grep "  agentos-pc99.efi$$" boards/installer/pc-rebuild.sha256 | (cd "$$MGMT_RESULT" && sha256sum --strict -c -); cd "$$MGMT_RESULT/notices"; sha256sum --strict -c SHA256SUMS; fi

# Opt in separately. No host device is opened when building this archive.
.PHONY: export-setup-writer
export-setup-writer: media-writer
	@set -eu; umask 077; mkdir -m700 -- "$${PRIVATE_OUT:?set PRIVATE_OUT}"; \
	out=$$(realpath "$$PRIVATE_OUT"); work=$$(mktemp -d "$$out/.writer.XXXXXXXX"); \
	trap 'rm -rf -- "$$work"' EXIT; mkdir "$$work/files"; \
	install -s -m700 _build/tools/agentos-write "$$work/files/"; \
	install -m600 LICENSE tools/media-writer/writer.c tools/media-writer/WRITER.md "$$work/files/"; \
	cd "$$work/files"; sha256sum LICENSE WRITER.md writer.c agentos-write >SHA256SUMS; \
	tar --mtime=@0 --owner=0 --group=0 --numeric-owner --sort=name -cf "$$work/writer.tar" .; \
	ln "$$work/writer.tar" "$$out/writer.tar"; cd "$$out"; sha256sum writer.tar

.PHONY: qualification-trace-fifo-drain-live
qualification-trace-fifo-drain-live qualification-trace-fifo-drain-replay: test-trace-fifo-drain
.PHONY: test-trace-fifo-drain qualification-trace-fifo-drain-replay
qualification-trace-fifo-drain-replay: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo-drain
qualification-trace-fifo-drain-replay: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo_drain::rotation
test-trace-fifo-drain: test-trace-fifohalf
	@set -eu; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	dir="$(CURDIR)/docs/qualification/jan02"; probe="$$dir/trace-fifo-drain"; \
	gzip -dc "$$probe/probe.patch.gz" >"$$work/probe"; \
	for v in fifo25 fifohalf; do \
	  gzip -dc "$$dir/trace-$$v/trial.patch.gz" >"$$work/base"; \
	  gzip -dc "$$probe/$$v.patch.gz" >"$$work/combined"; \
	  for which in base combined; do \
	    tree="$$work/$$v/$$which"; mkdir -p "$$tree"; \
	    cp --parents kernel/agentos-root-task/include/contracts/child_spawn_contract.h \
	      kernel/agentos-root-task/src/main.c services/log-drain/log_drain.c services/serial-mux/serial_pd.c \
	      tests/child-spawn/parent_pd.c tests/platform/test_serial_stall.c xtask/src/cmd_test.rs "$$tree"; \
	    (cd "$$tree" && git apply "$$work/$$which"); \
	  done; \
	  (cd "$$work/$$v/base" && git apply "$$work/probe"); \
	  diff -r "$$work/$$v/base" "$$work/$$v/combined"; \
	done; echo "PASS: same grouped WRITE probe on both FIFO profiles"

.PHONY: qualification-cm5-native-slots
qualification-cm5-native-slots:
	@$(cm5_private_tree); \
	gzip -dc docs/qualification/jan02/cm5-slot-audit/probe.patch.gz >"$$work/probe"; \
	for mode in extra missing scan restored; do \
		case "$$mode" in extra) inject=1;; missing) inject=2;; scan) inject=0;; esac; \
		if test "$$mode" != restored; then \
			sed "s/inject_slot_fault = 0/inject_slot_fault = $$inject/" "$$work/probe" >"$$work/current"; \
			git apply "$$work/current"; \
		fi; \
		log="$$out/$$mode.log"; rc=0; \
		/usr/bin/timeout -k 15 600 $(MAKE) GUEST_OS=none qualification-cm5-native >"$$log" 2>&1 || rc=$$?; \
		echo "$$rc" >"$$out/$$mode.rc"; \
		cp "$$(sed -n 's/^.*QEMU stderr: \(.*\)\.qemu\.stderr$$/\1.log/p' "$$log")" "$$out/$$mode.serial"; \
		sha256sum _build/qemu_virt_aarch64/agentos.img _build/qemu_virt_aarch64/child_spawn_child.elf >"$$out/$$mode.sha256"; \
		if test "$$mode" != restored; then git apply -R "$$work/current"; fi; \
		echo "$$mode make_rc=$$rc"; \
	done; \
	$(MAKE) GUEST_OS=none check-cm5-native-slots SLOT_RESULTS="$$out"

cm5_slot_archive := docs/qualification/jan02/cm5-slot-audit
.PHONY: check-cm5-native-slots qualification-cm5-native-slots-replay
check-cm5-native-slots:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	cp $(cm5_slot_archive)/steps "$$tmp/expected"; cd "$${SLOT_RESULTS:?}"; \
	for mode in extra missing scan restored; do \
		serial="$$mode.serial"; rc=$$(cat "$$mode.rc"); \
		case "$$mode" in \
			extra) denial='extra slot 63';; missing) denial='missing slot 11';; \
			scan|restored) denial=;; \
		esac; \
		if test -n "$$denial"; then \
			test "$$rc" = 2; peers=4; \
			test "$$(grep -Fc '[child-spawn-parent] FAIL' "$$serial")" = 1; \
			grep -Fxq "[child-spawn-parent] FAIL $$denial unwound" "$$serial"; \
			! grep -Eq 'native-stencil |complete CNode scans|tiles verified|peer 005 |expected withheld-page fault verified' "$$serial" || exit 1; \
		else \
			test "$$rc" = 0; peers=100; \
			grep -Fxq '[child-spawn-parent] native 4 denied 96 tiles verified' "$$serial"; \
			grep -Fxq '[rt] child-spawn: expected withheld-page fault verified' "$$serial"; \
			grep '^native-stencil ' "$$serial" >"$$tmp/steps"; cmp "$$tmp/expected" "$$tmp/steps"; \
			! grep -Fq '[child-spawn-parent] FAIL' "$$serial" || exit 1; \
			if test "$$mode" = scan; then \
				test "$$(grep -Fxc '[child-spawn-parent] 100 complete CNode scans' "$$serial")" = 1; \
			else ! grep -Fq 'complete CNode scans' "$$serial" || exit 1; fi; \
		fi; \
		seq -f '%03g' 1 "$$peers" >"$$tmp/order"; \
		sed -n 's/^.*peer \([0-9]*\) status ok$$/\1/p' "$$serial" >"$$tmp/seen"; cmp "$$tmp/order" "$$tmp/seen"; \
		test "$$(wc -l <"$$mode.sha256")" = 2; \
		grep -E '^[0-9a-f]{64}  _build/qemu_virt_aarch64/agentos[.]img$$' "$$mode.sha256" >>"$$tmp/images"; \
		grep -E '^[0-9a-f]{64}  _build/qemu_virt_aarch64/child_spawn_child[.]elf$$' "$$mode.sha256" >>"$$tmp/children"; \
		echo "$$mode make_rc=$$rc checked"; \
	done; \
	test "$$(sort -u "$$tmp/images" | wc -l)" = 4; test "$$(sort -u "$$tmp/children" | wc -l)" = 1

qualification-cm5-native-slots-replay:
	@set -eu; tmp=$$(mktemp -d); trap 'rm -rf -- "$$tmp"' EXIT; \
	for mode in extra missing scan restored; do \
		gzip -dc "$(cm5_slot_archive)/$$mode.serial.gz" >"$$tmp/$$mode.serial"; \
		cp "$(cm5_slot_archive)/$$mode.rc" "$(cm5_slot_archive)/$$mode.sha256" "$$tmp/"; \
	done; \
	check() { $(MAKE) GUEST_OS=none check-cm5-native-slots SLOT_RESULTS="$$tmp"; }; \
	reject() { file="$$tmp/$$1"; mv "$$file" "$$tmp/original"; sed "$$2" "$$tmp/original" >"$$file"; \
		if check >/dev/null 2>&1; then echo "accepted mutation $$1 $$2"; exit 1; fi; mv "$$tmp/original" "$$file"; }; \
	check; \
	reject extra.serial 's/extra slot 63/extra slot 62/'; \
	reject missing.serial 's/missing slot 11/missing slot 10/'; \
	reject scan.serial 's/100 complete/99 complete/'; \
	reject restored.serial 's/peer 010/peer 009/'; \
	reject restored.serial 's/944590/944591/'; \
	reject scan.sha256 '2s/^./0/'; reject extra.rc 's/2/0/'; \
	echo 'Seven CNode evidence mutations rejected'
qualification-trace-fifo3-live: test-trace-fifo3
.PHONY: test-trace-fifo3 qualification-trace-fifo3-replay qualification-trace-fifo3-screen
test-trace-fifo3 test-trace-fifo15: test-trace-fifo25
	@set -eu; dir=docs/qualification/jan02; work=$$(mktemp -d); trap 'rm -rf -- "$$work"' EXIT; \
	files='$(trace_fifo_sources)'; \
	variant=$(patsubst test-trace-%,%,$@); for v in fifo25 $$variant; do \
		mkdir "$$work/$$v"; cp --parents $$files "$$work/$$v"; \
		gzip -dc "$$dir/trace-$$v/trial.patch.gz" | patch -s -p1 -F0 -d "$$work/$$v"; \
	done; \
	gzip -dc "$$dir/trace-$$variant/delta.patch.gz" | patch -s -p1 -F0 -d "$$work/fifo25"; \
	diff -r "$$work/fifo25" "$$work/$$variant"; echo "PASS: serial refill delta over FIFO25"

qualification-trace-fifo3-screen: export FIFO3_SCREEN := 1
qualification-trace-fifo3-replay qualification-trace-fifo3-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo3
qualification-trace-fifo3-replay qualification-trace-fifo3-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo3_rotation
qualification-trace-fifo3-replay qualification-trace-fifo3-screen: test-trace-fifo3

.PHONY: pair-console-watch test-pair-console-watch
pair-console-watch:
	@cargo build -q --locked --offline -p xtask --bin agentos-console --bin agentos-ssh
	@exec _build/cargo/debug/agentos-console --pair-watch
test-pair-console-watch:
	/usr/bin/timeout -k 10 180 cargo test --locked --offline -p xtask --test pair_console -- --ignored --exact watch --nocapture

.PHONY: test-pair-console-cut
test-pair-console-cut:
	/usr/bin/timeout -k 10 150 cargo test --locked --offline -p xtask --test pair_console -- --ignored --exact transport::cut --nocapture
.PHONY: test-trace-fifo28 qualification-trace-fifo28-live
qualification-trace-fifo28-live: test-trace-fifo28
test-trace-fifo28: test-trace-fifohalf
	@set -eu; dir=docs/qualification/jan02; work=$$(mktemp -d); trap 'rm -rf "$$work"' EXIT; \
	gzip -dc "$$dir/trace-fifohalf/trial.patch.gz" | sed \
	-e 's|500/12500|1120/28000|g' -e 's/? 500u :/? 1120u :/g' -e 's/? 12500u :/? 28000u :/g' \
	>"$$work/expected"; gzip -dc "$$dir/trace-fifo28/trial.patch.gz" >"$$work/trial"; \
	cmp "$$work/expected" "$$work/trial"; git apply --check "$$work/trial"
.PHONY: qualification-trace-fifo28-replay qualification-trace-fifo28-screen
qualification-trace-fifo28-screen: export FIFO28_SCREEN := 1
qualification-trace-fifo28-replay qualification-trace-fifo28-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo28
qualification-trace-fifo28-replay qualification-trace-fifo28-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo28_rotation
qualification-trace-fifo28-replay qualification-trace-fifo28-screen: test-trace-fifo28

.PHONY: test-installer-offline
test-installer-offline:
	@test -n "$$RECEIVED" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 600 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::inventory::offline_keyboard --nocapture
	@test -s "$$MGMT_RESULT/verified-pi5b.png" && jq -e '.passed and (.targets | length == 2)' "$$MGMT_RESULT/result.json"

.PHONY: test-installer-offline-targets
test-installer-offline-targets:
	@test -n "$$RECEIVED" && test -n "$$PI_READER" && test -n "$$MGMT_RESULT" && test ! -e "$$MGMT_RESULT"
	/usr/bin/timeout -k 10 900 cargo test --locked --offline -p xtask --test management -- --ignored --exact local::inventory::offline_targets --nocapture
	@test -s "$$MGMT_RESULT/keyboard/verified-pi5b.png" && jq -e '.passed and .scratch_removed and .physical == false and .targets.pi5b.payload_executed == false' "$$MGMT_RESULT/result.json"

.PHONY: test-trace-fifo15
qualification-trace-fifo15-live: test-trace-fifo15
qualification-trace-fifo15-screen: export FIFO15_SCREEN := 1
qualification-trace-fifo15-replay qualification-trace-fifo15-screen: export SCHED_WORK ?= $(CURDIR)/docs/qualification/jan02/trace-fifo15
qualification-trace-fifo15-replay qualification-trace-fifo15-screen: BATCH_REPLAY := budget::residency::admission::release::frame_group::five::fifo15_rotation
qualification-trace-fifo15-replay qualification-trace-fifo15-screen: test-trace-fifo15

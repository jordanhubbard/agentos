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

.PHONY: qualification-cluster
qualification-cluster:
	cargo xtask qualify cluster

.PHONY: qualification-fast qualification-integration qualification-soak qualification-hardware qualification-nixos qualification-rocky
qualification-fast qualification-integration qualification-soak qualification-hardware qualification-nixos qualification-rocky:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-arm
.PHONY: qualification-rocky-deny
qualification-rocky-deny:
	cargo xtask qualify rocky-deny

qualification-arm:
	cargo xtask qualify arm

CHECKPOINT_PROBES := qualification-checkpoint qualification-checkpoint-idle \
    qualification-checkpoint-abort qualification-checkpoint-import qualification-checkpoint-execute \
    qualification-checkpoint-execute-quorum qualification-checkpoint-execute-loss \
    qualification-checkpoint-warm qualification-checkpoint-warm-loss qualification-checkpoint-warm-abort qualification-checkpoint-warm-retry \
    qualification-checkpoint-quorum qualification-checkpoint-loss \
    qualification-checkpoint-recovery

.PHONY: $(CHECKPOINT_PROBES) qualification-checkpoint-load
$(CHECKPOINT_PROBES) qualification-checkpoint-load:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-large-initrd qualification-pi5-capture
qualification-large-initrd qualification-pi5-capture:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

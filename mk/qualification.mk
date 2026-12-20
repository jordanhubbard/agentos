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
qualification-arm:
	cargo xtask qualify arm

.PHONY: qualification-checkpoint-import qualification-checkpoint-quorum qualification-checkpoint-loss
qualification-checkpoint-import qualification-checkpoint-quorum qualification-checkpoint-loss:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

.PHONY: qualification-checkpoint-idle
qualification-checkpoint-idle:
	cargo xtask qualify checkpoint-idle

.PHONY: qualification-checkpoint
qualification-checkpoint:
	cargo xtask qualify checkpoint

.PHONY: qualification-large-initrd qualification-pi5-capture qualification-checkpoint-abort
qualification-large-initrd qualification-pi5-capture qualification-checkpoint-abort:
	cargo xtask qualify $(patsubst qualification-%,%,$@)

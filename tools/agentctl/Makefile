# agentctl — agentOS C&C Reference Consumer
#
# Host consumer of wire contracts and the shared VNET graph validator.
#
# Usage:
#   make              Build agentctl
#   make test         Run unit tests (no QEMU required)
#   make install      Install to PREFIX/bin (default: /usr/local/bin)
#   make clean        Remove build artifacts

PREFIX ?= /usr/local

CC      ?= cc
CFLAGS  := -O2 -Wall -Wextra -std=c11 -DAGENTOS_TEST_HOST \
           -iquote ../../kernel/agentos-root-task/include -idirafter ../../kernel/agentos-root-task/include -I../../platform/include
LDFLAGS :=

# Must match the credential the cc_pd image was built with (see
# kernel/agentos-root-task/Makefile); not a secret, just a shared selector.
ifneq ($(AGENTOS_CC_OPERATOR_TOKEN),)
  CFLAGS += -DAGENTOS_CC_OPERATOR_TOKEN='$(AGENTOS_CC_OPERATOR_TOKEN)'
endif

BUILD_DIR := $(abspath ../../_build/tools/agentctl)
TARGET  := $(BUILD_DIR)/agentctl
SRC     := agentctl.c ../../platform/inspect/inspect_snapshot.c ../../platform/inspect/authority.c \
           ../../libs/pd-support/trust_anchor.c vnet_state.c \
           ../../platform/net-virt/vnet.c ../../platform/net-virt/net_virt_pump.c

.PHONY: all test install clean

all: $(TARGET)

$(TARGET): vnet_commands.h vnet_state.h ../../platform/include/platform/vnet.h ../../kernel/agentos-root-task/include/contracts/vnet_control.h

$(TARGET): $(SRC) ../../platform/include/platform/inspect.h ../../platform/include/platform/authority.h ../../platform/include/platform/operator_session.h ../../platform/include/platform/framebuffer_observer.h ../../platform/include/platform/framebuffer.h ../../platform/include/platform/input.h ../../kernel/agentos-root-task/include/contracts/cc_contract.h ../../kernel/agentos-root-task/include/contracts/cc_transport.h ../../kernel/agentos-root-task/include/contracts/vibeos_contract.h ../../kernel/agentos-root-task/include/cc_operator_credential.h ../../kernel/agentos-root-task/include/contracts/trust_anchor.h
	@mkdir -p $(BUILD_DIR)
	$(CC) $(CFLAGS) -o $@ $(SRC) $(LDFLAGS)
	@echo "Built: $(TARGET)"

# Unit test: verify binary compiles and --help exits 0
test: $(TARGET)
	@echo "[test] --help exits 0"
	$(TARGET) --help >/dev/null 2>&1; \
	  if [ $$? -eq 0 ]; then echo "[PASS] --help"; else echo "[FAIL] --help"; exit 1; fi
	@echo "[test] unknown flag exits non-zero"
	$(TARGET) --not-a-flag >/dev/null 2>&1; \
	  if [ $$? -ne 0 ]; then echo "[PASS] unknown flag"; else echo "[FAIL] unknown flag"; exit 1; fi
	@echo "[test] --batch requires socket (exits non-zero without agentOS)"
	CC_PD_SOCK=/tmp/agentctl_no_such_socket $(TARGET) --batch list-guests >/dev/null 2>&1; \
	  if [ $$? -ne 0 ]; then echo "[PASS] no-socket exits 1"; else echo "[FAIL] no-socket should exit 1"; exit 1; fi
	@echo "[test] all passed"

install: $(TARGET)
	install -d $(DESTDIR)$(PREFIX)/bin
	install -m 755 $(TARGET) $(DESTDIR)$(PREFIX)/bin/agentctl
	@echo "Installed: $(DESTDIR)$(PREFIX)/bin/agentctl"

clean:
	rm -rf $(BUILD_DIR)

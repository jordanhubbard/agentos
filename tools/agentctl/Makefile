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
           -idirafter ../../kernel/agentos-root-task/include -I../../platform/include
LDFLAGS :=

TARGET  := agentctl
SRC     := agentctl.c vnet_state.c ../../platform/inspect/inspect_snapshot.c \
           ../../platform/net-virt/vnet.c ../../platform/net-virt/net_virt_pump.c

.PHONY: all test install clean

all: $(TARGET)

$(TARGET): $(SRC) vnet_commands.h vnet_state.h ../../platform/include/platform/vnet.h ../../kernel/agentos-root-task/include/contracts/vnet_control.h ../../platform/include/platform/inspect.h ../../platform/include/platform/operator_session.h ../../kernel/agentos-root-task/include/contracts/cc_contract.h
	$(CC) $(CFLAGS) -o $@ $(SRC) $(LDFLAGS)
	@echo "Built: $(TARGET)"

# Unit test: verify binary compiles and --help exits 0
test: $(TARGET)
	@echo "[test] --help exits 0"
	./$(TARGET) --help >/dev/null 2>&1; \
	  if [ $$? -eq 0 ]; then echo "[PASS] --help"; else echo "[FAIL] --help"; exit 1; fi
	@echo "[test] unknown flag exits non-zero"
	./$(TARGET) --not-a-flag >/dev/null 2>&1; \
	  if [ $$? -ne 0 ]; then echo "[PASS] unknown flag"; else echo "[FAIL] unknown flag"; exit 1; fi
	@echo "[test] --batch requires socket (exits non-zero without agentOS)"
	CC_PD_SOCK=/tmp/agentctl_no_such_socket ./$(TARGET) --batch list-guests >/dev/null 2>&1; \
	  if [ $$? -ne 0 ]; then echo "[PASS] no-socket exits 1"; else echo "[FAIL] no-socket should exit 1"; exit 1; fi
	@echo "[test] all passed"

install: $(TARGET)
	install -d $(DESTDIR)$(PREFIX)/bin
	install -m 755 $(TARGET) $(DESTDIR)$(PREFIX)/bin/$(TARGET)
	@echo "Installed: $(DESTDIR)$(PREFIX)/bin/$(TARGET)"

clean:
	rm -f $(TARGET)

# SPDX-License-Identifier: BSD-2-Clause
# Source-only replay of the two agentOS programs in the local setup initrd.
# Always use a fresh extraction. No root, block devices or keys required.
.PHONY: all
all:
	mkdir -m 700 bin
	$(CC) -static -Os -Wall -Wextra -Werror -DAOS_USB_LOCAL tools/management/installer.c -o bin/agentos-install
	$(CC) -O2 -Wall -Wextra -Werror tools/media-writer/writer.c -o bin/agentos-write -lcrypto -lzstd
	sha256sum --strict -c programs.sha256

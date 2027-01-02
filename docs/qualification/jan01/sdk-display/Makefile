# Offline, Linux x86-64. Use trusted local source and a fresh absolute LAB.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -euo pipefail -c
.PHONY: check
check:
	@umask 077
	: "$${DAVISUAL:?}" "$${LAB:?}"
	here=$$PWD
	mkdir "$$LAB"
	cd "$$LAB"
	echo '{"passed":false}' >result.json
	mkdir -p src/system/visual src/sdk/visual/examples
	while read -r file hash; do
		cp "$$DAVISUAL/$$file" "src/$$file"
		test "$$(git hash-object "src/$$file")" = "$$hash" || { echo "mismatch $$file"; exit 1; }
	done <"$$here/../../dec31/usb-full/sdk/blobs.tsv"
	unset CPATH CPLUS_INCLUDE_PATH LIBRARY_PATH LD_LIBRARY_PATH
	g++ --version | head -1
	clang++ --version | head -1
	mkdir -p prefix/include/system/visual prefix/lib client/sdk/visual/examples
	cp src/system/visual/*.hpp prefix/include/system/visual/
	cp src/sdk/visual/examples/* client/sdk/visual/examples/
	cp src/system/visual/*test.cpp client/
	g++ -std=c++17 -pthread -Isrc -c src/system/visual/{base,canvas,gfx,gfx_cells,gfx_fb,gfx_raster,gfx_replay,gfx_text,io,motion,scene}.cpp
	ar rcs prefix/lib/libdavisual.a *.o
	mv src producer-only
	cd client
	flags=(-std=c++17 -pthread -I. -I../prefix/include)
	lib=../prefix/lib/libdavisual.a
	clang++ "$${flags[@]}" -D_GLIBCXX_USE_CXX11_ABI=0 -c sdk/visual/examples/sample_host.cpp -o incompatible.o
	if clang++ -pthread incompatible.o "$$lib" -o incompatible 2>link-error; then exit 1; fi
	grep -m1 'undefined reference.*davisual' link-error
	for src in davisual_test.cpp gfx_test.cpp sdk/visual/examples/sample_host.cpp; do
		name=$$(basename "$$src" .cpp)
		clang++ "$${flags[@]}" "$$src" "$$lib" -o "$$name"
		/usr/bin/timeout 20 "./$$name" </dev/null >"$$name.log" 2>&1
		tail -1 "$$name.log"
	done
	grep -Fx 'davisual_test: all passed' davisual_test.log
	grep -Fx 'gfx_test: all passed' gfx_test.log
	cmp sample_host.log "$$here/sample_host.txt"
	cc -Wall -Werror "$$here/../../dec31/install-menu/terminal.c" -lutil -o probe
	/usr/bin/timeout 10 ./probe
	echo '{"passed":true,"plain_match":true,"pty_restored":true,"old_abi_rejected":true}' >../result.json

# Measure a self-contained Linux client, keeping the dynamic check available
# on hosts without static glibc and libstdc++ archives.
.PHONY: static-client
static-client: check
	@umask 077
	here=$$PWD
	cd "$$LAB"/client
	mkdir standalone
	cd standalone
	echo '{"passed":false}' >result.json
	g++ -static -Os -s -std=c++17 -pthread -I.. -I../../prefix/include \
		../sdk/visual/examples/sample_host.cpp ../../prefix/lib/libdavisual.a -o sample_host
	readelf -lW sample_host >segments
	readelf -dW sample_host >dynamic
	if grep -E 'INTERP|NEEDED' segments dynamic; then exit 1; fi
	env -i TERM=dumb /usr/bin/timeout 5 ./sample_host </dev/null >plain
	cmp plain "$$here/sample_host.txt"
	env -i /usr/bin/timeout 10 ../probe
	printf '{"passed":true,"plain_match":true,"pty_restored":true,"bytes":%s}\n' "$$(stat -c %s sample_host)" >result.json
	cat result.json

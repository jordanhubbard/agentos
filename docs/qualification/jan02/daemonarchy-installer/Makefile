# Compile upstream sources only in the private Linux lab.
SHELL := /bin/bash
.ONESHELL:
.SHELLFLAGS := -euo pipefail -c
.PHONY: check
check:
	@umask 077
	: "$${DA_SOURCE:?}" "$${LAB:?}"
	[[ "$$LAB" == /* && "$$DA_SOURCE" == /* ]]
	here=$$PWD
	mkdir "$$LAB"
	cd "$$LAB"
	echo '{"passed":false}' >result.json
	export HOME=$$PWD TEST_TMPDIR=$$PWD
	unset CPATH CPLUS_INCLUDE_PATH LIBRARY_PATH LD_LIBRARY_PATH
	while read -r path hash; do
		mkdir -p "$$(dirname "$$path")"
		cp "$$DA_SOURCE/$$path" "$$path"
		test "$$(git hash-object "$$path")" = "$$hash"
	done <"$$here/blobs.tsv"
	inc="$${LUA_INCLUDE:-/usr/include}"
	flags=(-std=c++20 -I. -I"$$inc/lua5.4" -I"$$inc/x86_64-linux-gnu" -pthread -Wall)
	g++ --version | head -1
	/usr/bin/timeout 150 xargs -n1 -P4 g++ "$${flags[@]}" -c <"$$here/units"
	ar rcs suite.a *.o
	for name in dashboard_main progress_model_test activity_test dashboard_test fullscreen_test dashboard_pty_test; do
		/usr/bin/timeout 60 g++ "$${flags[@]}" "system/installer-ui/$$name.cc" suite.a -l:liblua5.4.so.0 -o "$$name"
	done
	fixtures=tests/fixtures/installer-progress
	for name in progress_model_test activity_test dashboard_test fullscreen_test dashboard_pty_test; do
		set --
		case "$$name" in
			dashboard_test) set -- "$$PWD/dashboard_main";;
			fullscreen_test) set -- "$$fixtures";;
			dashboard_pty_test) set -- "$$PWD/dashboard_main" "$$fixtures";;
		esac
		/usr/bin/timeout -k 3 55 "./$$name" "$$@" </dev/null >"$$name.log" 2>&1
		grep -Fx "$$name: ok" "$$name.log"
	done
	export DAEMONARCHY_ACTIVITY=off
	for capture in menu first; do
		base="$$here/../menu-inventory/$$capture"
		gzip -dc "$$base.gz" >"$$capture.log"
		rc=0
		/usr/bin/timeout 10 ./dashboard_main "$$capture.log" "$$base.rc" --style plain >"$$capture.txt" || rc=$$?
		test "$$rc" = "$$(cat "$$base.rc")"
	done
	grep -Fq 'Daemonarchy is installed.' menu.txt
	grep -Fq 'Installer stopped (exit 2)' first.txt
	echo '{"passed":true,"upstream_suites":5,"incorrect_install_claim_reproduced":true,"compatible_without_changes":false}' >result.json

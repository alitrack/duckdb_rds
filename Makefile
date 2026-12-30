.PHONY: clean clean_all

PROJ_DIR := $(dir $(abspath $(lastword $(MAKEFILE_LIST))))

EXTENSION_NAME=rds

USE_UNSTABLE_C_API=0
# rds binds quack-rs `duckdb-1-5`, i.e. the 1.5.x C-API slot region (548 slots), which
# does not exist in the v1.2.0 stable-C-API layout. Unlike the stable-slots-only `dp`
# extension (stampable v1.2.0, loads on all 1.5.x + 2.0.x), rds needs the v1.5.6 floor:
# from v1.5.6 forward the 546-slot layout is stable and 2.0.x keeps it, so a C_STRUCT
# v1.5.6 binary loads on BOTH the 1.5.x and 2.0.x GA hosts, and pre-1.5.6 hosts are
# refused at load (out of scope). Do NOT bump past v1.5.6 or to v2.x.
TARGET_DUCKDB_VERSION=v1.5.6

# Minimal configure: write platform/version files without importing duckdb (CI Docker
# compatibility). SKIP_TESTS=1: the SQLLogicTest runner needs the duckdb Python package;
# real verification is the dual-line LOAD gate in the CI smoke job + local e2e.
CONFIGURE_CI_STEP=minimal_configure
SKIP_TESTS=1

all: configure debug

include extension-ci-tools/makefiles/c_api_extensions/base.Makefile
include extension-ci-tools/makefiles/c_api_extensions/rust.Makefile

configure: minimal_configure

# Minimal configure: write files without importing duckdb. The extension version is
# hard-coded (must equal the tag version; the community build stamps the footer from
# this file). Not derived from `git tag --points-at HEAD`: that returns empty (exit 0)
# on a branch checkout with no tag ref, leaving the file empty and breaking the
# append_extension_metadata step. Bump this alongside the tag when releasing.
minimal_configure:
	@mkdir -p configure
	@echo "$${DUCKDB_PLATFORM:-$$(uname -s)_$$(uname -m | sed 's/x86_64/amd64/;s/aarch64/arm64/')} " | tr '[:upper:]' '[:lower:]' > configure/platform.txt
	@echo "$${EXTENSION_VERSION:-v0.2.1}" > configure/extension_version.txt
	@$(PYTHON_BIN) -m venv --without-pip configure/venv 2>/dev/null || $(PYTHON_BIN) -m venv configure/venv 2>/dev/null || \
	(echo "#!/bin/sh" > configure/venv/bin/python3 && chmod +x configure/venv/bin/python3 && mkdir -p configure/venv/bin && which python3 > /dev/null && ln -sf $$(which python3) configure/venv/bin/python3)
	@echo "Configure done: $$(cat configure/platform.txt) $$(cat configure/extension_version.txt)"

debug: build_extension_library_debug build_extension_with_metadata_debug
release: build_extension_library_release build_extension_with_metadata_release

test: test_debug
test_debug: test_extension_debug
test_release: test_extension_release

clean: clean_build clean_rust
clean_all: clean_configure clean

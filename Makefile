# Makefile for dng-code (Windows)
#
# Prerequisites:
#   - GNU make (mingw32-make / Git Bash / MSYS2)
#   - Rust toolchain (cargo, rustc)
#   - LLVM installed so onig_sys can find libclang.dll
#
# Usage (Git Bash / MSYS2):
#   make check
#   make test
#   make build
#
# If you use plain cmd.exe, run commands directly:
#   set LIBCLANG_PATH=C:\Program Files\LLVM\bin && cargo check --workspace

LIBCLANG_PATH ?= C:/Program Files/LLVM/bin
export LIBCLANG_PATH

CARGO ?= cargo
RUSTUP ?= rustup

.PHONY: check build test run fmt clippy clean setup help size clean-incremental clean-autopilot clean-debug clean-release clean-hub clean-all clean-stale

help:
	@echo "dng-code Makefile"
	@echo ""
	@echo "  check    cargo check --workspace   (compile, no emit)"
	@echo "  build    cargo build --workspace   (compile all crates)"
	@echo "  test     cargo test --workspace    (run all tests)"
	@echo "  fmt      cargo fmt --all           (format code)"
	@echo "  clippy   cargo clippy --workspace  (lint with warnings as errors)"
	@echo "  clean    cargo clean               (remove target dir)"
	@echo ""
	@echo "  size               show the size of every build folder"
	@echo "  clean-incremental  drop incremental caches only (safe; next build a bit slower)"
	@echo "  clean-stale        drop build outputs untouched for DAYS days (default 3); cargo rebuilds what it needs"
	@echo "  clean-autopilot    drop the autopilot build (target/autopilot) and its logs"
	@echo "  clean-debug        drop debug builds (target/debug)"
	@echo "  clean-release      drop release builds (target/release: the dng-code shortcut stops working until cargo build --release -p dng-app)"
	@echo "  clean-hub          drop the dng-ai-hub build (tools/ai_hub/target: MCP tools stop working until rebuilt)"
	@echo "  clean-all          all of the above + cargo clean"
	@echo "  setup    rustup component add rustfmt clippy"
	@echo ""
	@echo "Environment:"
	@echo "  LIBCLANG_PATH=$(LIBCLANG_PATH)  (required by onig_sys on Windows)"

check:
	$(CARGO) check --workspace

build:
	$(CARGO) build --workspace

test:
	$(CARGO) test --workspace

fmt:
	$(CARGO) fmt --all

clippy:
	$(CARGO) clippy --workspace -- -D warnings

clean:
	$(CARGO) clean

setup:
	$(RUSTUP) component add rustfmt clippy

# ---- disk cleanup (Git Bash / MSYS2 shell) ----------------------------------------------
BUILD_DIRS := target/debug target/release target/autopilot tools/ai_hub/target

size:
	@du -sh $(wildcard $(BUILD_DIRS)) .dng/autopilot 2>/dev/null || true

clean-incremental:
	rm -rf target/*/incremental tools/ai_hub/target/*/incremental

DAYS ?= 3
clean-stale:
	find target/*/deps target/*/build tools/ai_hub/target/*/deps tools/ai_hub/target/*/build -maxdepth 1 -mtime +$(DAYS) -exec rm -rf {} + 2>/dev/null || true
	rm -rf target/*/incremental tools/ai_hub/target/*/incremental

clean-autopilot:
	@if [ -f .dng/autopilot/lock ]; then echo "autopilot may be running: dng-ai-hub autopilot stop first"; exit 1; fi
	rm -rf target/autopilot .dng/autopilot/logs

clean-debug:
	$(CARGO) clean --profile dev

clean-release:
	$(CARGO) clean --release

clean-hub:
	$(CARGO) clean --manifest-path tools/ai_hub/Cargo.toml

clean-all: clean-autopilot clean-hub
	$(CARGO) clean

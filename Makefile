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

.PHONY: check build test run fmt clippy clean setup help

help:
	@echo "dng-code Makefile"
	@echo ""
	@echo "  check    cargo check --workspace   (compile, no emit)"
	@echo "  build    cargo build --workspace   (compile all crates)"
	@echo "  test     cargo test --workspace    (run all tests)"
	@echo "  fmt      cargo fmt --all           (format code)"
	@echo "  clippy   cargo clippy --workspace  (lint with warnings as errors)"
	@echo "  clean    cargo clean               (remove target dir)"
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

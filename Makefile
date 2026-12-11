# Senion — atajos de desarrollo y distribución.

SHELL := /bin/sh
VERSION := $(shell sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
SEN ?= ./target/release/sen
MUSL_TARGET ?= x86_64-unknown-linux-musl

.PHONY: all build release static test check examples dist install clean fmt help

all: build

## build: compila en modo debug
build:
	cargo build

## release: compila en modo release
release:
	cargo build --release

## static: compila un binario Linux estático en bin/sen
static:
	RUSTFLAGS='-C linker=rust-lld' cargo build --release --target $(MUSL_TARGET)
	mkdir -p bin
	cp target/$(MUSL_TARGET)/release/sen bin/sen
	chmod +x bin/sen
	@printf 'bin/sen: '; ls -lh bin/sen | awk '{print $$5}'

## test: pruebas de Rust y del lenguaje
test: release
	cargo test
	$(SEN) test tests

## check: comprobación estática del código y los ejemplos
check: release
	$(SEN) check examples

## examples: alias de check
examples: check

## dist: crea dist/senion-$(VERSION).zip con la distribución limpia
dist:
	@test -f bin/sen || (echo "error: falta bin/sen; ejecuta 'make static' primero" >&2; exit 1)
	rm -rf dist/stage
	mkdir -p dist/stage/senion
	cp README.md LICENSE NOTICE CONTRIBUTING.md CHANGELOG.md SECURITY.md Cargo.toml Cargo.lock install.sh Makefile .gitignore dist/stage/senion/
	cp -R src tests examples docs assets bin dist/stage/senion/
	cp -R .github dist/stage/senion/
	find dist/stage/senion -name '*.senc' -delete
	if command -v zip >/dev/null 2>&1; then \
		(cd dist/stage && zip -qr ../senion-$(VERSION).zip senion); \
	else \
		jar --create --file dist/senion-$(VERSION).zip -C dist/stage senion; \
	fi
	@printf 'dist/senion-%s.zip: ' "$(VERSION)"; ls -lh dist/senion-$(VERSION).zip | awk '{print $$5}'

## install: instala el binario con install.sh
install:
	./install.sh

## fmt: formatea el código Rust
fmt:
	cargo fmt

## clean: limpia artefactos y distribución
clean:
	cargo clean
	rm -rf dist

## help: muestra esta ayuda
help:
	@grep -E '^## ' Makefile | sed 's/^## /  /'

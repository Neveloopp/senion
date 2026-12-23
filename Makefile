# Senion — atajos de desarrollo y distribución.

SHELL := /bin/sh
VERSION := $(shell sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1)
SEN ?= ./target/release/sen
MUSL_TARGET ?= x86_64-unknown-linux-musl
MUSL_TRIPLE ?= x86_64-linux-musl
MUSL_CC_VAR = CC_$(subst -,_,$(MUSL_TARGET))

.PHONY: all build release static test check examples bench dist install clean fmt help

all: build

## build: compila en modo debug
build:
	cargo build

## release: compila en modo release
release:
	cargo build --release

## static: compila un binario Linux estático en target/ (requiere ZIG=/ruta/a/zig)
static:
	@: "$${ZIG:?set ZIG to the Zig executable (https://ziglang.org/download/)}"
	RUSTFLAGS='-C linker=rust-lld' \
		$(MUSL_CC_VAR)='$(CURDIR)/tools/musl-cc.sh' \
		MUSL_TRIPLE='$(MUSL_TRIPLE)' \
		cargo build --release --target $(MUSL_TARGET)
	@printf 'target/%s/release/sen: ' "$(MUSL_TARGET)"; ls -lh target/$(MUSL_TARGET)/release/sen | awk '{print $$5}'

## test: pruebas de Rust, del lenguaje y de la documentación
test: release
	cargo test
	$(SEN) test tests
	python3 tools/check_docs.py . $(SEN)
	python3 tools/test_http.py $(SEN)
	python3 tools/test_fetch.py $(SEN)
	python3 tools/test_ws.py $(SEN)
	python3 tools/test_tasks.py $(SEN)
	python3 tools/test_install.py $(SEN)
	python3 tools/test_gc.py $(SEN)
	python3 tools/test_syntax.py $(SEN)
	python3 tools/fuzz_smoke.py $(SEN)

## check: comprobación estática del código y los ejemplos
check: release
	$(SEN) check examples

## bench: arranque, memoria y velocidad contra los presupuestos
bench: release
	python3 tools/bench.py $(SEN)

## examples: alias de check
examples: check

## dist: crea dist/senion-$(VERSION).zip solo con el código fuente
dist:
	rm -rf dist/stage
	mkdir -p dist/stage/senion
	cp README.md LICENSE NOTICE CONTRIBUTING.md CHANGELOG.md SECURITY.md Cargo.toml Cargo.lock install.sh install.ps1 Makefile .gitignore deny.toml dist/stage/senion/
	cp -R .cargo src syntax tests tools examples docs assets dist/stage/senion/
	cp -R .github dist/stage/senion/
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

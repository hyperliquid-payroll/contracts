.PHONY: build test fmt lint wasm check

build:
	cargo build

test:
	cargo test

fmt:
	cargo fmt

lint:
	cargo clippy --all-targets -- -D warnings

wasm:
	cargo build --target wasm32-unknown-unknown --release

check: fmt lint test wasm

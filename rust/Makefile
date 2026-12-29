# Builds without the key keep the final message sealed and do not sign state.

.PHONY: build release install seal test

build: ## development build
	cargo build -p lastdose

# It discards counters that are not signed, that is, made by a build without the
# key. Counters on a sync server are taken from there.
release: ## build with the key from ../.final_message.key compiled in
	cargo build --release --locked -p lastdose --features release-key

install: ## put an optimized build without the key into ~/.local/bin
	cargo build --release --locked -p lastdose
	install -Dm755 target/release/lastdose $(HOME)/.local/bin/lastdose

seal: ## encrypt assets/final_message.txt into assets/final_message.enc
	cargo run -q -p lastdose --bin sealmsg

test:
	cargo clippy --workspace --all-targets -- -D warnings
	cargo test --workspace
	cargo test -p lastdose --features release-key assets

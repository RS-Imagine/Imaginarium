#!/bin/sh
set -eu
# Workers Builds (Linux x86_64). Keep tools outside the static asset tree.
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"
export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0
tools="$PWD/target/build-tools"
mkdir -p "$tools"
download() {
    curl --proto '=https' --tlsv1.2 --retry 3 -fsSL "$1" -o "$2"
    printf '%s  %s\n' "$3" "$2" | sha256sum -c -
}
if ! command -v rustup >/dev/null; then
    download https://static.rust-lang.org/rustup/archive/1.29.3/x86_64-unknown-linux-gnu/rustup-init \
        "$tools/rustup-init" b1c8cb14e30889e7e2999e6b69e62d9e9b9ffc0f4df8180564d306d9680e6c55
    chmod +x "$tools/rustup-init"
    "$tools/rustup-init" -y --no-modify-path --profile minimal --default-toolchain none
fi
export RUSTUP_TOOLCHAIN=1.100.1
rustup toolchain install "$RUSTUP_TOOLCHAIN" --profile minimal --target wasm32-unknown-unknown --no-self-update
bindgen=wasm-bindgen-0.2.130-x86_64-unknown-linux-musl
download "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/0.2.130/$bindgen.tar.gz" \
    "$tools/bindgen.tar.gz" 9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f
tar xzf "$tools/bindgen.tar.gz" -C "$tools" "$bindgen/wasm-bindgen"
export PATH="$tools/$bindgen:$PATH" WASM_BINDGEN_BIN="$tools/$bindgen/wasm-bindgen"
# Reuse the esbuild binary verified by npm ci instead of downloading it again.
export ESBUILD_BIN="$PWD/node_modules/.bin/esbuild"
# Only build tools use the debug profile. All shipped Wasm is optimized.
cargo install --locked --debug --bin worker-build --version '=0.9.0' worker-build
cargo build --locked --bin imaginarium --target-dir target
./target/debug/imaginarium reader-assets
./target/debug/imaginarium studio build-preview
worker-build --release --no-opt . -- --locked

#!/bin/bash
# Build the WebAssembly module into web/vpc.wasm. Needs: rustup target add wasm32-unknown-unknown
set -eu
cd "$(dirname "$0")"
cargo build --release -p vpc-wasm --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/vpc_wasm.wasm web/vpc.wasm
ls -l web/vpc.wasm

set shell := ["bash", "-euo", "pipefail", "-c"]

# Show available recipes
default:
    @just --list

# Format all Rust code
fmt:
    cargo fmt --all

# Check formatting without modifying files
fmt-check:
    cargo fmt --all -- --check

# Run Clippy across the workspace with warnings as errors
lint:
    cargo clippy --workspace --all-targets -- -D warnings

# Check Rust Core & SDK (without Xcode)
build-core:
    cargo build -p forgecue -p forgecue-core -p forgecue-models -p forgecue-platform -p forgecue-adapters

# Build CLI binary
build-cli:
    cargo build -p forgecue-cli --release

# Run all Rust unit, property, integration, and doc tests
test-core:
    cargo test --workspace --exclude forgecue-ffi
    cargo test --doc -p forgecue

# Run all workspace tests including FFI Rust tests
test:
    cargo test --workspace
    cargo test --doc -p forgecue

# Build FFI static/dynamic library and generate deterministic Swift bindings
generate-bindings:
    ./scripts/generate-swift-bindings.sh

# Test Swift bindings against Rust FFI
test-ffi-swift: generate-bindings
    cd bindings/swift && swift test

# Build native macOS application
build-macos: generate-bindings
    ./scripts/build-macos.sh

# Test native macOS application
test-macos: generate-bindings
    cd apps/macos && swift test

# Run Criterion microbenchmarks
benchmark:
    cargo bench -p forgecue-benchmarks

# Build SDK examples
examples:
    cargo check -p forgecue --examples

# Verify docs build cleanly
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

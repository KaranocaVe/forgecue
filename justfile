set shell := ["bash", "-euo", "pipefail", "-c"]

# Show available recipes
default:
    @just --list

# Verify required local toolchains
setup:
    rustc --version
    cargo --version
    @if command -v swift >/dev/null 2>&1; then swift --version; else echo "swift not found (only needed for macOS bindings/app)"; fi

# Format all Rust code
fmt:
    cargo fmt --all

# Check formatting without modifying files
fmt-check:
    cargo fmt --all -- --check

# Run Clippy across the workspace with warnings and complexity checks as errors
lint:
    cargo clippy --workspace --all-targets -- -D warnings -W clippy::cognitive_complexity

# Build Rust Core & SDK (no Xcode required)
build-core:
    cargo build -p forgecue -p forgecue-core -p forgecue-models -p forgecue-platform -p forgecue-adapters

# Build standalone release CLI binary
build-cli:
    cargo build -p forgecue-cli --release

# Run Rust Core, Adapter, SDK, and CLI tests (no Xcode required)
test-core:
    cargo test --workspace --exclude forgecue-ffi --exclude forgecue-benchmarks
    cargo test --doc -p forgecue

# Run all workspace Rust tests including FFI Rust tests
test:
    cargo test --workspace --exclude forgecue-benchmarks
    cargo test --doc -p forgecue

# Verify Cargo feature isolation (--no-default-features and subset builds)
test-features:
    cargo clippy -p forgecue --no-default-features -- -D warnings -W clippy::cognitive_complexity
    cargo test -p forgecue --no-default-features
    cargo test -p forgecue-adapters --no-default-features
    cargo test -p forgecue-adapters --no-default-features --features git-forges
    cargo test -p forgecue-core --no-default-features

# Run dependency license, ban, and RustSec security audits
security:
    cargo deny check
    cargo audit

# Build FFI library and generate deterministic Swift bindings + XCFramework
generate-bindings:
    ./scripts/generate-swift-bindings.sh

# Test Swift bindings against Rust FFI
test-ffi-swift: generate-bindings
    swift test --package-path bindings/swift

# Build native macOS application bundle (dist/ForgeCue.app)
build-macos:
    ./scripts/build-macos.sh

# Test native macOS application
test-macos: generate-bindings
    swift test --package-path apps/macos

# Run Criterion microbenchmarks
benchmark:
    cargo bench -p forgecue-benchmarks --bench core_bench

# Run public SDK examples
examples:
    cargo run -p forgecue --example quickstart
    cargo run -p forgecue --example custom_adapter

# Verify workspace Rustdoc builds cleanly without warnings
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps

# Run complete local Rust verification suite
verify-rust: fmt-check lint test test-features examples docs security

# Restore project-scoped agent skills from skills-lock.json (gitignored locally)
skills-install:
    npx skills install

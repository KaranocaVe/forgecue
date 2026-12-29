# Rust Core, Public SDK, CLI, C99 ABI, Benchmarks, and Security Audits

# Format all Rust code across the entire unified workspace (including GNOME app)
[group('core')]
fmt:
    cargo fmt --all

# Check Rust formatting without modifying files
[group('core')]
fmt-check:
    cargo fmt --all -- --check

# Run strict Clippy across cross-platform workspace crates with warnings and complexity checks as errors
[group('core')]
lint:
    cargo clippy --workspace --exclude forgecue-gnome --all-targets -- -D warnings -W clippy::cognitive_complexity

# Build Rust Core & Public SDK (no Xcode or GTK required)
[group('core')]
build-core:
    cargo build -p forgecue -p forgecue-core -p forgecue-models -p forgecue-platform -p forgecue-adapters

# Build standalone release CLI binary (optionally for an explicit Rust target triple)
[group('core')]
[unix]
build-cli target="":
    cargo build --release --locked -p forgecue-cli {{ if target != "" { "--target " + target } else { "" } }}

# Build standalone release CLI binary on Windows with static MSVC CRT (zero VCRUNTIME140.dll dependency)
[group('core')]
[windows]
[extension('.ps1')]
build-cli target="":
    #!/usr/bin/env pwsh
    $ErrorActionPreference = "Stop"
    $env:RUSTFLAGS = if ($env:RUSTFLAGS) { "$env:RUSTFLAGS -C target-feature=+crt-static" } else { "-C target-feature=+crt-static" }
    $cargoArgs = @("build", "--release", "--locked", "-p", "forgecue-cli")
    if ("{{target}}" -ne "") { $cargoArgs += @("--target", "{{target}}") }
    & cargo @cargoArgs
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

# Build panic-free C99 ABI shared/static library (for Windows & KDE frontends)
[group('core')]
build-cabi target="":
    cargo build --release --locked -p forgecue-cabi {{ if target != "" { "--target " + target } else { "" } }}

# Test C99 ABI crate
[group('core')]
test-cabi:
    cargo test -p forgecue-cabi

# Run Rust Core, Adapter, SDK, and CLI tests (no Xcode or GTK required; includes crate doctests)
[group('core')]
test-core:
    cargo test --workspace --exclude forgecue-ffi --exclude forgecue-benchmarks --exclude forgecue-gnome

# Run all cross-platform workspace Rust tests including FFI Rust tests and doctests
[group('core')]
test:
    cargo test --workspace --exclude forgecue-benchmarks --exclude forgecue-gnome

# Verify Cargo feature isolation (--no-default-features and subset builds)
[group('core')]
test-features:
    cargo clippy -p forgecue --no-default-features -- -D warnings -W clippy::cognitive_complexity
    cargo test -p forgecue --no-default-features
    cargo test -p forgecue-adapters --no-default-features
    cargo test -p forgecue-adapters --no-default-features --features git-forges
    cargo test -p forgecue-core --no-default-features

# Verify cross-platform workspace compiles cleanly on declared MSRV (Rust 1.89)
[group('core')]
msrv:
    cargo check --workspace --exclude forgecue-benchmarks --exclude forgecue-gnome

# Run public SDK examples
[group('core')]
examples:
    cargo run -p forgecue --example quickstart
    cargo run -p forgecue --example custom_adapter

# Verify workspace Rustdoc builds cleanly without warnings
[group('core')]
[unix]
docs:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --exclude forgecue-gnome --no-deps

# Verify workspace Rustdoc builds cleanly without warnings (Windows)
[group('core')]
[windows]
docs:
    $env:RUSTDOCFLAGS = "-D warnings"; cargo doc --workspace --exclude forgecue-gnome --no-deps

# Generate LCOV coverage report for Rust Core, Adapters, SDK & CLI
[group('core')]
coverage output="lcov.info":
    cargo llvm-cov --workspace --exclude forgecue-benchmarks --exclude forgecue-gnome --lcov --output-path "{{output}}"

# Run dependency license, ban, and RustSec security audits across the unified workspace lockfile
[group('core')]
security:
    cargo deny check
    cargo audit

# Verify Criterion microbenchmarks compile cleanly (prevents API bit-rot)
[group('core')]
check-benches:
    cargo check -p forgecue-benchmarks --benches

# Run Criterion microbenchmarks
[group('core')]
benchmark:
    cargo bench -p forgecue-benchmarks --bench core_bench

# Run complete local Rust verification suite
[group('core')]
verify-rust: fmt-check lint test test-features check-benches examples docs security

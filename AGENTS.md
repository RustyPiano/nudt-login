# AGENTS.md

This document provides guidance for AI coding agents working on the nudt-login project.

## Project Overview

nudt-login is a Rust CLI tool for automatic campus network login using the Eportal dynamic public key authentication flow. It is a Rust rewrite of the Python-based [campus-login](https://github.com/RustyPiano/campus-login) project.

## Build & Test Commands

```bash
# Development build
cargo build

# Release build (optimized)
cargo build --release

# Run tests
cargo test

# Run specific test
cargo test test_name

# Run tests with output
cargo test -- --nocapture

# Lint checks (MUST pass before committing)
cargo clippy --all-targets --all-features --locked -- -D warnings

# Format code
cargo fmt --all

# Check formatting without changes
cargo fmt --all --check

# Run the binary
cargo run -- <command>
# Example: cargo run -- login --help
```

## Code Style Guidelines

### Rust Best Practices

Apply guidelines from [Apollo GraphQL's Rust Best Practices](https://github.com/apollographql/rust-best-practices):

#### Borrowing & Ownership
- Prefer `&T` over `.clone()` unless ownership transfer is required
- Use `&str` over `String`, `&[T]` over `Vec<T>` in function parameters
- Small `Copy` types (≤24 bytes) can be passed by value
- Use `Cow<'_, T>` when ownership is ambiguous

#### Error Handling
- Return `Result<T, E>` for fallible operations; avoid `panic!` in production
- Never use `unwrap()`/`expect()` outside tests
- Use `thiserror` for error types in this binary crate
- Prefer `?` operator over match chains for error propagation

#### Performance
- Prefer iterators over manual loops
- Avoid intermediate `.collect()` calls when possible
- Use `.iter()` instead of `.into_iter()` for `Copy` types

#### Linting
- All clippy warnings must be fixed, not suppressed
- Use `#[expect(clippy::lint)]` over `#[allow(...)]` with justification

### Documentation
- `//` comments explain *why* (safety, workarounds, design rationale)
- `///` doc comments explain *what* and *how* for public APIs
- Every `TODO` needs a linked issue: `// TODO(#42): ...`
- Add `# Errors` section to doc comments for functions returning `Result`
- Add `# Panics` section if function can panic

### Testing
- Name tests descriptively: `process_should_return_error_when_input_empty()`
- One assertion per test when possible
- Use module-based test organization:
```rust
#[cfg(test)]
mod tests {
    use super::*;

    mod function_name {
        use super::*;

        #[test]
        fn should_return_expected_when_condition() {
            // ...
        }
    }
}
```

### Imports
Sort imports in this order:
1. `std`
2. External crates
3. `crate::`
4. `super::`

## Project Structure

```
src/
├── main.rs          # Entry point, calls cli::run()
├── lib.rs           # Public API exports
├── cli.rs           # CLI command definitions (clap)
├── config.rs        # Configuration loading (INI + env vars)
├── client.rs        # HTTP client core logic
├── security.rs      # RSA encryption algorithm
├── watch.rs         # Network monitoring loop
└── error.rs         # Unified error types
```

## Key Dependencies

| Crate | Purpose |
|-------|---------|
| `clap` | CLI argument parsing (derive mode) |
| `reqwest` | HTTP client (blocking) |
| `serde` / `serde_json` | JSON serialization |
| `config` | Configuration file parsing |
| `regex` | Regular expressions |
| `tracing` / `tracing-subscriber` | Structured logging |
| `thiserror` | Error type derivation |
| `num-bigint` | Big number arithmetic (RSA) |
| `flate2` | Gzip decompression |
| `url` | URL parsing |
| `ctrlc` | Signal handling |

## Commit Guidelines

Follow [Conventional Commits](https://www.conventionalcommits.org/):

```
<type>[optional scope]: <description>

[optional body]

[optional footer(s)]
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `build`, `ci`, `chore`

Examples:
- `feat: add logout command`
- `fix: handle gzip decompression error`
- `docs: update README installation guide`
- `refactor: simplify config loading logic`

## CI/CD

### CI Pipeline (`.github/workflows/ci.yml`)
Runs on every push/PR to main:
- `cargo check` - Compilation check
- `cargo test` - Unit tests
- `cargo clippy` - Lint checks
- `cargo fmt --check` - Format verification

### Release Pipeline (`.github/workflows/release.yml`)
Triggered by `v*` tags:
- Builds for macOS (ARM + Intel), Linux, Windows
- Creates GitHub Release with binaries and checksums

## Common Tasks

### Adding a new CLI command
1. Add struct in `cli.rs` with `#[derive(clap::Args)]`
2. Add variant to `Commands` enum
3. Add handler function
4. Wire up in `run()` match statement

### Adding a new error type
1. Add variant to `LoginError` enum in `error.rs`
2. Add `#[error("...")]` attribute with user-facing message
3. Implement `From<OtherError>` if needed

### Modifying RSA encryption
The algorithm in `security.rs` is a precise port of the portal's JavaScript implementation. Changes must maintain compatibility with the portal's expected format.

## Configuration

Default config path: `~/.nudt_login.conf`

Environment variables:
- `NUDT_LOGIN_CONFIG` - Config file path
- `NUDT_LOGIN_USERNAME` - Username
- `NUDT_LOGIN_PASSWORD` - Password
- `NUDT_LOGIN_CHECK_URL` - Network check URL
- `NUDT_LOGIN_INTERVAL` - Check interval (seconds)
- `NUDT_LOGIN_RETRIES` - Max retry count

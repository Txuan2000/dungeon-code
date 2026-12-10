# Contributing to dng-code

## Development Setup

### Prerequisites
- Rust 1.76+ (or as specified in rust-toolchain)
- Git
- (Optional) Visual Studio Build Tools for Windows native compilation

### Building
```bash
# Clone the repository
git clone https://github.com/Txuan2000/dungeon-code.git
cd dungeon-code

# Build all workspace crates
cargo build --workspace

# Run checks
cargo check --workspace
cargo test --workspace
```

### Adding a New Crate
1. Create `crates/<name>/Cargo.toml`
2. Add the crate to the workspace `Cargo.toml` workspace section
3. Implement the crate following existing patterns
4. Ensure `cargo check --workspace` passes

## Code Style
- Follow the existing code patterns in the workspace
- Run `cargo fmt` to format code
- Run `cargo clippy` for linting
- Add documentation where appropriate (doc comments on public API)

## Pull Request Process
1. Fork the repository
2. Create a feature branch (`git checkout -b feature/foo`)
3. Commit your changes (`git commit -m "Add foo feature"`)
4. Push to your fork (`git push origin feature/foo`)
5. Open a Pull Request

## Release Process
- M6 Beta: Initial release with core functionality
- M7+: Additional features and improvements based on feedback
- See `docs/m6-beta-release.md` for beta release specifics
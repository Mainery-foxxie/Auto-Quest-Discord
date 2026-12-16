# Rust-only cutover

The executable is a root Cargo crate: Cargo.toml, Cargo.lock, src/ and tests/.
Use `cargo test --locked`, `cargo clippy --locked --all-targets -- -D warnings`,
and `cargo build --release --locked`. config.json and CLI controls retain the
previous Rust runner's behavior. No language bindings or fallback runtime remain.

The user explicitly requested removal of the old implementation after the prior
partial migration report. See ADR-006 in DECISIONS.md. The legacy source and helper
recordings are recoverable from b53f2cd and a private backup outside this checkout.
No recorded case or audit verdict has been weakened to make migration pass.

The historical audit remained incomplete: 121 uncovered obligations and five
unattested families, no waivers or attestations, and no passing app lift. Removing
the old source is not proof of full historical equivalence. Validate the current
app with the Rust suite and report live checks separately.

Baseline before this structural change: 42 Rust unit tests and three executable
tests passed. Prior GitHub Actions passed Windows, Linux and macOS. Live completion
and Android/Termux execution were not tested.

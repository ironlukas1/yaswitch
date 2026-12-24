# Release Readiness Checklist (v1 non-GUI)

This checklist is required before tagging a release.

## Core verification

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- [ ] `cargo build --workspace --all-features`
- [ ] `cargo test --workspace --all-features`
- [ ] `cargo run -- doctor`

## Reliability verification

- [ ] `cargo test --test e2e_atomic_recovery -- --nocapture`
- [ ] `cargo test --test e2e_lock_contention -- --nocapture`
- [ ] `cargo test --test e2e_sandbox_isolation -- --nocapture`
- [ ] `cargo test --test executor_rollback -- --nocapture`

## Apply-path verification

- [ ] `cargo test --test executor_apply -- --nocapture`
- [ ] `cargo test --test cli_e2e -- --nocapture`
- [ ] `cargo run -- apply --theme tests/fixtures/themes/valid-minimal --dry-run --json`

## Real-session verification

Run against a sandbox, never the live config, until the last step.

- [ ] `./scripts/sandbox.sh init`
- [ ] `./scripts/sandbox.sh diff` — the diff matches what the templates intend
- [ ] `sway --validate -c /tmp/yaswitch-sandbox/home/.config/sway/config`
- [ ] `./scripts/sandbox.sh sway` — nested session renders every app themed
- [ ] cycling inside the nested session changes every app

## Documentation and examples verification

- [ ] `cargo run -- validate-theme examples/themes/minimal`
- [ ] `cargo test --test docs_consistency -- --nocapture`

## Scope lock for this phase

- [ ] Sway (and swayfx) is the only supported compositor.
- [ ] The theme schema stays palette + wallpaper; no per-theme target lists.
- [ ] Every app in the registry is documented with its reload behaviour.
- [ ] No GUI-only code path is required for successful release checks.

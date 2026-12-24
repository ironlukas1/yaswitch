# Release checklist

Run everything from the repository root.

## Automated

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --workspace --all-targets --all-features -- -D warnings`
- [ ] `cargo test --locked --workspace --all-features`
- [ ] `./scripts/desktop-test.sh /tmp/yaswitch-shots`, then look at the screenshots

CI runs the first three. The desktop test needs Sway, waybar and kitty, so it is
run by hand.

## By hand, in the sandbox

- [ ] `./scripts/sandbox.sh init`
- [ ] `./scripts/sandbox.sh diff` shows only the changes you expect
- [ ] `./scripts/sandbox.sh sway`, then `Mod4+Shift+n` rethemes every app
- [ ] `yaswitch pick`, run in kitty in that session, opens and applies a theme
- [ ] Closing the picker with Escape changes nothing

## Documentation

- [ ] The README app table matches `src/apps/registry.rs`
- [ ] Every command in the README appears in `yaswitch --help`

## Publish

- [ ] `version` in `Cargo.toml` matches the tag
- [ ] `cd packaging/arch && makepkg --printsrcinfo` succeeds
- [ ] Push the tag `v<version>`; the release workflow builds and uploads the archive

# Compositor compatibility

The CLI detects the session or accepts `--compositor` explicitly. These tiers
describe what the planner reports. The CLI writes theme files and leaves
live reloads to you, including on Tier-1 compositors.

| Compositor | Tier | JSON plan | Generated shortcut |
| --- | --- | --- | --- |
| Sway | Tier-1 | `reload` | `install-shortcut --compositor sway` |
| Hyprland | Tier-1 | `reload` | Manual binding |
| Niri | Tier-1 | `reload` | Manual binding |
| DWL | Tier-2 | `safe_skip` with `SKIP_RELOAD_UNSUPPORTED` | Manual binding |
| MangoWM | Tier-2 | `safe_skip` with `SKIP_RELOAD_UNSUPPORTED` | Manual binding |

A skipped reload still allows file writes. See the [shortcut examples](integration/shortcuts.md).

Run `cargo test --test compositor_compat_matrix --test compositor_tier2_safe_skip`
to check the adapter capabilities and skip behavior.

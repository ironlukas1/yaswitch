# Starter themes

`yaswitch install-themes` copies these into `~/.config/yaswitch/themes`. They are embedded in the
binary, so a new directory here must also be listed in `STARTER_THEMES` in `src/library.rs`.

## Palettes

All hex values were copied from the files below on 2026-12-24. "tinted" is
[tinted-theming/schemes](https://github.com/tinted-theming/schemes) (MIT) at commit
`6f92e2d42f1ecff784a7a7b2e1dc9da00a97b8b6`.

| Theme | Values taken from | Original project | Licence of the original |
|---|---|---|---|
| Catppuccin Latte | tinted `base16/catppuccin-latte.yaml` | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | MIT |
| Catppuccin Mocha | tinted `base16/catppuccin-mocha.yaml` | [catppuccin/catppuccin](https://github.com/catppuccin/catppuccin) | MIT |
| Everforest | tinted `base16/everforest.yaml` | [sainnhe/everforest](https://github.com/sainnhe/everforest) | MIT |
| Gruvbox Dark | tinted `base16/gruvbox-dark-medium.yaml` | [morhetz/gruvbox](https://github.com/morhetz/gruvbox) | MIT/X11 (stated in its README) |
| Kanagawa | tinted `base16/kanagawa.yaml` | [rebelot/kanagawa.nvim](https://github.com/rebelot/kanagawa.nvim) | MIT |
| Nord | tinted `base16/nord.yaml` | [nordtheme/nord](https://github.com/nordtheme/nord) | MIT |
| Rosé Pine | tinted `base16/rose-pine.yaml` | [rose-pine/rose-pine-theme](https://github.com/rose-pine/rose-pine-theme) | MIT |
| Tokyo Night | `lua/tokyonight/colors/storm.lua` and `night.lua` at `590951094a8f0b422b17c45788500fd719de86aa` | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | Apache-2.0 |

Tokyo Night comes from the original project because the tinted version puts a near-white in the red
slot. Its slots, base00 to base0F, are: `bg`, `bg_dark`, `bg_highlight`, `comment`, `dark5`, `fg`,
`fg`, `fg`, `red`, `orange`, `yellow`, `green`, `cyan`, `blue`, `magenta`, `red1`.

## Wallpapers

Original work for this project, under the repository's licence. Each is drawn from its theme's own
palette by `scripts/generate-wallpapers.py` (Python 3, numpy, Pillow):

    python3 scripts/generate-wallpapers.py          # all of them
    python3 scripts/generate-wallpapers.py nord     # just one

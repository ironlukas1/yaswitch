//! Compiled-in registry of every app yaswitch themes.
//!
//! Themes carry a palette; this table carries the knowledge of where each app
//! keeps its config and what a themed config looks like. Apply walks the whole
//! table, so a theme never names its targets.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use crate::core::template_engine::{CommentStyle, has_managed_block, read_config_key};

/// How yaswitch wires an app's own config up to the file it owns.
///
/// Bootstrap runs once (`yaswitch bootstrap`); apply then only ever rewrites
/// the owned payload file, never the user's config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bootstrap {
    /// Add an include/import line to the app's config inside a managed block.
    /// `{{payload}}` in `line` expands to the payload's absolute path.
    Include {
        file: &'static str,
        line: &'static str,
        comment: CommentStyle,
    },
    /// Point an existing `key = value` setting at the payload file.
    /// `{{payload}}` in `value` expands to the payload's absolute path.
    SetKey {
        file: &'static str,
        key: &'static str,
        value: &'static str,
    },
}

/// How to make a running instance pick up new colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reload {
    /// Send a signal to every process with this name.
    Signal {
        process: &'static str,
        signal: &'static str,
    },
    /// Run a fixed argv (never a shell string).
    Command(&'static [&'static str]),
    /// Replay the payload's directives over the sway IPC socket.
    ///
    /// `swaymsg reload` would work, but it re-reads the whole config: it resets
    /// input state (breaking a held modifier while tapping the cycle key),
    /// re-runs `exec_always`, and makes the bars re-layout. Sending the colour
    /// and wallpaper commands directly avoids all of that.
    SwayIpc,
    /// Set the desktop-wide light/dark preference that running GTK 4 and
    /// libadwaita apps follow live. Only for a real login home, see
    /// [`is_login_home`].
    ColorScheme,
    /// Nothing can reload it in place; the note explains what the user must do.
    Manual(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AppSpec {
    /// Stable id used by `--only` and in reports.
    pub id: &'static str,
    /// Directory under the config root, e.g. `kitty` for `~/.config/kitty`.
    pub config_subdir: &'static str,
    /// File yaswitch fully owns, relative to `config_subdir`.
    pub payload: &'static str,
    /// Template rendered into `payload`.
    pub template: &'static str,
    pub bootstrap: Bootstrap,
    pub reload: Reload,
}

impl AppSpec {
    /// Absolute path of the file yaswitch owns for this app.
    #[must_use]
    pub fn payload_path(&self, config_root: &Path) -> PathBuf {
        config_root.join(self.config_subdir).join(self.payload)
    }

    /// Absolute path of the app's own config that bootstrap edits.
    #[must_use]
    pub fn bootstrap_path(&self, config_root: &Path) -> PathBuf {
        let file = match self.bootstrap {
            Bootstrap::Include { file, .. } | Bootstrap::SetKey { file, .. } => file,
        };
        config_root.join(self.config_subdir).join(file)
    }

    /// Directory that must be inside the path sandbox for this app.
    #[must_use]
    pub fn config_dir(&self, config_root: &Path) -> PathBuf {
        config_root.join(self.config_subdir)
    }

    /// An app counts as present when its config directory exists. Anything
    /// else is safe-skipped rather than created from nothing.
    #[must_use]
    pub fn is_present(&self, config_root: &Path) -> bool {
        self.config_dir(config_root).is_dir()
    }

    /// Whether the app's own config already points at the payload file. Until
    /// this is true, applies write a file the app never reads.
    #[must_use]
    pub fn bootstrap_is_wired(&self, config_root: &Path) -> bool {
        let Ok(content) = std::fs::read_to_string(self.bootstrap_path(config_root)) else {
            return false;
        };

        match self.bootstrap {
            Bootstrap::Include { comment, .. } => has_managed_block(&content, comment),
            Bootstrap::SetKey { key, .. } => read_config_key(&content, key).is_some_and(|value| {
                value.trim_matches('"') == self.payload_path(config_root).to_string_lossy()
            }),
        }
    }

    /// Comment syntax of the payload file. It always matches the config it is
    /// included from, except for `SetKey` apps whose payload is a plain
    /// `#`-commented file.
    #[must_use]
    pub fn payload_comment(&self) -> CommentStyle {
        match self.bootstrap {
            Bootstrap::Include { comment, .. } => comment,
            Bootstrap::SetKey { .. } => CommentStyle::Hash,
        }
    }

    /// What bootstrap writes: the include line, or the value of the key.
    #[must_use]
    pub fn bootstrap_text(&self, config_root: &Path) -> String {
        let text = match self.bootstrap {
            Bootstrap::Include { line, .. } => line,
            Bootstrap::SetKey { value, .. } => value,
        };
        text.replace(
            "{{payload}}",
            &self.payload_path(config_root).to_string_lossy(),
        )
    }
}

/// Whether `home` is this user's login home rather than a `--root` or temp one.
/// The settings daemon behind the session bus belongs to the login home, so
/// checking `$HOME` would not protect the desktop from a redirected run.
///
/// shortcut: only knows /etc/passwd users, use getpwuid for LDAP or homed homes.
#[must_use]
pub fn is_login_home(home: &Path) -> bool {
    let Ok(own_uid) = std::fs::metadata("/proc/self").map(|own| own.uid().to_string()) else {
        return false;
    };
    std::fs::read_to_string("/etc/passwd").is_ok_and(|passwd| {
        passwd
            .lines()
            .filter(|line| line.split(':').nth(2) == Some(own_uid.as_str()))
            .filter_map(|line| line.split(':').nth(5))
            .any(|entry| Path::new(entry) == home)
    })
}

const KITTY_TEMPLATE: &str = include_str!("templates/kitty.conf.tmpl");
const WAYBAR_TEMPLATE: &str = include_str!("templates/waybar.css.tmpl");
const ROFI_TEMPLATE: &str = include_str!("templates/rofi.rasi.tmpl");
const SWAY_TEMPLATE: &str = include_str!("templates/sway.conf.tmpl");
const BTOP_TEMPLATE: &str = include_str!("templates/btop.theme.tmpl");
const GTK_TEMPLATE: &str = include_str!("templates/gtk.css.tmpl");
const GHOSTTY_TEMPLATE: &str = include_str!("templates/ghostty.conf.tmpl");
const FUZZEL_TEMPLATE: &str = include_str!("templates/fuzzel.ini.tmpl");
const NVIM_TEMPLATE: &str = include_str!("templates/nvim.lua.tmpl");

// VimEnter, because lazy.nvim sources after/plugin in the middle of init.lua,
// ahead of a `colorscheme` line that follows its setup call.
const NVIM_OPT_IN: &str = r#"vim.api.nvim_create_autocmd("VimEnter", {
  nested = true,
  callback = function()
    vim.cmd.colorscheme("yaswitch")
  end,
})
vim.api.nvim_create_autocmd("Signal", {
  pattern = "SIGUSR1",
  nested = true,
  callback = function()
    if vim.g.colors_name == "yaswitch" then
      vim.cmd.colorscheme("yaswitch")
    end
  end,
})"#;

pub const APPS: &[AppSpec] = &[
    AppSpec {
        id: "kitty",
        config_subdir: "kitty",
        payload: "yaswitch.conf",
        template: KITTY_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "kitty.conf",
            line: "include yaswitch.conf",
            comment: CommentStyle::Hash,
        },
        reload: Reload::Signal {
            process: "kitty",
            signal: "USR1",
        },
    },
    AppSpec {
        id: "waybar",
        config_subdir: "waybar",
        payload: "yaswitch.css",
        template: WAYBAR_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "style.css",
            line: "@import \"yaswitch.css\";",
            comment: CommentStyle::Block,
        },
        reload: Reload::Signal {
            process: "waybar",
            signal: "USR2",
        },
    },
    AppSpec {
        id: "rofi",
        config_subdir: "rofi",
        payload: "yaswitch.rasi",
        template: ROFI_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "config.rasi",
            line: "@import \"yaswitch.rasi\"",
            comment: CommentStyle::Block,
        },
        reload: Reload::Manual("rofi reads its theme at launch; the next invocation is themed."),
    },
    AppSpec {
        id: "sway",
        config_subdir: "sway",
        payload: "yaswitch.conf",
        template: SWAY_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "config",
            line: "include yaswitch.conf",
            comment: CommentStyle::Hash,
        },
        reload: Reload::SwayIpc,
    },
    AppSpec {
        id: "btop",
        config_subdir: "btop",
        payload: "themes/yaswitch.theme",
        template: BTOP_TEMPLATE,
        bootstrap: Bootstrap::SetKey {
            file: "btop.conf",
            key: "color_theme",
            value: "\"{{payload}}\"",
        },
        reload: Reload::Signal {
            process: "btop",
            signal: "USR2",
        },
    },
    AppSpec {
        id: "gtk-3",
        config_subdir: "gtk-3.0",
        payload: "yaswitch.css",
        template: GTK_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "gtk.css",
            line: "@import \"yaswitch.css\";",
            comment: CommentStyle::Block,
        },
        reload: Reload::Manual(
            "GTK 3 apps re-read gtk.css on start; restart them to see new colors.",
        ),
    },
    AppSpec {
        id: "gtk-4",
        config_subdir: "gtk-4.0",
        payload: "yaswitch.css",
        template: GTK_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "gtk.css",
            line: "@import \"yaswitch.css\";",
            comment: CommentStyle::Block,
        },
        reload: Reload::ColorScheme,
    },
    AppSpec {
        id: "ghostty",
        config_subdir: "ghostty",
        payload: "yaswitch.conf",
        template: GHOSTTY_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "config.ghostty",
            line: "config-file = yaswitch.conf",
            comment: CommentStyle::Hash,
        },
        reload: Reload::Signal {
            process: "ghostty",
            signal: "USR2",
        },
    },
    AppSpec {
        id: "fuzzel",
        config_subdir: "fuzzel",
        payload: "yaswitch.ini",
        template: FUZZEL_TEMPLATE,
        bootstrap: Bootstrap::Include {
            file: "fuzzel.ini",
            // `include` is only valid in [main], and the block lands after
            // whatever section the user's config ends with.
            line: "[main]\ninclude={{payload}}",
            comment: CommentStyle::Hash,
        },
        reload: Reload::Manual("fuzzel reads its config at launch; the next launch is themed."),
    },
    AppSpec {
        id: "neovim",
        config_subdir: "nvim",
        payload: "colors/yaswitch.lua",
        template: NVIM_TEMPLATE,
        bootstrap: Bootstrap::Include {
            // Loaded next to init.lua and init.vim alike; creating init.lua
            // beside an init.vim would break neovim.
            file: "after/plugin/yaswitch.lua",
            line: NVIM_OPT_IN,
            comment: CommentStyle::Lua,
        },
        reload: Reload::Signal {
            process: "nvim",
            signal: "USR1",
        },
    },
];

#[must_use]
pub fn find(id: &str) -> Option<&'static AppSpec> {
    APPS.iter().find(|app| app.id == id)
}

#[must_use]
pub fn ids() -> Vec<&'static str> {
    APPS.iter().map(|app| app.id).collect()
}

/// Every directory apply is allowed to write into, for the path sandbox.
#[must_use]
pub fn sandbox_dirs(config_root: &Path) -> Vec<PathBuf> {
    APPS.iter().map(|app| app.config_dir(config_root)).collect()
}

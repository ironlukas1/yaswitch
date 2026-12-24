use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::core::result::{ReasonCode, YaswitchError};

const APP_DIR: &str = "yaswitch";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct RuntimePaths {
    /// The home this run belongs to: the real `$HOME`, or the sandbox root.
    pub home: PathBuf,
    /// Base config directory, i.e. `~/.config`. Every themed app lives under it.
    pub app_config_dir: PathBuf,
    pub config_dir: PathBuf,
    pub state_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub backup_dir: PathBuf,
    /// Set when running against a sandbox root instead of the real home.
    pub sandbox_root: Option<PathBuf>,
}

impl RuntimePaths {
    pub fn from_env(env: &PathEnv) -> Result<Self, YaswitchError> {
        Self::from_env_with_root(env, None)
    }

    /// Resolve every path yaswitch may touch.
    ///
    /// With `root` set, that directory stands in for `$HOME` and the ambient
    /// XDG variables are ignored, so a sandbox stays self-contained no matter
    /// how the session is configured.
    pub fn from_env_with_root(env: &PathEnv, root: Option<&Path>) -> Result<Self, YaswitchError> {
        let (home, config_base, state_base, cache_base) = match root {
            Some(root) => {
                if !root.is_absolute() {
                    return Err(YaswitchError::new(
                        ReasonCode::PathNotAbsolute,
                        format!("sandbox root {} must be absolute", root.display()),
                    ));
                }
                (
                    root.to_path_buf(),
                    root.join(".config"),
                    root.join(".local/state"),
                    root.join(".cache"),
                )
            }
            None => {
                let home = env.home.as_deref().ok_or_else(|| {
                    YaswitchError::new(
                        ReasonCode::HomeDirectoryMissing,
                        "HOME is required to resolve XDG runtime paths",
                    )
                })?;
                (
                    home.to_path_buf(),
                    resolve_xdg_base(env.xdg_config_home.as_deref(), home, ".config"),
                    resolve_xdg_base(env.xdg_state_home.as_deref(), home, ".local/state"),
                    resolve_xdg_base(env.xdg_cache_home.as_deref(), home, ".cache"),
                )
            }
        };
        let config_dir = config_base.join(APP_DIR);
        let state_dir = state_base.join(APP_DIR);
        let cache_dir = cache_base.join(APP_DIR);
        let backup_dir = state_dir.join("backups");

        Ok(Self {
            home,
            app_config_dir: config_base,
            config_dir,
            state_dir,
            cache_dir,
            backup_dir,
            sandbox_root: root.map(Path::to_path_buf),
        })
    }

    /// Sandbox roots for apply: yaswitch's own directories plus the config
    /// directory of every app in the registry. Nothing else is writable.
    #[must_use]
    pub fn allowed_roots(&self) -> Vec<PathBuf> {
        let mut roots = vec![
            self.config_dir.clone(),
            self.state_dir.clone(),
            self.cache_dir.clone(),
            self.backup_dir.clone(),
        ];
        roots.extend(crate::apps::registry::sandbox_dirs(&self.app_config_dir));
        roots
    }

    #[must_use]
    pub fn is_sandboxed(&self) -> bool {
        self.sandbox_root.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PathEnv {
    pub home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_state_home: Option<PathBuf>,
    pub xdg_cache_home: Option<PathBuf>,
}

impl PathEnv {
    #[must_use]
    pub fn from_process() -> Self {
        Self {
            home: env::var_os("HOME").map(PathBuf::from),
            xdg_config_home: env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
            xdg_state_home: env::var_os("XDG_STATE_HOME").map(PathBuf::from),
            xdg_cache_home: env::var_os("XDG_CACHE_HOME").map(PathBuf::from),
        }
    }
}

pub fn resolve_runtime_paths() -> Result<RuntimePaths, YaswitchError> {
    RuntimePaths::from_env(&PathEnv::from_process())
}

/// Runtime paths for an optional `--root` sandbox, falling back to the real
/// environment when no root is given.
pub fn resolve_runtime_paths_with_root(root: Option<&Path>) -> Result<RuntimePaths, YaswitchError> {
    RuntimePaths::from_env_with_root(&PathEnv::from_process(), root)
}

pub fn ensure_path_within_allowed_roots(
    candidate: impl AsRef<Path>,
    allowed_roots: &[PathBuf],
) -> Result<(), YaswitchError> {
    if allowed_roots.is_empty() {
        return Err(YaswitchError::new(
            ReasonCode::PathOutsideAllowedRoot,
            "no allowed roots configured",
        ));
    }

    let candidate = normalize_absolute(candidate.as_ref())?;
    let normalized_roots = allowed_roots
        .iter()
        .map(|root| normalize_absolute(root))
        .collect::<Result<Vec<_>, _>>()?;

    if !normalized_roots
        .iter()
        .any(|root| candidate.starts_with(root))
    {
        return Err(YaswitchError::new(
            ReasonCode::PathOutsideAllowedRoot,
            format!(
                "path {} is outside configured sandbox roots",
                candidate.display()
            ),
        ));
    }

    if let Some(existing_ancestor) = nearest_existing_ancestor(&candidate) {
        let candidate_real_path = fs::canonicalize(&existing_ancestor).map_err(|error| {
            YaswitchError::new(
                ReasonCode::PathOutsideAllowedRoot,
                format!(
                    "failed to canonicalize {}: {}",
                    existing_ancestor.display(),
                    error
                ),
            )
        })?;

        let canonical_roots = normalized_roots
            .iter()
            .map(|root| fs::canonicalize(root).unwrap_or_else(|_| root.clone()))
            .collect::<Vec<_>>();

        if !canonical_roots
            .iter()
            .any(|root| candidate_real_path.starts_with(root))
        {
            return Err(YaswitchError::new(
                ReasonCode::PathOutsideAllowedRoot,
                format!(
                    "resolved path {} escapes configured sandbox roots",
                    candidate_real_path.display()
                ),
            ));
        }
    }

    Ok(())
}

fn resolve_xdg_base(explicit: Option<&Path>, home: &Path, fallback_suffix: &str) -> PathBuf {
    explicit
        .map(Path::to_path_buf)
        .unwrap_or_else(|| home.join(fallback_suffix))
}

fn nearest_existing_ancestor(path: &Path) -> Option<PathBuf> {
    let mut current = Some(path);
    while let Some(candidate) = current {
        if candidate.exists() {
            return Some(candidate.to_path_buf());
        }
        current = candidate.parent();
    }
    None
}

fn normalize_absolute(path: &Path) -> Result<PathBuf, YaswitchError> {
    if !path.is_absolute() {
        return Err(YaswitchError::new(
            ReasonCode::PathNotAbsolute,
            format!("path {} must be absolute", path.display()),
        ));
    }

    let mut normalized = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => normalized.push(prefix.as_os_str()),
            Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                let _ = normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }

    if !normalized.is_absolute() {
        return Err(YaswitchError::new(
            ReasonCode::PathNotAbsolute,
            format!("normalized path {} is not absolute", normalized.display()),
        ));
    }

    Ok(normalized)
}

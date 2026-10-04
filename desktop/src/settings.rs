//! Persistent app settings.
//!
//! `AppSettings` is a small serde struct that round-trips to a TOML file in
//! the user's config dir (`AppSettings::config_path`). It is wrapped in a
//! GPUI entity and published as the [`Settings`] global during startup
//! (`main.rs`), so any view reads or observes it via `Settings::get(cx)`
//! returning an `Entity<AppSettings>`.

use std::path::PathBuf;

use gpui_kit::{App, AppContext as _, Context, Entity, Global};
use serde::{Deserialize, Serialize};

/// Persisted app settings, serialized as TOML to [`AppSettings::config_path`].
///
/// Every field is optional with `#[serde(default)]`, so a partial or missing
/// file loads fine and a `None` falls through to the next precedence tier.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppSettings {
    /// Folder that imported `PIA-Leistungen-Preise-YYYYMMDD-YYYYMMDD.csv`
    /// tariff tables are copied into and read from, next to the tables
    /// embedded in the binary; `None` means [`AppSettings::default_tarif_dir`].
    #[serde(default)]
    pub tarif_dir: Option<PathBuf>,
    /// File names of the tariff versions the user deactivated. Stored as the
    /// deactivated set so newly shipped or imported versions start active.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub disabled_tarife: Vec<String>,
    /// The user's explicit theme choice: `"light"` or `"dark"`. `None` means
    /// "System": follow the OS appearance.
    #[serde(default)]
    pub theme_mode: Option<String>,
}

impl AppSettings {
    /// `$PIA_CONFIG_DIR` if that env var is set, else
    /// `<config dir>/pia-dashboard`.
    ///
    /// The env var overrides the *directory* (not the file path) so tests can
    /// point it at a tempdir and never touch a real user's settings file.
    pub fn config_dir() -> PathBuf {
        match std::env::var_os("PIA_CONFIG_DIR") {
            Some(dir) => PathBuf::from(dir),
            None => dirs::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("pia-dashboard"),
        }
    }

    /// `settings.toml` in [`AppSettings::config_dir`].
    pub fn config_path() -> PathBuf {
        Self::config_dir().join("settings.toml")
    }

    /// `tarife/` in [`AppSettings::config_dir`].
    pub fn default_tarif_dir() -> PathBuf {
        Self::config_dir().join("tarife")
    }

    /// Loads settings from [`AppSettings::config_path`]. A missing file
    /// yields `Self::default()`; a read or parse error is logged and also
    /// falls back to the default: a corrupt settings file must never block
    /// startup.
    #[tracing::instrument]
    pub fn load() -> Self {
        let path = Self::config_path();
        let settings = match std::fs::read_to_string(&path) {
            Ok(raw) => toml::from_str(&raw).unwrap_or_else(|err| {
                tracing::warn!(
                    path = %path.display(),
                    error = %err,
                    "failed to parse settings file, falling back to defaults"
                );
                Self::default()
            }),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(err) => {
                tracing::warn!(
                    path = %path.display(),
                    error = %err,
                    "failed to read settings file, falling back to defaults"
                );
                Self::default()
            }
        };
        tracing::info!(path = %path.display(), "loaded settings");
        settings
    }

    /// Serializes `self` as pretty TOML to [`AppSettings::config_path`],
    /// creating the parent directory first if it doesn't exist yet.
    #[tracing::instrument(skip(self))]
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(self)
            .map_err(|err| std::io::Error::new(std::io::ErrorKind::InvalidData, err))?;
        std::fs::write(&path, raw)?;
        tracing::info!(path = %path.display(), "saved settings");
        Ok(())
    }

    /// Resolved tariff folder, highest precedence first: `$PIA_TARIF_DIR`,
    /// then `self.tarif_dir`, else [`AppSettings::default_tarif_dir`].
    pub fn resolved_tarif_dir(&self) -> PathBuf {
        if let Some(path) = std::env::var_os("PIA_TARIF_DIR") {
            return PathBuf::from(path);
        }
        self.tarif_dir.clone().unwrap_or_else(Self::default_tarif_dir)
    }

    /// Activates or deactivates the tariff version stored as `file_name`.
    pub fn set_tarif_active(&mut self, file_name: &str, active: bool) {
        self.disabled_tarife.retain(|name| name != file_name);
        if !active {
            self.disabled_tarife.push(file_name.to_string());
        }
    }
}

/// Global wrapping the one `AppSettings` entity for the app's lifetime.
pub struct Settings(pub Entity<AppSettings>);

impl Global for Settings {}

impl Settings {
    /// Returns the app's settings entity, lazily creating and registering it
    /// from `AppSettings::load()` on first call. Idempotent; `main.rs` calls
    /// it eagerly at startup, and test harnesses that skip `main.rs` get the
    /// same entity through the same call.
    pub fn get(cx: &mut App) -> Entity<AppSettings> {
        if let Some(settings) = cx.try_global::<Settings>() {
            return settings.0.clone();
        }
        let entity = cx.new(|_| AppSettings::load());
        cx.set_global(Settings(entity.clone()));
        entity
    }

    /// Mutates the settings entity through `f`, then persists the result.
    /// A save failure is logged, not propagated: an in-memory change must not
    /// crash the caller.
    pub fn update(cx: &mut App, f: impl FnOnce(&mut AppSettings, &mut Context<AppSettings>)) {
        let entity = Self::get(cx);
        entity.update(cx, |settings, cx| {
            f(settings, cx);
            if let Err(err) = settings.save() {
                tracing::warn!(error = %err, "failed to save settings after update");
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Serializes tests that mutate process-wide env vars.
    static ENV_LOCK: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

    #[test]
    fn tarif_dir_round_trips_through_a_temp_config_dir() {
        let _guard = ENV_LOCK.lock();
        let temp = tempfile::tempdir().expect("create temp config dir");
        // SAFETY: mutation is serialized by `ENV_LOCK`, held for the rest of
        // this test; no other thread in this binary touches these variables.
        unsafe {
            std::env::set_var("PIA_CONFIG_DIR", temp.path());
            std::env::remove_var("PIA_TARIF_DIR");
        }

        assert_eq!(
            AppSettings::load(),
            AppSettings::default(),
            "a temp dir with no settings file must load as defaults"
        );
        assert_eq!(AppSettings::default().resolved_tarif_dir(), temp.path().join("tarife"));

        let mut settings = AppSettings {
            tarif_dir: Some(PathBuf::from("/tmp/tarife")),
            disabled_tarife: Vec::new(),
            theme_mode: Some("dark".to_string()),
        };
        settings.set_tarif_active("a.csv", false);
        settings.set_tarif_active("b.csv", false);
        settings.set_tarif_active("a.csv", false);
        settings.set_tarif_active("b.csv", true);
        assert_eq!(settings.disabled_tarife, ["a.csv"]);
        settings.save().expect("save settings");
        let reloaded = AppSettings::load();
        assert_eq!(reloaded, settings);
        assert_eq!(reloaded.resolved_tarif_dir(), PathBuf::from("/tmp/tarife"));

        // The env var wins over the settings file.
        unsafe {
            std::env::set_var("PIA_TARIF_DIR", "/from-env");
        }
        assert_eq!(reloaded.resolved_tarif_dir(), PathBuf::from("/from-env"));

        unsafe {
            std::env::remove_var("PIA_TARIF_DIR");
            std::env::remove_var("PIA_CONFIG_DIR");
        }
    }
}

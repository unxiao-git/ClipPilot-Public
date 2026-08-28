use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri_plugin_global_shortcut::Shortcut;

pub const DEFAULT_MAX_HISTORY_ITEMS: usize = 500;
pub const DEFAULT_SHOW_WINDOW_SHORTCUT: &str = "Ctrl+Shift+V";
const LEGACY_DEFAULT_SHOW_WINDOW_SHORTCUTS: &[&str] = &["Alt+Shift+C", "Ctrl+Alt+P"];

const MIN_HISTORY_ITEMS: usize = 10;
const MAX_HISTORY_ITEMS: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppConfig {
    pub max_history_items: usize,
    pub show_window_shortcut: String,
    #[serde(default)]
    pub start_on_boot: bool,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            max_history_items: DEFAULT_MAX_HISTORY_ITEMS,
            show_window_shortcut: DEFAULT_SHOW_WINDOW_SHORTCUT.to_string(),
            start_on_boot: false,
        }
    }
}

impl AppConfig {
    pub fn normalized(mut self) -> Self {
        self.max_history_items = self
            .max_history_items
            .clamp(MIN_HISTORY_ITEMS, MAX_HISTORY_ITEMS);

        if self.show_window_shortcut.trim().is_empty()
            || LEGACY_DEFAULT_SHOW_WINDOW_SHORTCUTS.contains(&self.show_window_shortcut.trim())
        {
            self.show_window_shortcut = DEFAULT_SHOW_WINDOW_SHORTCUT.to_string();
        } else {
            self.show_window_shortcut = self.show_window_shortcut.trim().to_string();
            if self.show_window_shortcut.parse::<Shortcut>().is_err() {
                self.show_window_shortcut = DEFAULT_SHOW_WINDOW_SHORTCUT.to_string();
            }
        }

        self
    }
}

fn backup_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("config.json.bak")
}

fn temp_path(config_path: &Path) -> PathBuf {
    config_path.with_file_name("config.json.tmp")
}

fn corrupt_path(config_path: &Path) -> PathBuf {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or_default();
    config_path.with_file_name(format!(
        "config.json.corrupt-{}-{}",
        std::process::id(),
        timestamp
    ))
}

fn read_config(config_path: &Path) -> Result<AppConfig, Box<dyn std::error::Error>> {
    let content = fs::read_to_string(config_path)?;
    Ok(serde_json::from_str::<AppConfig>(&content)?)
}

fn read_optional_config(
    config_path: &Path,
) -> Result<Option<AppConfig>, Box<dyn std::error::Error>> {
    if !config_path.exists() {
        return Ok(None);
    }

    match read_config(config_path) {
        Ok(config) => Ok(Some(config)),
        Err(error) => {
            if error.downcast_ref::<serde_json::Error>().is_some() {
                Ok(None)
            } else {
                Err(error)
            }
        }
    }
}

pub fn load_or_create(config_path: &Path) -> Result<AppConfig, Box<dyn std::error::Error>> {
    if config_path.exists() {
        match read_config(config_path) {
            Ok(config) => {
                let normalized = config.normalized();
                save(config_path, &normalized)?;
                return Ok(normalized);
            }
            Err(error) if error.downcast_ref::<serde_json::Error>().is_some() => {
                fs::rename(config_path, corrupt_path(config_path))?;
            }
            Err(error) => return Err(error),
        }
    }

    for candidate_path in [backup_path(config_path), temp_path(config_path)] {
        if let Some(config) = read_optional_config(&candidate_path)? {
            let normalized = config.normalized();
            save(config_path, &normalized)?;
            return Ok(normalized);
        }
    }

    let config = AppConfig::default().normalized();
    save(config_path, &config)?;
    Ok(config)
}

fn remove_if_present(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

fn restore_backup(config_path: &Path, backup_config_path: &Path) -> io::Result<()> {
    if config_path.exists() {
        fs::remove_file(config_path)?;
    }
    fs::rename(backup_config_path, config_path)
}

fn rollback_new_primary(
    config_path: &Path,
    backup_config_path: &Path,
    had_primary: bool,
) -> io::Result<()> {
    if had_primary {
        restore_backup(config_path, backup_config_path)
    } else {
        remove_if_present(config_path)
    }
}

fn combine_errors(original: Box<dyn std::error::Error>, recovery: io::Error) -> Box<dyn std::error::Error> {
    Box::new(io::Error::new(
        ErrorKind::Other,
        format!("{original}; configuration rollback failed: {recovery}"),
    ))
}

#[cfg(unix)]
fn sync_parent_directory(config_path: &Path) -> io::Result<()> {
    if let Some(parent) = config_path.parent() {
        File::open(parent)?.sync_all()?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn sync_parent_directory(_config_path: &Path) -> io::Result<()> {
    Ok(())
}

fn rollback_new_primary_and_sync(
    config_path: &Path,
    backup_config_path: &Path,
    had_primary: bool,
) -> io::Result<()> {
    rollback_new_primary(config_path, backup_config_path, had_primary)?;
    sync_parent_directory(config_path)
}

pub fn save(config_path: &Path, config: &AppConfig) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(parent) = config_path.parent() {
        fs::create_dir_all(parent)?;
    }

    let normalized = config.clone().normalized();
    let content = format!("{}\n", serde_json::to_string_pretty(&normalized)?);
    let temporary_config_path = temp_path(config_path);
    let backup_config_path = backup_path(config_path);

    let mut temporary_file: File = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(&temporary_config_path)?;
    temporary_file.write_all(content.as_bytes())?;
    temporary_file.flush()?;
    temporary_file.sync_all()?;
    drop(temporary_file);

    let had_primary = config_path.exists();
    if had_primary {
        remove_if_present(&backup_config_path)?;
        fs::rename(config_path, &backup_config_path)?;
    }

    if let Err(error) = fs::rename(&temporary_config_path, config_path) {
        let original = Box::new(error) as Box<dyn std::error::Error>;
        if let Err(recovery) = rollback_new_primary_and_sync(
            config_path,
            &backup_config_path,
            had_primary,
        ) {
            return Err(combine_errors(original, recovery));
        }
        return Err(original);
    }

    if let Err(error) = sync_parent_directory(config_path) {
        let original = Box::new(error) as Box<dyn std::error::Error>;
        if let Err(recovery) = rollback_new_primary_and_sync(
            config_path,
            &backup_config_path,
            had_primary,
        ) {
            return Err(combine_errors(original, recovery));
        }
        return Err(original);
    }

    if let Err(error) = read_config(config_path) {
        if let Err(recovery) = rollback_new_primary_and_sync(
            config_path,
            &backup_config_path,
            had_primary,
        ) {
            return Err(combine_errors(error, recovery));
        }
        return Err(error);
    }

    if let Err(error) = remove_if_present(&backup_config_path) {
        let original = Box::new(error) as Box<dyn std::error::Error>;
        if let Err(recovery) = rollback_new_primary_and_sync(
            config_path,
            &backup_config_path,
            had_primary,
        ) {
            return Err(combine_errors(original, recovery));
        }
        return Err(original);
    }

    if let Err(error) = sync_parent_directory(config_path) {
        eprintln!("configuration directory sync failed after save: {error}");
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{
        load_or_create, save, AppConfig, DEFAULT_MAX_HISTORY_ITEMS, DEFAULT_SHOW_WINDOW_SHORTCUT,
        MAX_HISTORY_ITEMS, MIN_HISTORY_ITEMS,
    };

    fn unique_temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "clippilot-settings-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ))
    }

    #[test]
    fn load_recovers_backup_and_quarantines_malformed_primary() {
        let directory = unique_temp_root("recovery");
        fs::create_dir_all(&directory).expect("create test directory");
        let config_path = directory.join("config.json");
        let backup_path = directory.join("config.json.bak");
        fs::write(&config_path, b"{not-json").expect("malformed primary");
        let backup_config = AppConfig {
            max_history_items: 777,
            show_window_shortcut: "Alt+Shift+X".to_string(),
            start_on_boot: false,
        };
        let backup_content = format!(
            "{}\n",
            serde_json::to_string_pretty(&backup_config).expect("serialize backup")
        );
        fs::write(&backup_path, backup_content).expect("backup");
        assert!(backup_path.is_file());

        let loaded = load_or_create(&config_path).expect("recover");
        assert_eq!(loaded.max_history_items, 777);
        assert_eq!(loaded.show_window_shortcut, "Alt+Shift+X");
        assert!(directory.read_dir().expect("read test directory").any(|entry| {
            entry
                .expect("read directory entry")
                .file_name()
                .to_string_lossy()
                .starts_with("config.json.corrupt-")
        }));
        let final_content = fs::read_to_string(&config_path).expect("read recovered config");
        serde_json::from_str::<AppConfig>(&final_content).expect("parse recovered config");

        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn successive_saves_preserve_the_second_configuration() {
        let directory = unique_temp_root("successive-saves");
        let config_path = directory.join("config.json");
        save(
            &config_path,
            &AppConfig {
                max_history_items: 100,
                show_window_shortcut: "Alt+Shift+X".to_string(),
                start_on_boot: false,
            },
        )
        .expect("first save");
        save(
            &config_path,
            &AppConfig {
                max_history_items: 9000,
                show_window_shortcut: "Ctrl+Alt+Z".to_string(),
                start_on_boot: false,
            },
        )
        .expect("second save");

        let loaded = load_or_create(&config_path).expect("load second configuration");
        assert_eq!(loaded.max_history_items, 9000);
        assert_eq!(loaded.show_window_shortcut, "Ctrl+Alt+Z");

        fs::remove_dir_all(directory).expect("remove test directory");
    }

    #[test]
    fn normalized_clamps_history_and_trims_shortcut() {
        let normalized = AppConfig {
            max_history_items: 1,
            show_window_shortcut: "  Alt+Shift+X  ".to_string(),
            start_on_boot: false,
        }
        .normalized();

        assert_eq!(normalized.max_history_items, MIN_HISTORY_ITEMS);
        assert_eq!(normalized.show_window_shortcut, "Alt+Shift+X");
    }

    #[test]
    fn normalized_defaults_invalid_shortcut() {
        let normalized = AppConfig {
            max_history_items: MAX_HISTORY_ITEMS + 1,
            show_window_shortcut: "invalid-shortcut".to_string(),
            start_on_boot: false,
        }
        .normalized();

        assert_eq!(normalized.max_history_items, MAX_HISTORY_ITEMS);
        assert_eq!(
            normalized.show_window_shortcut,
            DEFAULT_SHOW_WINDOW_SHORTCUT
        );
    }

    #[test]
    fn normalized_migrates_temporary_default_shortcuts() {
        for shortcut in ["Alt+Shift+C", "Ctrl+Alt+P"] {
            let normalized = AppConfig {
                max_history_items: DEFAULT_MAX_HISTORY_ITEMS,
                show_window_shortcut: shortcut.to_string(),
                start_on_boot: false,
            }
            .normalized();

            assert_eq!(
                normalized.show_window_shortcut,
                DEFAULT_SHOW_WINDOW_SHORTCUT
            );
        }
    }

    #[test]
    fn normalized_keeps_current_default_shortcut() {
        let normalized = AppConfig {
            max_history_items: DEFAULT_MAX_HISTORY_ITEMS,
            show_window_shortcut: "Ctrl+Shift+V".to_string(),
            start_on_boot: false,
        }
        .normalized();

        assert_eq!(
            normalized.show_window_shortcut,
            DEFAULT_SHOW_WINDOW_SHORTCUT
        );
    }

    #[test]
    fn missing_start_on_boot_defaults_to_disabled() {
        let config: AppConfig = serde_json::from_str(
            r#"{"maxHistoryItems":500,"showWindowShortcut":"Ctrl+Shift+V"}"#,
        )
        .expect("legacy config should deserialize");

        assert!(!config.start_on_boot);
    }

    #[test]
    fn save_and_load_preserve_start_on_boot() {
        let directory = unique_temp_root("start-on-boot");
        let config_path = directory.join("config.json");
        let expected = AppConfig {
            max_history_items: 500,
            show_window_shortcut: "Ctrl+Shift+V".to_string(),
            start_on_boot: true,
        };

        save(&config_path, &expected).expect("save config");
        let loaded = load_or_create(&config_path).expect("load config");

        assert!(loaded.start_on_boot);
        fs::remove_dir_all(directory).expect("remove test directory");
    }
}

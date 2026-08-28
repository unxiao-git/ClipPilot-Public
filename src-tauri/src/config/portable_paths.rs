use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Clone)]
pub struct PortablePaths {
    pub root_dir: PathBuf,
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub logs_dir: PathBuf,
    pub clipboard_images_dir: PathBuf,
    pub database_path: PathBuf,
    pub config_path: PathBuf,
}

#[derive(Debug, thiserror::Error)]
#[error("{operation} failed for {path}: {source}")]
pub struct PortablePathError {
    pub operation: &'static str,
    pub path: PathBuf,
    #[source]
    pub source: io::Error,
}

impl PortablePathError {
    fn new(operation: &'static str, path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self {
            operation,
            path: path.into(),
            source,
        }
    }
}

pub fn paths_for_root(root_dir: PathBuf) -> PortablePaths {
    let config_dir = root_dir.join("config");
    let data_dir = root_dir.join("data");
    let assets_dir = root_dir.join("assets");
    let logs_dir = root_dir.join("logs");
    let clipboard_images_dir = assets_dir.join("clipboard-images");

    PortablePaths {
        root_dir,
        config_path: config_dir.join("config.json"),
        database_path: data_dir.join("clippilot.db"),
        config_dir,
        data_dir,
        assets_dir,
        logs_dir,
        clipboard_images_dir,
    }
}

pub fn ensure_portable_dirs(
    _app: &tauri::AppHandle,
) -> Result<PortablePaths, Box<dyn std::error::Error>> {
    let executable = std::env::current_exe().map_err(|source| {
        PortablePathError::new("resolve executable path", "<current executable>", source)
    })?;
    let root_dir = executable.parent().ok_or_else(|| {
        PortablePathError::new(
            "resolve executable directory",
            executable.clone(),
            io::Error::new(io::ErrorKind::InvalidData, "executable has no parent directory"),
        )
    })?;

    Ok(ensure_portable_dirs_at(root_dir)?)
}

pub fn ensure_portable_dirs_at(root_dir: &Path) -> Result<PortablePaths, PortablePathError> {
    let paths = paths_for_root(root_dir.to_path_buf());
    let directories = [
        &paths.config_dir,
        &paths.data_dir,
        &paths.assets_dir,
        &paths.logs_dir,
        &paths.clipboard_images_dir,
    ];

    for directory in directories {
        fs::create_dir_all(directory).map_err(|source| {
            PortablePathError::new("create portable directory", directory, source)
        })?;
        probe_writable(directory)?;
    }

    Ok(paths)
}

fn probe_writable(directory: &Path) -> Result<(), PortablePathError> {
    let probe_path = directory.join(format!(
        ".clippilot-write-test-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|value| value.as_nanos())
            .unwrap_or_default()
    ));
    let mut file: File = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe_path)
        .map_err(|source| PortablePathError::new("probe portable directory", &probe_path, source))?;

    let probe_result = (|| {
        file.write_all(b"ClipPilot").map_err(|source| {
            PortablePathError::new("write portable directory probe", &probe_path, source)
        })?;
        file.sync_all().map_err(|source| {
            PortablePathError::new("sync portable directory probe", &probe_path, source)
        })?;
        Ok::<(), PortablePathError>(())
    })();
    drop(file);

    if let Err(error) = probe_result {
        let _ = fs::remove_file(&probe_path);
        return Err(error);
    }

    fs::remove_file(&probe_path)
        .map_err(|source| PortablePathError::new("remove portable directory probe", probe_path, source))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        path::{Path, PathBuf},
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::{ensure_portable_dirs_at, paths_for_root};

    fn unique_temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "clippilot-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system clock")
                .as_nanos()
        ))
    }

    #[test]
    fn paths_are_below_the_executable_root() {
        let root = PathBuf::from(r"E:\portable\ClipPilot");
        let paths = paths_for_root(root.clone());

        assert_eq!(paths.root_dir, root);
        assert_eq!(paths.config_path, root.join("config/config.json"));
        assert_eq!(paths.database_path, root.join("data/clippilot.db"));
        assert_eq!(
            paths.clipboard_images_dir,
            root.join("assets/clipboard-images")
        );
        assert_eq!(paths.logs_dir, root.join("logs"));
    }

    #[test]
    fn layout_creates_directories_and_removes_write_probe() {
        let root = unique_temp_root("layout");
        let paths = ensure_portable_dirs_at(&root).expect("portable layout");

        assert!(paths.config_dir.is_dir());
        assert!(paths.data_dir.is_dir());
        assert!(paths.assets_dir.is_dir());
        assert!(paths.clipboard_images_dir.is_dir());
        assert!(paths.logs_dir.is_dir());
        assert!(!root.join(".clippilot-write-test").exists());

        for directory in [
            &paths.config_dir,
            &paths.data_dir,
            &paths.assets_dir,
            &paths.logs_dir,
            &paths.clipboard_images_dir,
        ] {
            assert!(
                fs::read_dir(directory)
                    .expect("read runtime directory")
                    .flatten()
                    .all(|entry| !entry
                        .file_name()
                        .to_string_lossy()
                        .starts_with(".clippilot-write-test-")),
                "probe residue in {}",
                directory.display()
            );
        }

        fs::remove_dir_all(root).expect("remove test root");
    }

    #[test]
    fn regular_file_root_reports_the_blocking_path() {
        let root = unique_temp_root("file-root");
        fs::write(&root, b"not a directory").expect("create blocking file");

        let error = ensure_portable_dirs_at(Path::new(&root)).expect_err("file root must fail");
        assert!(error.to_string().contains(root.to_string_lossy().as_ref()));

        fs::remove_file(root).expect("remove blocking file");
    }
}

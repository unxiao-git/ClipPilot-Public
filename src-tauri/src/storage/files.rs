use std::path::{Path, PathBuf};

pub fn remove_unreferenced_images(image_paths: &[String], image_root: &Path) {
    for image_path in image_paths {
        if let Err(error) = remove_unreferenced_image(image_path, image_root) {
            eprintln!("ClipPilot image cleanup error: {error}");
        }
    }
}

pub fn read_clipboard_image(
    image_path: &str,
    image_root: &Path,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let path = resolve_image_path(image_path, image_root)?
        .ok_or_else(|| "clipboard image file not found".to_string())?;

    Ok(std::fs::read(path)?)
}

fn remove_unreferenced_image(
    image_path: &str,
    image_root: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(path) = resolve_image_path(image_path, image_root)? {
        std::fs::remove_file(path)?;
    }

    Ok(())
}

fn resolve_image_path(
    image_path: &str,
    image_root: &Path,
) -> Result<Option<PathBuf>, Box<dyn std::error::Error>> {
    let path = PathBuf::from(image_path);

    let path_exists = path.exists();
    if path_exists && is_inside_directory(&path, image_root)? {
        return Ok(Some(path));
    }

    let Some(file_name) = path.file_name() else {
        return Ok(None);
    };
    let relocated_path = image_root.join(file_name);

    if !relocated_path.exists() {
        if path_exists {
            return Err("clipboard image path is outside image directory".into());
        }
        return Ok(None);
    }
    if !is_inside_directory(&relocated_path, image_root)? {
        return Err("clipboard image path is outside image directory".into());
    }

    Ok(Some(relocated_path))
}

fn is_inside_directory(path: &Path, directory: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let path = path.canonicalize()?;
    let directory = directory.canonicalize()?;

    Ok(path.starts_with(directory))
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    use super::read_clipboard_image;

    #[test]
    fn relocated_image_resolves_inside_the_current_portable_root() {
        let root = std::env::temp_dir().join(format!(
            "clippilot-files-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let image_root = root.join("assets/clipboard-images");
        fs::create_dir_all(&image_root).expect("create image directory");
        let image_path = image_root.join("image.png");
        fs::write(&image_path, b"image-bytes").expect("write image");

        let old_path = root.join("old-portable-folder/assets/clipboard-images/image.png");
        let bytes = read_clipboard_image(&old_path.to_string_lossy(), &image_root)
            .expect("read relocated image");
        assert_eq!(bytes, b"image-bytes");

        fs::remove_dir_all(root).expect("remove test directory");
    }

    #[test]
    fn copied_image_prefers_the_current_portable_root_when_old_path_still_exists() {
        let root = std::env::temp_dir().join(format!(
            "clippilot-files-copy-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("system time")
                .as_nanos()
        ));
        let image_root = root.join("new-portable-folder/assets/clipboard-images");
        let old_image_root = root.join("old-portable-folder/assets/clipboard-images");
        fs::create_dir_all(&image_root).expect("create new image directory");
        fs::create_dir_all(&old_image_root).expect("create old image directory");
        let old_image_path = old_image_root.join("image.png");
        let new_image_path = image_root.join("image.png");
        fs::write(&old_image_path, b"old-image-bytes").expect("write old image");
        fs::write(&new_image_path, b"new-image-bytes").expect("write new image");

        let bytes = read_clipboard_image(&old_image_path.to_string_lossy(), &image_root)
            .expect("read copied image from the current root");
        assert_eq!(bytes, b"new-image-bytes");

        fs::remove_dir_all(root).expect("remove test directory");
    }
}

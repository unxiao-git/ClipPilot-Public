use std::{
    fs::File,
    io::{BufWriter, ErrorKind},
    path::PathBuf,
    sync::{Arc, Mutex},
    thread,
    time::Duration,
};

use image::{codecs::png::PngEncoder, ColorType, ImageEncoder};
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::{app::AppState, clipboard::HISTORY_CHANGED_EVENT, storage};

const POLL_INTERVAL: Duration = Duration::from_millis(700);

#[derive(Default)]
struct ClipboardSnapshot {
    text: String,
    image_hash: String,
}

fn persist_text_after_change<F>(
    snapshot: &Mutex<ClipboardSnapshot>,
    content: &str,
    persist: F,
) -> Result<bool, String>
where
    F: FnOnce() -> Result<(), String>,
{
    {
        let previous = snapshot.lock().map_err(|error| error.to_string())?;
        if previous.text == content {
            return Ok(false);
        }
    }

    persist()?;
    snapshot.lock().map_err(|error| error.to_string())?.text = content.to_string();
    Ok(true)
}

fn persist_image_after_change<F>(
    snapshot: &Mutex<ClipboardSnapshot>,
    content_hash: &str,
    persist: F,
) -> Result<bool, String>
where
    F: FnOnce() -> Result<(), String>,
{
    {
        let previous = snapshot.lock().map_err(|error| error.to_string())?;
        if previous.image_hash == content_hash {
            return Ok(false);
        }
    }

    persist()?;
    snapshot
        .lock()
        .map_err(|error| error.to_string())?
        .image_hash = content_hash.to_string();
    Ok(true)
}

pub fn start_listener(app: AppHandle) {
    let snapshot = Arc::new(Mutex::new(ClipboardSnapshot::default()));

    thread::spawn(move || loop {
        if let Err(error) = capture_clipboard(&app, &snapshot) {
            let state = app.state::<AppState>();
            crate::app::startup::append_log(
                &state.paths.logs_dir,
                "clipboard-listener",
                &error.to_string(),
            );
            eprintln!("ClipPilot clipboard listener error: {error}");
        }

        thread::sleep(POLL_INTERVAL);
    });
}

fn capture_clipboard(
    app: &AppHandle,
    snapshot: &Arc<Mutex<ClipboardSnapshot>>,
) -> Result<(), Box<dyn std::error::Error>> {
    capture_text_clipboard(app, snapshot)?;
    capture_image_clipboard(app, snapshot)?;

    Ok(())
}

fn capture_text_clipboard(
    app: &AppHandle,
    snapshot: &Arc<Mutex<ClipboardSnapshot>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let content = match app.clipboard().read_text() {
        Ok(content) => content,
        Err(_) => return Ok(()),
    };

    if content.trim().is_empty() {
        return Ok(());
    }

    let state = app.state::<AppState>();
    let max_history_items = state
        .config
        .lock()
        .map_err(|error| error.to_string())?
        .max_history_items;
    let item = storage::history::new_text_item(content.clone());
    let database_path = state.paths.database_path.clone();
    let clipboard_images_dir = state.paths.clipboard_images_dir.clone();
    let blackboard_capture = state
        .blackboard_capture
        .lock()
        .map_err(|error| error.to_string())
        .map(|enabled| *enabled)?;

    persist_text_after_change(snapshot, &content, || {
        let result = storage::history::insert(&database_path, &item, max_history_items)
            .map_err(|error| error.to_string())?;

        if blackboard_capture {
            if let Some(content) = item.content.as_deref() {
                storage::blackboard::add_today_stream_item(&database_path, content, "clipboard")
                    .map_err(|error| error.to_string())?;
            }
        }

        storage::files::remove_unreferenced_images(
            &result.removed_image_paths,
            &clipboard_images_dir,
        );
        app.emit(HISTORY_CHANGED_EVENT, ())
            .map_err(|error| error.to_string())?;

        Ok(())
    })
    .map_err(|error| Box::new(std::io::Error::new(ErrorKind::Other, error)))?;

    Ok(())
}

fn capture_image_clipboard(
    app: &AppHandle,
    snapshot: &Arc<Mutex<ClipboardSnapshot>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let image = match app.clipboard().read_image() {
        Ok(image) => image,
        Err(_) => return Ok(()),
    };

    let width = image.width();
    let height = image.height();
    let rgba = image.rgba();
    let content_hash = storage::history::image_hash(rgba, width, height);

    let state = app.state::<AppState>();
    let max_history_items = state
        .config
        .lock()
        .map_err(|error| error.to_string())?
        .max_history_items;
    let image_dir = state.paths.clipboard_images_dir.clone();
    let database_path = state.paths.database_path.clone();
    let image_hash = content_hash.clone();

    persist_image_after_change(snapshot, &content_hash, || {
        let image_path = save_clipboard_image(&image_dir, &image_hash, rgba, width, height)
            .map_err(|error| error.to_string())?;
        let item = storage::history::new_image_item(
            image_path.to_string_lossy().to_string(),
            width,
            height,
            image_hash.clone(),
        );
        let result = storage::history::insert(&database_path, &item, max_history_items)
            .map_err(|error| error.to_string())?;

        storage::files::remove_unreferenced_images(&result.removed_image_paths, &image_dir);
        app.emit(HISTORY_CHANGED_EVENT, ())
            .map_err(|error| error.to_string())?;

        Ok(())
    })
    .map_err(|error| Box::new(std::io::Error::new(ErrorKind::Other, error)))?;

    Ok(())
}

fn save_clipboard_image(
    image_dir: &PathBuf,
    content_hash: &str,
    rgba: &[u8],
    width: u32,
    height: u32,
) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let file_name = format!("{}.png", content_hash.replace(':', "-"));
    let image_path = image_dir.join(file_name);

    if image_path.exists() {
        return Ok(image_path);
    }

    let file = File::create(&image_path)?;
    let writer = BufWriter::new(file);
    let encoder = PngEncoder::new(writer);
    encoder.write_image(rgba, width, height, ColorType::Rgba8.into())?;

    Ok(image_path)
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::{persist_image_after_change, persist_text_after_change, ClipboardSnapshot};

    #[test]
    fn text_snapshot_updates_only_after_persistence_succeeds() {
        let snapshot = Mutex::new(ClipboardSnapshot::default());

        let failed = persist_text_after_change(&snapshot, "retry-me", || {
            Err("persistence failed".to_string())
        });
        assert!(failed.is_err());
        assert!(snapshot.lock().expect("snapshot lock").text.is_empty());

        let succeeded = persist_text_after_change(&snapshot, "retry-me", || Ok(()));
        assert_eq!(succeeded.expect("retry persistence"), true);
        assert_eq!(snapshot.lock().expect("snapshot lock").text, "retry-me");
    }

    #[test]
    fn image_snapshot_updates_only_after_persistence_succeeds() {
        let snapshot = Mutex::new(ClipboardSnapshot::default());

        let failed = persist_image_after_change(&snapshot, "image:retry-me", || {
            Err("persistence failed".to_string())
        });
        assert!(failed.is_err());
        assert!(snapshot
            .lock()
            .expect("snapshot lock")
            .image_hash
            .is_empty());

        let succeeded = persist_image_after_change(&snapshot, "image:retry-me", || Ok(()));
        assert_eq!(succeeded.expect("retry persistence"), true);
        assert_eq!(
            snapshot.lock().expect("snapshot lock").image_hash,
            "image:retry-me"
        );
    }
}

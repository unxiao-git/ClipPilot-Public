use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

pub fn append_log(logs_dir: &Path, operation: &str, message: &str) {
    if fs::create_dir_all(logs_dir).is_err() {
        return;
    }

    let log_path = logs_dir.join("clippilot.log");
    let Ok(mut file) = OpenOptions::new().create(true).append(true).open(log_path) else {
        return;
    };

    let _ = writeln!(file, "[{operation}] {message}");
    let _ = file.flush();
}

pub fn report_startup_failure(message: &str) {
    let prompt = format!(
        "ClipPilot 无法启动。\n\n运行时数据必须留在 ClipPilot.exe 同级目录。\n原始失败原因：{message}\n\n请把整个便携目录移动到可写位置后重试。"
    );

    if let Ok(executable) = std::env::current_exe() {
        if let Some(parent) = executable.parent() {
            append_log(&parent.join("logs"), "startup", message);
        }
    }

    show_startup_message(&prompt);
}

#[cfg(windows)]
fn show_startup_message(message: &str) {
    use std::{ffi::OsStr, iter::once, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

    let message: Vec<u16> = OsStr::new(message)
        .encode_wide()
        .chain(once(0))
        .collect();
    let title: Vec<u16> = OsStr::new("ClipPilot 启动失败")
        .encode_wide()
        .chain(once(0))
        .collect();

    unsafe {
        MessageBoxW(
            std::ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        );
    }
}

#[cfg(not(windows))]
fn show_startup_message(message: &str) {
    eprintln!("{message}");
}

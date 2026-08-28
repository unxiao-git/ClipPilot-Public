use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartupEntrySnapshot {
    pub value: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum AutostartError {
    #[error("autostart is only supported on Windows")]
    UnsupportedPlatform,
    #[error("{operation}: {source}")]
    Io {
        operation: &'static str,
        #[source]
        source: std::io::Error,
    },
    #[cfg(windows)]
    #[error("{operation} failed with Win32 error code {code}")]
    Registry { operation: &'static str, code: u32 },
    #[cfg(windows)]
    #[error("{operation}: {message}")]
    Rollback {
        operation: &'static str,
        message: String,
    },
}

impl AutostartError {
    fn io(operation: &'static str, source: std::io::Error) -> Self {
        Self::Io { operation, source }
    }

    #[cfg(windows)]
    fn registry(operation: &'static str, code: u32) -> Self {
        Self::Registry { operation, code }
    }
}

pub const RUN_KEY_PATH: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE_NAME: &str = "ClipPilot";

pub fn format_run_value(executable: &Path) -> String {
    format!("\"{}\"", executable.to_string_lossy())
}

pub fn sync(enabled: bool) -> Result<StartupEntrySnapshot, AutostartError> {
    let executable =
        std::env::current_exe().map_err(|error| AutostartError::io("resolve executable", error))?;
    sync_at(enabled, &executable)
}

pub fn sync_at(enabled: bool, executable: &Path) -> Result<StartupEntrySnapshot, AutostartError> {
    #[cfg(windows)]
    {
        let previous = StartupEntrySnapshot {
            value: read_value()?,
        };
        let mutation = if enabled {
            write_value(&format_run_value(executable))
        } else {
            delete_value_if_present()
        };

        return match mutation {
            Ok(()) => Ok(previous),
            Err(error) => match restore_value(&previous) {
                Ok(()) => Err(error),
                Err(rollback) => Err(AutostartError::Rollback {
                    operation: "synchronize Run value",
                    message: format!("{error}; rollback failed: {rollback}"),
                }),
            },
        };
    }

    #[cfg(not(windows))]
    {
        let _ = (enabled, executable);
        Err(AutostartError::UnsupportedPlatform)
    }
}

#[cfg(windows)]
fn restore_value(snapshot: &StartupEntrySnapshot) -> Result<(), AutostartError> {
    match &snapshot.value {
        Some(value) => write_value(value),
        None => delete_value_if_present(),
    }
}

pub fn restore(snapshot: &StartupEntrySnapshot) -> Result<(), AutostartError> {
    #[cfg(windows)]
    {
        restore_value(snapshot)
    }

    #[cfg(not(windows))]
    {
        let _ = snapshot;
        Err(AutostartError::UnsupportedPlatform)
    }
}

#[cfg(windows)]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
fn close_key(key: windows_sys::Win32::System::Registry::HKEY) -> Result<(), AutostartError> {
    let status = unsafe { windows_sys::Win32::System::Registry::RegCloseKey(key) };
    if status == windows_sys::Win32::Foundation::ERROR_SUCCESS {
        Ok(())
    } else {
        Err(AutostartError::registry("close Run key", status))
    }
}

#[cfg(windows)]
fn close_and_return<T>(
    key: windows_sys::Win32::System::Registry::HKEY,
    result: Result<T, AutostartError>,
) -> Result<T, AutostartError> {
    match result {
        Err(error) => {
            let _ = close_key(key);
            Err(error)
        }
        Ok(value) => {
            close_key(key)?;
            Ok(value)
        }
    }
}

#[cfg(windows)]
fn read_value() -> Result<Option<String>, AutostartError> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegOpenKeyExW, RegQueryValueExW, HKEY_CURRENT_USER, KEY_READ,
    };

    let key_path = wide(RUN_KEY_PATH);
    let value_name = wide(RUN_VALUE_NAME);
    let mut key = null_mut();
    let status =
        unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, key_path.as_ptr(), 0, KEY_READ, &mut key) };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status != ERROR_SUCCESS {
        return Err(AutostartError::registry("open Run key for read", status));
    }

    let mut value_type = 0;
    let mut byte_len = 0;
    let status = unsafe {
        RegQueryValueExW(
            key,
            value_name.as_ptr(),
            null_mut(),
            &mut value_type,
            null_mut(),
            &mut byte_len,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return close_and_return(key, Ok(None));
    }
    if status != ERROR_SUCCESS {
        return close_and_return(
            key,
            Err(AutostartError::registry(
                "query ClipPilot Run value size",
                status,
            )),
        );
    }

    let mut data = vec![0u16; (byte_len as usize / 2).saturating_add(1)];
    let status = unsafe {
        RegQueryValueExW(
            key,
            value_name.as_ptr(),
            null_mut(),
            &mut value_type,
            data.as_mut_ptr() as *mut u8,
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return close_and_return(
            key,
            Err(AutostartError::registry(
                "query ClipPilot Run value",
                status,
            )),
        );
    }

    let unit_len = (byte_len as usize / 2).min(data.len());
    let units = &data[..unit_len];
    let end = units.iter().position(|&unit| unit == 0).unwrap_or(unit_len);
    let value = String::from_utf16_lossy(&units[..end]);
    close_and_return(key, Ok(Some(value)))
}

#[cfg(windows)]
fn write_value(value: &str) -> Result<(), AutostartError> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        RegCreateKeyW, RegSetValueExW, HKEY_CURRENT_USER, REG_SZ,
    };

    let key_path = wide(RUN_KEY_PATH);
    let value_name = wide(RUN_VALUE_NAME);
    let data = wide(value);
    let mut key = null_mut();
    let status = unsafe { RegCreateKeyW(HKEY_CURRENT_USER, key_path.as_ptr(), &mut key) };
    if status != ERROR_SUCCESS {
        return Err(AutostartError::registry("create Run key for write", status));
    }

    let status = unsafe {
        RegSetValueExW(
            key,
            value_name.as_ptr(),
            0,
            REG_SZ,
            data.as_ptr() as *const u8,
            (data.len() * std::mem::size_of::<u16>()) as u32,
        )
    };
    if status != ERROR_SUCCESS {
        return close_and_return(
            key,
            Err(AutostartError::registry("set ClipPilot Run value", status)),
        );
    }
    close_key(key)
}

#[cfg(windows)]
fn delete_value_if_present() -> Result<(), AutostartError> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteValueW, RegOpenKeyExW, HKEY_CURRENT_USER, KEY_SET_VALUE,
    };

    let key_path = wide(RUN_KEY_PATH);
    let value_name = wide(RUN_VALUE_NAME);
    let mut key = null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            key_path.as_ptr(),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if status != ERROR_SUCCESS {
        return Err(AutostartError::registry("open Run key for delete", status));
    }

    let status = unsafe { RegDeleteValueW(key, value_name.as_ptr()) };
    if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
        return close_and_return(
            key,
            Err(AutostartError::registry(
                "delete ClipPilot Run value",
                status,
            )),
        );
    }
    close_key(key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_value_quotes_executable_paths_with_spaces() {
        let path = Path::new(r"C:\Tools\Clip Pilot\ClipPilot.exe");
        assert_eq!(
            format_run_value(path),
            r#""C:\Tools\Clip Pilot\ClipPilot.exe""#
        );
    }

    #[test]
    fn startup_snapshot_can_represent_absent_and_existing_values() {
        let absent = StartupEntrySnapshot { value: None };
        let existing = StartupEntrySnapshot {
            value: Some(r#""C:\Old\ClipPilot.exe""#.to_string()),
        };

        assert_eq!(absent.value, None);
        assert_eq!(existing.value.as_deref(), Some(r#""C:\Old\ClipPilot.exe""#));
    }

    #[cfg(not(windows))]
    #[test]
    fn non_windows_sync_reports_unsupported_platform() {
        let error = sync_at(false, Path::new("ClipPilot.exe")).expect_err("unsupported platform");
        assert!(error.to_string().contains("only supported on Windows"));
    }
}

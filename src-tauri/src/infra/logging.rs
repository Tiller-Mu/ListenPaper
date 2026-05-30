use std::{
    fs::{self, OpenOptions},
    io::Write,
    panic::PanicHookInfo,
    path::PathBuf,
    sync::{Mutex, OnceLock},
};

use chrono::{DateTime, Local};

use crate::error::AppResult;

use super::fs_store::app_dir;

pub const LOG_DIR: &str = "logs";

static LOG_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();

pub fn init_logging() {
    install_panic_hook();
    log_info("app.start", "ListenPaper 启动");
}

pub fn install_panic_hook() {
    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let default_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic_info| {
            log_panic(panic_info);
            default_hook(panic_info);
        }));
    });
}

pub fn log_info(action: &str, message: impl AsRef<str>) {
    write_log("INFO", action, message.as_ref());
}

pub fn log_warn(action: &str, message: impl AsRef<str>) {
    write_log("WARN", action, message.as_ref());
}

pub fn log_error(action: &str, message: impl AsRef<str>) {
    write_log("ERROR", action, message.as_ref());
}

fn log_panic(panic_info: &PanicHookInfo<'_>) {
    let location = panic_info
        .location()
        .map(|location| format!("{}:{}", location.file(), location.line()))
        .unwrap_or_else(|| "unknown location".to_string());
    let message = panic_payload_message(panic_info);
    write_log("PANIC", "panic", &format!("{message}; location={location}"));
}

fn panic_payload_message(panic_info: &PanicHookInfo<'_>) -> String {
    let payload = panic_info.payload();
    if let Some(message) = payload.downcast_ref::<&str>() {
        (*message).to_string()
    } else if let Some(message) = payload.downcast_ref::<String>() {
        message.clone()
    } else {
        "non-string panic payload".to_string()
    }
}

fn write_log(level: &str, action: &str, message: &str) {
    let now = Local::now();
    let line = format!(
        "{} [{level}] {} - {}\n",
        now.format("%Y-%m-%d %H:%M:%S%.3f%:z"),
        sanitize_log_text(action),
        sanitize_log_text(message)
    );

    let lock = LOG_LOCK.get_or_init(|| Mutex::new(()));
    let _guard = lock.lock().unwrap_or_else(|poisoned| poisoned.into_inner());

    write_console_line(level, &line);

    if let Err(error) = append_log_line(now, &line) {
        eprintln!("ListenPaper 日志写入失败：{error}; {line}");
    }
}

fn write_console_line(level: &str, line: &str) {
    match level {
        "WARN" | "ERROR" | "PANIC" => eprint!("{line}"),
        _ => print!("{line}"),
    }
}

fn append_log_line(now: DateTime<Local>, line: &str) -> AppResult<()> {
    let path = log_file_path(now)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())?;
    Ok(())
}

fn log_file_path(now: DateTime<Local>) -> AppResult<PathBuf> {
    Ok(app_dir()?
        .join(LOG_DIR)
        .join(format!("{}.log", now.format("%Y-%m-%d"))))
}

fn sanitize_log_text(value: &str) -> String {
    value
        .chars()
        .map(|character| match character {
            '\r' | '\n' => ' ',
            _ => character,
        })
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::sanitize_log_text;

    #[test]
    fn normalizes_multiline_log_text() {
        assert_eq!(
            sanitize_log_text("first line\r\nsecond line"),
            "first line  second line"
        );
    }
}

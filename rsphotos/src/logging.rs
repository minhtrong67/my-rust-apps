//! Minimal logger: warnings and errors go to `%APPDATA%\rsphotos\rsphotos.log`.
use std::{fs, io::Write, sync::Mutex};

struct FileLog(Mutex<fs::File>);

impl log::Log for FileLog {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, record: &log::Record) {
        if self.enabled(record.metadata())
            && let Ok(mut file) = self.0.lock()
        {
            let _ = writeln!(file, "{} {}: {}", record.level(), record.target(), record.args());
        }
    }
    fn flush(&self) {}
}

pub fn init() {
    let dir = crate::settings::data_dir();
    let _ = fs::create_dir_all(&dir);
    // One file per run keeps the log from growing without bound.
    if let Ok(file) = fs::File::create(dir.join("rsphotos.log"))
        && log::set_boxed_logger(Box::new(FileLog(Mutex::new(file)))).is_ok()
    {
        log::set_max_level(log::LevelFilter::Warn);
    }
}

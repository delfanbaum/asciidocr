//! Logging to standard error, with a way to hold warnings back to show them in the pager

use std::{
    io::{IsTerminal, stderr},
    sync::Mutex,
};

use log::{Level, LevelFilter, Log, Metadata, Record};
use simple_logger::SimpleLogger;

/// The warnings held back; `None` while they go straight to standard error
static HELD: Mutex<Option<Vec<String>>> = Mutex::new(None);

struct Logger(SimpleLogger);

impl Log for Logger {
    fn enabled(&self, metadata: &Metadata) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &Record) {
        if record.level() == Level::Warn
            && let Ok(mut held) = HELD.lock()
            && let Some(warnings) = held.as_mut()
        {
            warnings.push(record.args().to_string());
            return;
        }
        self.0.log(record)
    }

    fn flush(&self) {
        self.0.flush()
    }
}

/// Starts logging at this level
pub fn init(level: LevelFilter) {
    // `SimpleLogger::init` does these two, but it would install the logger unwrapped
    #[cfg(windows)]
    simple_logger::set_up_windows_color_terminal();
    colored::control::set_override(stderr().is_terminal());

    let logger = SimpleLogger::new().with_level(level).with_colors(true);
    log::set_max_level(level);
    log::set_boxed_logger(Box::new(Logger(logger))).expect("Unable to start logging");
}

/// Holds warnings back from now on
#[cfg(feature = "term")]
pub fn hold_warnings() {
    if let Ok(mut held) = HELD.lock() {
        *held = Some(vec![]);
    }
}

/// The warnings held back, which are no longer held
#[cfg(feature = "term")]
pub fn take_warnings() -> Vec<String> {
    HELD.lock()
        .ok()
        .and_then(|mut held| held.take())
        .unwrap_or_default()
}

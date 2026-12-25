// Copyright 2019-2023 Tauri Programme within The Commons Conservancy
// SPDX-License-Identifier: Apache-2.0
// SPDX-License-Identifier: MIT

use std::collections::HashMap;

use log::RecordBuilder;

use crate::{LogLevel, WEBVIEW_TARGET};

#[tauri::command]
pub fn log(
    level: LogLevel,
    message: String,
    location: Option<&str>,
    file: Option<&str>,
    line: Option<u32>,
    key_values: Option<HashMap<String, String>>,
) {
    let level = log::Level::from(level);

    let target = if let Some(location) = location {
        format!("{WEBVIEW_TARGET}::{location}")
    } else {
        WEBVIEW_TARGET.to_owned()
    };

    let key_values = key_values.unwrap_or_default();
    let mut kv = HashMap::new();
    for (k, v) in key_values.iter() {
        kv.insert(k.as_str(), v.as_str());
    }
    let log_record = || {
        log::logger().log(
            &RecordBuilder::new()
                .level(level)
                .target(&target)
                .file(file)
                .line(line)
                .key_values(&kv)
                .args(format_args!("{message}"))
                .build(),
        )
    };

    #[cfg(feature = "tracing")]
    {
        // Without a subscriber the event could only reach the logger through `tracing`'s
        // `log` feature, duplicating the record below, so the record alone is enough.
        let has_subscriber = tracing::dispatcher::get_default(|dispatch| {
            !dispatch.is::<tracing::subscriber::NoSubscriber>()
        });
        if has_subscriber {
            emit_trace(level, &message, location, file, line, &kv);
            // A `log` -> `tracing` bridge such as `tracing_log::LogTracer` would hand the record to
            // the same subscriber again; hiding the subscriber drops that copy but keeps other loggers.
            tracing::dispatcher::with_default(&tracing::Dispatch::none(), log_record);
            return;
        }
    }

    log_record();
}

// Target becomes default and location is added as a parameter
#[cfg(feature = "tracing")]
fn emit_trace(
    level: log::Level,
    message: &String,
    location: Option<&str>,
    file: Option<&str>,
    line: Option<u32>,
    kv: &HashMap<&str, &str>,
) {
    macro_rules! emit_event {
        ($level:expr) => {
            tracing::event!(
                target: WEBVIEW_TARGET,
                $level,
                message = %message,
                location = location,
                file,
                line,
                ?kv
            )
        };
    }
    match level {
        log::Level::Error => emit_event!(tracing::Level::ERROR),
        log::Level::Warn => emit_event!(tracing::Level::WARN),
        log::Level::Info => emit_event!(tracing::Level::INFO),
        log::Level::Debug => emit_event!(tracing::Level::DEBUG),
        log::Level::Trace => emit_event!(tracing::Level::TRACE),
    }
}

#[cfg(all(test, feature = "tracing"))]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use tracing::span::{Attributes, Id, Record};

    static LOGGED: AtomicUsize = AtomicUsize::new(0);

    /// Counts webview records and, like `tracing_log::LogTracer`, forwards them to the current subscriber.
    struct BridgingLogger;

    impl log::Log for BridgingLogger {
        fn enabled(&self, _: &log::Metadata) -> bool {
            true
        }
        fn log(&self, record: &log::Record) {
            if !record.target().starts_with(WEBVIEW_TARGET) {
                return;
            }
            LOGGED.fetch_add(1, SeqCst);
            if tracing::dispatcher::get_default(|d| !d.is::<tracing::subscriber::NoSubscriber>()) {
                tracing::info!(target: "bridge", "{}", record.args());
            }
        }
        fn flush(&self) {}
    }

    struct CountEvents(Arc<AtomicUsize>);

    impl tracing::Subscriber for CountEvents {
        fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
            true
        }
        fn new_span(&self, _: &Attributes<'_>) -> Id {
            Id::from_u64(1)
        }
        fn record(&self, _: &Id, _: &Record<'_>) {}
        fn record_follows_from(&self, _: &Id, _: &Id) {}
        fn event(&self, _: &tracing::Event<'_>) {
            self.0.fetch_add(1, SeqCst);
        }
        fn enter(&self, _: &Id) {}
        fn exit(&self, _: &Id) {}
    }

    fn log_hello() {
        log(LogLevel::Info, "hello".into(), None, None, None, None);
    }

    // One test, in this order: setting any subscriber turns off `tracing`'s `log` fallback for the process.
    #[test]
    fn webview_log_is_delivered_once() {
        log::set_logger(&BridgingLogger).unwrap();
        log::set_max_level(log::LevelFilter::Trace);

        // No subscriber: only the logger, through one path.
        log_hello();
        assert_eq!(LOGGED.swap(0, SeqCst), 1, "logger without subscriber");

        // Subscriber plus a bridging logger: one event, and the logger still sees the record.
        let events = Arc::new(AtomicUsize::new(0));
        tracing::subscriber::with_default(CountEvents(events.clone()), log_hello);
        assert_eq!(events.load(SeqCst), 1, "subscriber events");
        assert_eq!(LOGGED.load(SeqCst), 1, "logger with subscriber");
    }
}

//! Process-wide logging: console, Android logcat, rolling files in the app log dir, panic hook.
//!
//! The subscriber is installed first thing in `run()` so nothing logged during startup is lost
//! from the console/logcat. The file layer exists from the start too, but its writer stays a
//! no-op until `setup` knows the app log dir (Tauri paths need a built app) and calls
//! [`attach_log_directory`]. That avoids a `reload` layer, whose per-layer-filter interplay is
//! fragile, while keeping one immutable subscriber.
//!
//! Privacy: these files persist and leave the device via "Export logs", so info+ log fields
//! never carry note bodies, titles, search text, or credentials; ids and paths go through
//! `syllepsis_core::log_redaction::loggable`.

mod file_writer;
mod panic_hook;

pub use file_writer::{attach_log_directory, log_files_in};
pub use panic_hook::install_panic_hook;

use tracing::level_filters::LevelFilter;
use tracing_appender::rolling::Rotation;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{EnvFilter, Layer};

/// Operational knobs for every log sink.
#[derive(Clone, Debug)]
pub struct LoggingConfig {
    /// Level for our own crates in the log files (all builds).
    pub file_level: LevelFilter,
    /// Level for our own crates in logcat in release builds; logcat is world-readable to
    /// `adb`, and noisy logs cost battery, so release keeps it to problems.
    pub logcat_release_level: LevelFilter,
    /// Level for our own crates in logcat in debug builds.
    pub logcat_debug_level: LevelFilter,
    /// Console default for our own crates in release builds (`RUST_LOG` overrides).
    pub console_release_level: LevelFilter,
    /// Console default for our own crates in debug builds (`RUST_LOG` overrides).
    pub console_debug_level: LevelFilter,
    /// Level for third-party crates (tauri, reqwest, opendal, …) in the file and logcat sinks.
    pub third_party_level: LevelFilter,
    /// Log file rotation period. tracing-appender has no size-based rotation, so there is no
    /// per-file size bound: a runaway log loop can grow one day's file. Daily files with a
    /// file-count cap bound disk use well enough at info level, and the export reads at most
    /// `max_exported_log_bytes` regardless of file size.
    pub rotation: Rotation,
    /// Rotated files kept; older ones are deleted on rollover.
    pub max_log_files: usize,
    /// Log files are named `<prefix>.<date>.<suffix>`.
    pub file_name_prefix: &'static str,
    pub file_name_suffix: &'static str,
    /// Total log text "Export logs" copies (newest first). The zip is built in memory, so this
    /// bounds the export's memory use on low-RAM Android devices.
    pub max_exported_log_bytes: u64,
    /// Logcat tag (shows in `adb logcat -s <tag>`).
    pub logcat_tag: &'static str,
    /// Crates whose events are "ours" and get the per-sink levels above.
    pub application_targets: &'static [&'static str],
}

impl Default for LoggingConfig {
    fn default() -> Self {
        LoggingConfig {
            file_level: LevelFilter::INFO,
            logcat_release_level: LevelFilter::WARN,
            logcat_debug_level: LevelFilter::DEBUG,
            console_release_level: LevelFilter::WARN,
            console_debug_level: LevelFilter::INFO,
            third_party_level: LevelFilter::WARN,
            rotation: Rotation::DAILY,
            max_log_files: 7,
            file_name_prefix: "syllepsis",
            file_name_suffix: "log",
            max_exported_log_bytes: 16 * 1024 * 1024,
            logcat_tag: "syllepsis",
            application_targets: &["syllepsis_core", "syllepsis_tauri_lib"],
        }
    }
}

impl LoggingConfig {
    /// Our crates at `application_level`, everything else at `third_party_level`.
    fn targets_filter(&self, application_level: LevelFilter) -> Targets {
        self.application_targets.iter().fold(
            Targets::new().with_default(self.third_party_level),
            |targets, target| targets.with_target(*target, application_level),
        )
    }

    fn console_default_filter(&self) -> EnvFilter {
        let level = if cfg!(debug_assertions) {
            self.console_debug_level
        } else {
            self.console_release_level
        };
        // Console keeps its historical behavior: only our crates unless RUST_LOG says otherwise.
        let directives = self
            .application_targets
            .iter()
            .map(|target| format!("{target}={level}"))
            .collect::<Vec<_>>()
            .join(",");
        EnvFilter::new(directives)
    }

    #[cfg(target_os = "android")]
    fn logcat_level(&self) -> LevelFilter {
        if cfg!(debug_assertions) {
            self.logcat_debug_level
        } else {
            self.logcat_release_level
        }
    }
}

/// Install the global subscriber and the panic hook. Call once, before building the Tauri app;
/// a second call (tests, embedding) leaves the first subscriber in place.
pub fn init_logging(config: &LoggingConfig) {
    let console_filter =
        EnvFilter::try_from_default_env().unwrap_or_else(|_| config.console_default_filter());
    let console_layer = tracing_subscriber::fmt::layer()
        .with_target(true)
        .with_filter(console_filter);
    let file_layer = tracing_subscriber::fmt::layer()
        .with_ansi(false)
        .with_target(true)
        .with_writer(file_writer::DeferredLogFileWriter)
        .with_filter(config.targets_filter(config.file_level));

    let registry = tracing_subscriber::registry()
        .with(console_layer)
        .with(file_layer);

    // Release Android builds have no stdout consumer, so logcat is the only live sink there.
    // paranoid-android over tracing-android: maintained more recently (2024 vs 2022), and it
    // chunks messages to logd's ~4 KiB line limit instead of letting logd truncate them.
    #[cfg(target_os = "android")]
    let registry = registry.with(
        paranoid_android::layer(config.logcat_tag)
            .with_filter(config.targets_filter(config.logcat_level())),
    );

    // An already-installed subscriber (tests) is not an error worth surfacing.
    let _ = registry.try_init();
    install_panic_hook();
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::Level;

    #[test]
    fn logging_config_default_matches_documented_retention_and_levels() {
        let config = LoggingConfig::default();
        assert_eq!(config.file_level, LevelFilter::INFO);
        assert_eq!(config.logcat_release_level, LevelFilter::WARN);
        assert!(config.max_log_files > 0);
        assert!(!config.file_name_prefix.is_empty());
    }

    #[test]
    fn logging_config_targets_filter_separates_application_and_third_party_levels() {
        let config = LoggingConfig::default();
        let filter = config.targets_filter(LevelFilter::INFO);
        assert!(filter.would_enable("syllepsis_core::sync", &Level::INFO));
        assert!(filter.would_enable("syllepsis_tauri_lib", &Level::INFO));
        assert!(!filter.would_enable("syllepsis_core::sync", &Level::DEBUG));
        assert!(!filter.would_enable("reqwest::connect", &Level::INFO));
        assert!(filter.would_enable("reqwest::connect", &Level::WARN));
    }
}

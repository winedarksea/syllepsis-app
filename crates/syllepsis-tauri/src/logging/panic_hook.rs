//! Panic hook: record every panic in the log sinks, then run the previous hook.
//!
//! On Android release builds stderr goes nowhere, so without this a panic leaves no trace.

use std::any::Any;
use std::panic::PanicHookInfo;

use syllepsis_core::log_redaction::redact_note_slugs;

/// Replaces backtick-quoted spans in panic messages.
const REDACTED_PANIC_SPAN: &str = "`<redacted>`";
const UNKNOWN_PANIC_PAYLOAD: &str = "<non-string panic payload>";

/// Chain a logging hook in front of the current one (the default hook still prints to stderr
/// and honors `RUST_BACKTRACE`).
pub fn install_panic_hook() {
    let previous_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info: &PanicHookInfo<'_>| {
        let location = info
            .location()
            .map(|location| {
                format!(
                    "{}:{}:{}",
                    location.file(),
                    location.line(),
                    location.column()
                )
            })
            .unwrap_or_else(|| "unknown".to_string());
        let thread = std::thread::current();
        tracing::error!(
            thread = thread.name().unwrap_or("<unnamed>"),
            location = %location,
            message = %redact_panic_message(&panic_payload_text(info.payload())),
            "panic"
        );
        previous_hook(info);
    }));
}

fn panic_payload_text(payload: &(dyn Any + Send)) -> String {
    if let Some(text) = payload.downcast_ref::<&str>() {
        (*text).to_string()
    } else if let Some(text) = payload.downcast_ref::<String>() {
        text.clone()
    } else {
        UNKNOWN_PANIC_PAYLOAD.to_string()
    }
}

/// Std panics quote the offending data in backticks (string slicing quotes the string itself,
/// i.e. note text), and `unwrap` messages can embed ids/paths. Drop both before logging.
fn redact_panic_message(message: &str) -> String {
    // Odd-indexed segments of a split on '`' are the quoted ones; an unmatched opening backtick
    // leaves the tail odd-indexed, so it is treated as quoted too.
    let redacted: String = message
        .split('`')
        .enumerate()
        .map(|(index, segment)| {
            if index % 2 == 1 {
                REDACTED_PANIC_SPAN
            } else {
                segment
            }
        })
        .collect();
    redact_note_slugs(&redacted)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_panic_message_drops_backtick_quoted_note_text() {
        let message = "byte index 3 is not a char boundary; it is inside 'é' (bytes 2..4) of `my private diary`";
        let redacted = redact_panic_message(message);
        assert!(!redacted.contains("private diary"), "{redacted}");
        assert!(redacted.contains("byte index 3 is not a char boundary"));
        assert!(redacted.ends_with(REDACTED_PANIC_SPAN));
    }

    #[test]
    fn redact_panic_message_handles_unmatched_backtick_and_plain_messages() {
        assert_eq!(redact_panic_message("plain failure"), "plain failure");
        assert_eq!(
            redact_panic_message("oops `secret text"),
            format!("oops {REDACTED_PANIC_SPAN}")
        );
    }

    #[test]
    fn panic_payload_text_reads_str_and_string_payloads() {
        assert_eq!(panic_payload_text(&"static"), "static");
        assert_eq!(panic_payload_text(&"owned".to_string()), "owned");
        assert_eq!(panic_payload_text(&42_u8), UNKNOWN_PANIC_PAYLOAD);
    }
}

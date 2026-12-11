//! Per-device ONNX Runtime session options: thread count and the two allocator settings that set
//! a session's peak memory.
//!
//! Always compiled (pure data) so device policy can carry it on builds without the runtime. It is
//! device-local and deliberately not part of book config: book config syncs and feeds the
//! sidecar fingerprint, while these settings change only how fast and how large a run is, never
//! the vectors it produces.

use serde::{Deserialize, Serialize};

/// How a session is built. The default is ORT's own behaviour, so desktop sessions are unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-bindings", derive(ts_rs::TS), ts(export))]
pub struct OnnxSessionTuning {
    /// Intra-op thread pool size; `None` lets ORT use one thread per physical core. Fewer threads
    /// leave cores for the UI on a phone and lower the per-thread scratch memory.
    pub intra_op_threads: Option<usize>,
    /// ORT's CPU arena keeps the largest allocation it has seen, so one long pass holds that much
    /// memory until the session is dropped. Off frees each buffer after use at some speed cost.
    pub cpu_arena_enabled: bool,
    /// Memory-pattern planning pre-allocates one block sized for a shape; it helps repeated
    /// same-shape runs and costs memory when shapes vary (every note has its own length).
    pub memory_pattern_enabled: bool,
}

impl Default for OnnxSessionTuning {
    fn default() -> Self {
        OnnxSessionTuning {
            intra_op_threads: None,
            cpu_arena_enabled: true,
            memory_pattern_enabled: true,
        }
    }
}

impl OnnxSessionTuning {
    /// A short label for logs and the memory probe's report.
    pub fn label(&self) -> String {
        format!(
            "threads={} arena={} mem_pattern={}",
            self.intra_op_threads
                .map_or_else(|| "auto".to_string(), |threads| threads.to_string()),
            on_off(self.cpu_arena_enabled),
            on_off(self.memory_pattern_enabled)
        )
    }
}

fn on_off(enabled: bool) -> &'static str {
    if enabled {
        "on"
    } else {
        "off"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_tuning_is_ort_default_behaviour() {
        let tuning = OnnxSessionTuning::default();
        assert_eq!(tuning.intra_op_threads, None);
        assert!(tuning.cpu_arena_enabled);
        assert!(tuning.memory_pattern_enabled);
        assert_eq!(tuning.label(), "threads=auto arena=on mem_pattern=on");
    }
}

use std::collections::HashMap;
use std::time::Instant;

/// Per-block pipeline timer. Records latency at each stage.
/// Used by the dashboard's PipelineFlow and LatencyGrid components.
#[derive(Default)]
pub struct PipelineTimer {
    start:  Option<Instant>,
    stages: HashMap<&'static str, u64>, // stage name -> elapsed_ms at stage end
}

impl PipelineTimer {
    pub fn new() -> Self {
        Self {
            start:  Some(Instant::now()),
            stages: HashMap::new(),
        }
    }

    /// Record that a named stage just completed
    pub fn mark(&mut self, stage: &'static str) {
        if let Some(start) = self.start {
            self.stages.insert(stage, start.elapsed().as_millis() as u64);
        }
    }

    /// Total elapsed milliseconds
    pub fn total_ms(&self) -> u64 {
        self.start
            .map(|s| s.elapsed().as_millis() as u64)
            .unwrap_or(0)
    }

    /// Stage breakdown (for dashboard)
    pub fn stage_breakdown(&self) -> HashMap<String, u64> {
        self.stages
            .iter()
            .map(|(k, v)| (k.to_string(), *v))
            .collect()
    }
}

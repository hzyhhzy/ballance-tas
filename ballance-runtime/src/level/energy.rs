//! Ballance score, life and clock rules.

use serde::{Deserialize, Serialize};

/// Bindings to the game's clock, countdown settings and score. The elapsed time
/// and the deadline are also visible to initialization and pause/resume logic.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Countdown {
    pub elapsed: u32,
    pub deadline: u32,
    pub interval: u32,
    pub table: u32,
    pub points: u32,
}

pub fn deadline_reached(elapsed_ms: f32, deadline_ms: f32) -> bool {
    // A sample exactly on the half-second boundary is still on the old
    // count. The first strictly later clock sample consumes the point.
    elapsed_ms > deadline_ms
}

#[cfg(test)]
mod tests {
    use super::deadline_reached;

    #[test]
    fn exact_half_second_boundary_keeps_the_point() {
        let boundary = 102_000.0_f32;
        assert!(!deadline_reached(boundary, boundary));
        assert!(deadline_reached(boundary.next_up(), boundary));
    }
}

use crate::Result;
use ballance_host::{assets::parameter::Value, scene::parameters::ParameterView};

pub(crate) fn read_interval(parameters: &ParameterView<'_>, def: &Countdown) -> Result<f32> {
    parameters.read_with(def.interval, time)
}

fn time(value: &Value) -> Result<f32> {
    value.as_word().map(f32::from_bits)
}

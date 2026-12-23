//! Meeting countdown / schedule engine.
//!
//! Reconstructed from `cCronoCore` (42 members, 23 fields) and the CRONOWEB
//! consumer in `Public/index.html`. The web page polls
//! `http://HOST:1914/comandos/?comando=crono&token=2414` and expects:
//!
//! | key | meaning |
//! |-----|---------|
//! | `P` | 2 when the current assignment is a counsel part, otherwise 1 |
//! | `CS`| current assignment index (`-1` when idle) |
//! | `C` | countdown text, `MM:SS` |
//! | `H` | wall clock, `HH:MM` |
//! | `D` | offset vs. allotted time; green when prefixed with `-` |
//! | `I` | photo marker (empty when no photo) |
//! | `C1`/`C2` | foreground / background colours |
//!
//! The sign rule for `D` is inferred from `MiraColor()` in that page: a
//! leading `-` means there is still time left.

use std::time::Instant;

use chrono::Local;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Assignment {
    pub name: String,
    pub seconds: u32,
    #[serde(default)]
    pub consejo: bool,
}

impl Assignment {
    pub fn new(name: impl Into<String>, seconds: u32) -> Self {
        Self {
            name: name.into(),
            seconds,
            consejo: false,
        }
    }

    pub fn counsel(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            seconds: 60,
            consejo: true,
        }
    }
}

/// Compact view used by `/comandos/?comando=lista`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AssignmentView {
    pub name: String,
    /// Duration in `MM:SS`, matching the legacy key `C2`.
    #[serde(rename = "C2")]
    pub c2: String,
    pub seconds: u32,
    pub consejo: bool,
}

impl From<&Assignment> for AssignmentView {
    fn from(a: &Assignment) -> Self {
        Self {
            name: a.name.clone(),
            c2: format_mmss(a.seconds as i64),
            seconds: a.seconds,
            consejo: a.consejo,
        }
    }
}

/// Wire-compatible countdown snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CountdownSnapshot {
    #[serde(rename = "P")]
    pub p: i32,
    #[serde(rename = "CS")]
    pub cs: i32,
    #[serde(rename = "C")]
    pub c: String,
    #[serde(rename = "H")]
    pub h: String,
    #[serde(rename = "D")]
    pub d: String,
    #[serde(rename = "I")]
    pub i: String,
    #[serde(rename = "C1")]
    pub c1: String,
    #[serde(rename = "C2")]
    pub c2: String,
    /// Modern extras (ignored by the legacy page).
    pub running: bool,
    pub current_name: String,
    pub remaining_seconds: i64,
    pub progress: f64,
}

impl CountdownSnapshot {
    pub fn idle() -> Self {
        Self {
            p: 1,
            cs: -1,
            c: "--:--".into(),
            h: Local::now().format("%H:%M").to_string(),
            d: "-00:00".into(),
            i: String::new(),
            c1: "#FFFFFF".into(),
            c2: "#101014".into(),
            running: false,
            current_name: String::new(),
            remaining_seconds: 0,
            progress: 0.0,
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct CountdownEngine {
    assignments: Vec<Assignment>,
    /// Elapsed seconds for the current part.
    elapsed: f64,
    run_started: Option<Instant>,
    index: usize,
}

impl CountdownEngine {
    pub fn load(&mut self, assignments: Vec<Assignment>) {
        self.assignments = assignments;
        self.index = 0;
        self.elapsed = 0.0;
        self.run_started = None;
    }

    /// Update names/durations without resetting the current part or its time.
    pub fn update_assignments(&mut self, assignments: Vec<Assignment>) {
        let index = if assignments.is_empty() {
            0
        } else {
            self.index.min(assignments.len() - 1)
        };
        self.assignments = assignments;
        self.index = index;
    }

    pub fn assignments(&self) -> &[Assignment] {
        &self.assignments
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn is_running(&self) -> bool {
        self.run_started.is_some()
    }

    pub fn start(&mut self) {
        if self.run_started.is_none() && !self.assignments.is_empty() {
            self.run_started = Some(Instant::now());
        }
    }

    pub fn stop(&mut self) {
        if let Some(started) = self.run_started.take() {
            self.elapsed += started.elapsed().as_secs_f64();
        }
    }

    pub fn reset(&mut self) {
        self.index = 0;
        self.elapsed = 0.0;
        self.run_started = None;
    }

    /// Seconds elapsed in the current part.
    pub fn part_elapsed(&self) -> f64 {
        self.elapsed
            + self
                .run_started
                .map(|started| started.elapsed().as_secs_f64())
                .unwrap_or(0.0)
    }

    pub fn current(&self) -> Option<&Assignment> {
        self.assignments.get(self.index)
    }

    /// Move to the next part, stopping and resetting its timer.
    pub fn next(&mut self) {
        self.stop();
        if self.index + 1 < self.assignments.len() {
            self.index += 1;
            self.elapsed = 0.0;
        }
    }

    /// Move to the previous part, stopping and resetting its timer.
    pub fn prev(&mut self) {
        self.stop();
        if self.index > 0 {
            self.index -= 1;
            self.elapsed = 0.0;
        }
    }

    pub fn set_index(&mut self, index: usize) {
        self.stop();
        if index < self.assignments.len() {
            self.index = index;
            self.elapsed = 0.0;
        }
    }

    /// Seconds elapsed in the current part (alias kept for the UI/api).
    pub fn assignment_elapsed(&self) -> f64 {
        self.part_elapsed()
    }

    /// Remaining seconds; negative once the part is over time.
    pub fn remaining_seconds(&self) -> i64 {
        match self.current() {
            Some(assignment) => (assignment.seconds as f64 - self.part_elapsed()).ceil() as i64,
            None => 0,
        }
    }

    pub fn progress(&self) -> f64 {
        match self.current() {
            Some(assignment) if assignment.seconds > 0 => {
                (self.part_elapsed() / assignment.seconds as f64).clamp(0.0, 1.0)
            }
            _ => 0.0,
        }
    }

    pub fn views(&self) -> Vec<AssignmentView> {
        self.assignments.iter().map(AssignmentView::from).collect()
    }

    pub fn snapshot(&self, c1: &str, c2: &str) -> CountdownSnapshot {
        let current = self.current();
        let remaining = self.remaining_seconds();
        let over = remaining < 0;
        let abs = remaining.unsigned_abs() as i64;
        let offset = if over {
            format!("+{}", format_mmss(abs))
        } else {
            format!("-{}", format_mmss(abs))
        };
        CountdownSnapshot {
            p: if current
                .map(|assignment| assignment.consejo)
                .unwrap_or(false)
            {
                2
            } else {
                1
            },
            cs: current.map(|_| self.index as i32).unwrap_or(-1),
            c: if current.is_some() {
                format_mmss(remaining)
            } else {
                "--:--".into()
            },
            h: Local::now().format("%H:%M").to_string(),
            d: offset,
            i: String::new(),
            c1: c1.to_string(),
            c2: c2.to_string(),
            running: self.is_running(),
            current_name: current
                .map(|assignment| assignment.name.clone())
                .unwrap_or_default(),
            remaining_seconds: remaining,
            progress: self.progress(),
        }
    }
}

pub fn format_mmss(total: i64) -> String {
    let sign = if total < 0 { "-" } else { "" };
    let total = total.abs();
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        format!("{sign}{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{sign}{minutes:02}:{seconds:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine() -> CountdownEngine {
        let mut e = CountdownEngine::default();
        e.load(vec![
            Assignment::new("Palabras de introduccion", 300),
            Assignment::counsel("Consejo"),
            Assignment::new("Discurso", 600),
        ]);
        e
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_mmss(0), "00:00");
        assert_eq!(format_mmss(65), "01:05");
        assert_eq!(format_mmss(3725), "1:02:05");
        assert_eq!(format_mmss(-90), "-01:30");
    }

    #[test]
    fn snapshot_matches_legacy_shape() {
        let e = engine();
        let snap = e.snapshot("#fff", "#000");
        assert_eq!(snap.cs, 0);
        assert_eq!(snap.p, 1);
        assert_eq!(snap.c, "05:00");
        assert_eq!(snap.d, "-05:00");
    }

    #[test]
    fn snapshot_uses_legacy_keys_and_camel_case_extras() {
        let e = engine();
        let json = serde_json::to_value(e.snapshot("#fff", "#000")).unwrap();
        assert_eq!(json["C"], "05:00");
        assert_eq!(json["CS"], 0);
        assert_eq!(json["currentName"], "Palabras de introduccion");
        assert_eq!(json["remainingSeconds"], 300);
    }

    #[test]
    fn snapshot_reports_running_after_start() {
        let mut e = engine();
        e.start();
        let snap = e.snapshot("#fff", "#000");
        assert!(snap.running);
        assert_eq!(snap.c, "05:00");
    }

    #[test]
    fn next_resets_the_part_timer() {
        let mut e = engine();
        e.start();
        std::thread::sleep(std::time::Duration::from_millis(20));
        e.next();
        assert_eq!(e.index(), 1);
        assert!(!e.is_running());
        assert_eq!(e.remaining_seconds(), 60);
        assert!(e.part_elapsed() < 0.2);
        assert_eq!(e.views().len(), 3);
        assert_eq!(e.views()[1].c2, "01:00");
    }

    #[test]
    fn stop_then_next_moves_to_the_following_part() {
        let mut e = engine();
        e.start();
        std::thread::sleep(std::time::Duration::from_millis(20));
        e.stop();
        e.next();
        assert_eq!(e.index(), 1);
        assert_eq!(e.remaining_seconds(), 60);
        assert!(!e.is_running());
    }
}

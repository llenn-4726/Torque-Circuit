//! Ghost laps and race replays: car poses sampled 20 times a second.
//! A ghost is one lap of one car, saved next to the profile for the lap
//! records; a recording is the whole race, kept in memory for the replay.
//! JSON shapes shared with the C# port.
//! Port twin: ../csharp/Replay.cs.

use crate::ai::wrap_angle;
use macroquad::math::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Seconds between two samples.
pub const SAMPLE_EVERY: f32 = 0.05;
/// Ghost file format.
pub const GHOST_VERSION: u32 = 1;
/// A recording stops growing after this long (seconds): 20 minutes.
pub const MAX_RECORDING: f32 = 1200.0;

/// One lap of one car.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Ghost {
    pub version: u32,
    pub car: usize,
    pub paint: usize,
    /// lap time (s)
    pub lap: f32,
    /// [x, z, heading, steer] every SAMPLE_EVERY seconds from the line
    pub samples: Vec<[f32; 4]>,
    /// lap time when each track segment was first reached (-1: not reached)
    pub splits: Vec<f32>,
}

/// Linear blend of two samples, the heading the short way round.
fn blend(a: &[f32; 4], b: &[f32; 4], u: f32) -> [f32; 4] {
    [a[0] + (b[0] - a[0]) * u, a[1] + (b[1] - a[1]) * u, a[2] + wrap_angle(b[2] - a[2]) * u, a[3] + (b[3] - a[3]) * u]
}

impl Ghost {
    /// Position, heading and steer `t` seconds into the lap; None once the lap is over.
    pub fn pose_at(&self, t: f32) -> Option<(Vec2, f32, f32)> {
        if self.samples.is_empty() || t < 0.0 || t > self.lap {
            return None;
        }
        let f = t / SAMPLE_EVERY;
        let k = (f as usize).min(self.samples.len() - 1);
        let next = (k + 1).min(self.samples.len() - 1);
        let s = blend(&self.samples[k], &self.samples[next], (f - k as f32).clamp(0.0, 1.0));
        Some((vec2(s[0], s[1]), s[2], s[3]))
    }

    /// Lap time when the ghost was at segment `index` plus `t` of the next one.
    pub fn time_at(&self, index: usize, t: f32) -> Option<f32> {
        let n = self.splits.len();
        if n == 0 {
            return None;
        }
        let a = *self.splits.get(index % n)?;
        let b = self.splits[(index + 1) % n];
        if a < 0.0 {
            return None;
        }
        // the segment after the last one is the line again: the end of the lap
        let b = if (index + 1) % n == 0 || b < a { self.lap } else { b };
        Some(a + (b - a) * t.clamp(0.0, 1.0))
    }

    pub fn path(key: &str) -> Option<PathBuf> {
        crate::profile::Profile::ghost_dir().map(|d| d.join(format!("{key}.json")))
    }

    pub fn load(key: &str) -> Option<Ghost> {
        let text = std::fs::read_to_string(Ghost::path(key)?).ok()?;
        let g: Ghost = serde_json::from_str(&text).ok()?;
        (g.version == GHOST_VERSION && !g.samples.is_empty() && g.lap > 0.0).then_some(g)
    }

    /// Writes the ghost (write then rename, like the profile).
    pub fn save(&self, key: &str) -> Result<(), String> {
        let path = Ghost::path(key).ok_or("aucun dossier de données")?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        // short numbers: the file stays small (about 30 kB a minute)
        let mut g = self.clone();
        for s in &mut g.samples {
            for v in s.iter_mut() {
                *v = (*v * 1000.0).round() / 1000.0;
            }
        }
        let text = serde_json::to_string(&g).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
    }
}

/// Records the lap in progress of one car.
#[derive(Clone, Debug, Default)]
pub struct LapRecorder {
    pub samples: Vec<[f32; 4]>,
    pub splits: Vec<f32>,
    timer: f32,
}

impl LapRecorder {
    pub fn start(&mut self, segments: usize) {
        self.samples.clear();
        self.splits = vec![-1.0; segments];
        self.timer = 0.0;
    }

    /// `t`: time into the lap; `index`: the car's segment.
    pub fn push(&mut self, t: f32, index: usize, pos: Vec2, heading: f32, steer: f32) {
        if self.splits.is_empty() {
            return;
        }
        if let Some(s) = self.splits.get_mut(index) {
            if *s < 0.0 {
                *s = t;
            }
        }
        while self.timer <= t && (self.timer as f64) < MAX_RECORDING as f64 {
            self.samples.push([pos.x, pos.y, heading, steer]);
            self.timer += SAMPLE_EVERY;
        }
    }

    pub fn finish(&self, car: usize, paint: usize, lap: f32) -> Ghost {
        Ghost { version: GHOST_VERSION, car, paint, lap, samples: self.samples.clone(), splits: self.splits.clone() }
    }
}

/// One car in one sample of a recording.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    pub pos: Vec2,
    pub heading: f32,
    pub steer: f32,
    pub roll: f32,
    pub pitch: f32,
    pub speed: f32,
    pub braking: bool,
}

/// The whole race: every car, every SAMPLE_EVERY seconds of the race clock.
#[derive(Clone, Debug, Default)]
pub struct Recording {
    /// race clock of the first sample
    pub start: f32,
    pub frames: Vec<Vec<Frame>>,
}

impl Recording {
    pub fn duration(&self) -> f32 {
        self.frames.len().saturating_sub(1) as f32 * SAMPLE_EVERY
    }

    /// Clock time `t` after the start: car `car`'s frame, blended.
    pub fn frame_at(&self, t: f32, car: usize) -> Option<Frame> {
        if self.frames.is_empty() {
            return None;
        }
        let f = (t / SAMPLE_EVERY).max(0.0);
        let k = (f as usize).min(self.frames.len() - 1);
        let next = (k + 1).min(self.frames.len() - 1);
        let (a, b) = (self.frames[k].get(car)?, self.frames[next].get(car)?);
        let u = (f - k as f32).clamp(0.0, 1.0);
        Some(Frame {
            pos: a.pos + (b.pos - a.pos) * u,
            heading: a.heading + wrap_angle(b.heading - a.heading) * u,
            steer: a.steer + (b.steer - a.steer) * u,
            roll: a.roll + (b.roll - a.roll) * u,
            pitch: a.pitch + (b.pitch - a.pitch) * u,
            speed: a.speed + (b.speed - a.speed) * u,
            braking: if u < 0.5 { a.braking } else { b.braking },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ghosts_play_back_and_time_the_lap() {
        // a car along x at 20 m/s for 3 s, on a 30-segment "track"
        let mut rec = LapRecorder::default();
        rec.start(30);
        let mut t = 0.0;
        while t <= 3.0 {
            rec.push(t, (t * 10.0) as usize % 30, vec2(t * 20.0, 0.0), 0.0, 0.0);
            t += 1.0 / 60.0;
        }
        let g = rec.finish(1, 4, 3.0);
        assert!((60..=61).contains(&g.samples.len()), "{}", g.samples.len());
        let (p, _, _) = g.pose_at(1.025).unwrap();
        assert!((p.x - 20.5).abs() < 0.4, "{p:?}");
        assert!(g.pose_at(3.5).is_none());
        // the live gap: the ghost reached segment 15 after 1.5 s
        let at = g.time_at(15, 0.5).unwrap();
        assert!((at - 1.55).abs() < 0.03, "{at}");
        // the JSON shape both ports read
        let text = serde_json::to_string(&g).unwrap();
        assert!(text.starts_with(r#"{"version":1,"car":1,"paint":4,"lap":3.0,"samples":[[0.0,0.0,0.0,0.0],"#), "{text}");
        let back: Ghost = serde_json::from_str(&text).unwrap();
        assert_eq!(back, g);
    }
}

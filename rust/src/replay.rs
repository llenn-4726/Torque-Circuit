//! Ghost laps and race replays: car poses sampled 20 times a second.
//! A ghost is one lap of one car, saved next to the profile for the lap
//! records; a recording is the whole race, kept in memory for the replay and
//! saved on demand as a replay file (`replays/*.tcreplay`, JSON), which can be
//! exported to the Downloads folder and imported back.

use crate::ai::wrap_angle;
use crate::cars::Livery;
use crate::track::Layout;
use macroquad::math::{vec2, Vec2};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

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
    fn replay_files_round_trip_and_import() {
        let dir = std::env::temp_dir().join(format!("tc-replay-test-{}", std::process::id()));
        let (lib, dl) = (dir.join("lib"), dir.join("dl"));
        let _ = std::fs::remove_dir_all(&dir);
        let frame = |t: f32| Frame { pos: vec2(t * 10.0, 1.0), heading: 0.1, steer: -0.2, roll: 0.01, pitch: 0.0, speed: 25.0, braking: t > 1.0 };
        let rec = Recording { start: -4.0, frames: (0..40).map(|k| vec![frame(k as f32 * SAMPLE_EVERY), frame(1.0)]).collect() };
        let file = ReplayFile {
            version: REPLAY_VERSION,
            title: "Col Enneigé · Course".into(),
            date: 1_797_516_309,
            map: 4,
            player: Some(0),
            cars: vec![ReplayCar { name: "Moi".into(), car: 3, livery: Livery { design: 4, ..Default::default() }, ..Default::default() }, ReplayCar { name: "IA".into(), ..Default::default() }],
            start: rec.start,
            frames: ReplayFile::from_recording(&rec),
            ..Default::default()
        };
        let name = file.file_name("Col Enneigé");
        assert_eq!(name, "2026-12-17_14-05-09_col-enneige.tcreplay");
        let path = file.save_in(&lib, &name).unwrap();
        let back = ReplayFile::load(&path).unwrap();
        assert_eq!(back, file);
        let played = back.recording();
        assert_eq!(played.frames.len(), 40);
        assert!(played.frame_at(1.5, 0).unwrap().braking);
        assert_eq!(list_replays(&lib).len(), 1);
        // exported to "Downloads", then imported back into an empty library only once
        file.save_in(&dl, &name).unwrap();
        std::fs::write(dl.join(format!("cassé.{REPLAY_EXT}")), "{").unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(import_from(&dl, &lib), Ok(1));
        assert_eq!(import_from(&dl, &lib), Ok(0));
        assert!(ReplayFile::parse(r#"{"version":9}"#).is_err());
        assert!(ReplayFile::parse(r#"{"version":1,"cars":[{}],"frames":[[]]}"#).is_err());
        assert_eq!(parse_user_dirs("# x\nXDG_DOWNLOAD_DIR=\"$HOME/Téléchargements\"\n", Path::new("/h")), Some(PathBuf::from("/h/Téléchargements")));
        assert_eq!(short_date(0).len(), "01/01/1970 00:00".len());
        let _ = std::fs::remove_dir_all(&dir);
    }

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
        // the JSON shape of a ghost file
        let text = serde_json::to_string(&g).unwrap();
        assert!(text.starts_with(r#"{"version":1,"car":1,"paint":4,"lap":3.0,"samples":[[0.0,0.0,0.0,0.0],"#), "{text}");
        let back: Ghost = serde_json::from_str(&text).unwrap();
        assert_eq!(back, g);
    }
}

/// Replay file format.
pub const REPLAY_VERSION: u32 = 1;
/// Extension of replay files.
pub const REPLAY_EXT: &str = "tcreplay";

/// One car of a saved replay.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ReplayCar {
    pub name: String,
    pub car: usize,
    pub paint: usize,
    pub livery: Livery,
    /// race time at the line (None: did not finish)
    pub finish: Option<f32>,
}

/// A whole race as a file: the circuit, the cars, and every car's pose
/// 20 times a second, as `[x, z, heading, steer, roll, pitch, speed, braking]`.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ReplayFile {
    pub version: u32,
    /// shown in the list, e.g. "Col Enneigé · Course · 1re place"
    pub title: String,
    /// seconds since 1970
    pub date: u64,
    pub map: usize,
    pub layout: Layout,
    pub weather: usize,
    pub laps: usize,
    /// the car the replay follows first (the player's)
    pub player: Option<usize>,
    pub cars: Vec<ReplayCar>,
    /// race clock of the first sample
    pub start: f32,
    pub frames: Vec<Vec<[f32; 8]>>,
}

/// Rounds to `digits` decimals, so the file stays small.
fn round(v: f32, scale: f32) -> f32 {
    (v * scale).round() / scale
}

impl ReplayFile {
    pub fn from_recording(rec: &Recording) -> Vec<Vec<[f32; 8]>> {
        rec.frames
            .iter()
            .map(|cars| {
                cars.iter()
                    .map(|f| {
                        [round(f.pos.x, 100.0), round(f.pos.y, 100.0), round(f.heading, 1000.0), round(f.steer, 1000.0), round(f.roll, 1000.0), round(f.pitch, 1000.0), round(f.speed, 100.0), if f.braking { 1.0 } else { 0.0 }]
                    })
                    .collect()
            })
            .collect()
    }

    pub fn recording(&self) -> Recording {
        let frames = self
            .frames
            .iter()
            .map(|cars| cars.iter().map(|v| Frame { pos: vec2(v[0], v[1]), heading: v[2], steer: v[3], roll: v[4], pitch: v[5], speed: v[6], braking: v[7] > 0.5 }).collect())
            .collect();
        Recording { start: self.start, frames }
    }

    pub fn duration(&self) -> f32 {
        self.frames.len().saturating_sub(1) as f32 * SAMPLE_EVERY
    }

    /// Checks a file read from disk: right version, every frame with every car.
    pub fn parse(text: &str) -> Result<ReplayFile, String> {
        let f: ReplayFile = serde_json::from_str(text).map_err(|e| format!("fichier illisible ({e})"))?;
        if f.version != REPLAY_VERSION {
            return Err(format!("version {} non prise en charge", f.version));
        }
        if f.cars.is_empty() || f.frames.is_empty() || f.frames.iter().any(|fr| fr.len() != f.cars.len()) {
            return Err("replay vide ou incomplet".into());
        }
        if f.frames.iter().flatten().flatten().any(|v| !v.is_finite()) {
            return Err("valeurs invalides".into());
        }
        Ok(f)
    }

    /// The library of saved replays, next to the profile.
    pub fn dir() -> Option<PathBuf> {
        crate::profile::Profile::path().and_then(|p| p.parent().map(|d| d.join("replays")))
    }

    /// A file name from the date and the circuit: `2026-12-17_14-05-09_col-enneige.tcreplay`.
    pub fn file_name(&self, circuit: &str) -> String {
        let slug: String = circuit
            .chars()
            .map(|c| match c {
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'à' | 'â' => 'a',
                'î' | 'ï' => 'i',
                'ô' => 'o',
                'û' | 'ù' => 'u',
                'ç' => 'c',
                c if c.is_ascii_alphanumeric() => c.to_ascii_lowercase(),
                _ => '-',
            })
            .collect();
        let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
        format!("{}_{slug}.{REPLAY_EXT}", stamp(self.date))
    }

    /// Writes the file into `dir` (write then rename); returns its path.
    pub fn save_in(&self, dir: &Path, name: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        let path = dir.join(name);
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        let tmp = path.with_extension("tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
        Ok(path)
    }

    pub fn load(path: &Path) -> Result<ReplayFile, String> {
        ReplayFile::parse(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)
    }
}

/// One entry of the replay list.
#[derive(Clone, Debug)]
pub struct ReplayEntry {
    pub path: PathBuf,
    pub title: String,
    pub date: u64,
    pub duration: f32,
}

/// The `.tcreplay` files of a folder, newest first; unreadable files are skipped.
pub fn list_replays(dir: &Path) -> Vec<ReplayEntry> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut list: Vec<ReplayEntry> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == REPLAY_EXT))
        .filter_map(|path| ReplayFile::load(&path).ok().map(|f| ReplayEntry { path, title: f.title.clone(), date: f.date, duration: f.duration() }))
        .collect();
    list.sort_by(|a, b| b.date.cmp(&a.date).then(a.path.cmp(&b.path)));
    list
}

/// The user's Downloads folder: XDG_DOWNLOAD_DIR (its localised name, e.g.
/// "Téléchargements"), else ~/Downloads; on Windows %USERPROFILE%\Downloads.
pub fn downloads_dir() -> Option<PathBuf> {
    if cfg!(windows) {
        return std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("Downloads"));
    }
    let home = PathBuf::from(std::env::var_os("HOME")?);
    if let Some(d) = std::env::var_os("XDG_DOWNLOAD_DIR") {
        return Some(PathBuf::from(d));
    }
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"));
    if let Ok(text) = std::fs::read_to_string(config.join("user-dirs.dirs")) {
        if let Some(d) = parse_user_dirs(&text, &home) {
            return Some(d);
        }
    }
    Some(home.join("Downloads"))
}

/// The download folder from the text of `user-dirs.dirs`.
fn parse_user_dirs(text: &str, home: &Path) -> Option<PathBuf> {
    let line = text.lines().map(str::trim).find(|l| l.starts_with("XDG_DOWNLOAD_DIR="))?;
    let value = line.trim_start_matches("XDG_DOWNLOAD_DIR=").trim_matches('"');
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(value),
    };
    // "$HOME/" alone means no download folder: use the default
    (path != home).then_some(path)
}

/// Copies the replays of `from` that the library does not have yet; returns how many.
pub fn import_from(from: &Path, library: &Path) -> Result<usize, String> {
    let have: Vec<String> = list_replays(library).iter().filter_map(|e| e.path.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    let mut count = 0;
    for e in list_replays(from) {
        let Some(name) = e.path.file_name().map(|n| n.to_string_lossy().into_owned()) else { continue };
        if have.contains(&name) {
            continue;
        }
        std::fs::create_dir_all(library).map_err(|e| e.to_string())?;
        std::fs::copy(&e.path, library.join(&name)).map_err(|e| e.to_string())?;
        count += 1;
    }
    Ok(count)
}

/// "2026-12-17_14-05-09" (UTC) from seconds since 1970.
pub fn stamp(secs: u64) -> String {
    let (y, mo, d) = civil(secs / 86_400);
    let t = secs % 86_400;
    format!("{y:04}-{mo:02}-{d:02}_{:02}-{:02}-{:02}", t / 3600, t / 60 % 60, t % 60)
}

/// "17/12/2026 15:05" in local time, for the list.
pub fn short_date(secs: u64) -> String {
    use chrono::TimeZone;
    match chrono::Local.timestamp_opt(secs as i64, 0) {
        chrono::LocalResult::Single(t) | chrono::LocalResult::Ambiguous(t, _) => t.format("%d/%m/%Y %H:%M").to_string(),
        chrono::LocalResult::None => stamp(secs),
    }
}

/// Year, month, day of a day count since 1970-01-01 (Howard Hinnant's algorithm).
fn civil(days: u64) -> (i64, u32, u32) {
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d)
}

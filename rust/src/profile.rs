//! The player's save: money, garage (upgrades bought and fitted, paint),
//! settings and lap records. JSON file shared with the C# port.
//! Port twin: ../csharp/Profile.cs.

use crate::cars::{Handling, Levels, PART_COUNT};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const START_MONEY: u32 = 1500;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct CarSave {
    /// highest level bought, per part (0..=3)
    pub levels: Levels,
    /// level fitted, per part (0..=levels[i])
    pub equipped: Levels,
    pub color: usize,
}

impl Default for CarSave {
    fn default() -> Self {
        CarSave { levels: [0; PART_COUNT], equipped: [0; PART_COUNT], color: 0 }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub master_volume: f32,
    pub engine_volume: f32,
    pub effects_volume: f32,
    /// 0 = low, 1 = medium, 2 = high
    pub quality: usize,
    pub fullscreen: bool,
    pub show_fps: bool,
    /// 0..1, how sharp the steering stays at speed
    pub steer_sensitivity: f32,
    /// 0..1, counter-steer help when the rear slides
    pub assist: f32,
    /// gamepad stick dead zone
    pub deadzone: f32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            master_volume: 0.8,
            engine_volume: 0.7,
            effects_volume: 0.8,
            quality: 2,
            fullscreen: false,
            show_fps: false,
            steer_sensitivity: 0.5,
            assist: 0.75,
            deadzone: 0.12,
        }
    }
}

impl Settings {
    pub fn handling(&self) -> Handling {
        Handling { steer_sensitivity: self.steer_sensitivity, assist: self.assist }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Profile {
    pub version: u32,
    pub name: String,
    pub money: u32,
    /// car chosen in the garage
    pub car: usize,
    pub garage: Vec<CarSave>,
    pub settings: Settings,
    /// best lap per "map-car", in seconds
    pub records: BTreeMap<String, f32>,
    /// last address typed to join an online game
    pub last_host: String,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            version: 1,
            name: "Pilote".into(),
            money: START_MONEY,
            car: 0,
            garage: crate::cars::specs().iter().map(|s| CarSave { color: s.default_paint, ..Default::default() }).collect(),
            settings: Settings::default(),
            records: BTreeMap::new(),
            last_host: "127.0.0.1".into(),
        }
    }
}

impl Profile {
    pub fn path() -> Option<PathBuf> {
        if cfg!(windows) {
            std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("torque-circuit").join("profile.json"))
        } else {
            std::env::var_os("XDG_DATA_HOME")
                .map(PathBuf::from)
                .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
                .map(|d| d.join("torque-circuit").join("profile.json"))
        }
    }

    /// Loads the save, or a fresh profile when there is none (or it is broken).
    pub fn load() -> Profile {
        let mut p: Profile = Profile::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        p.sanitize();
        p
    }

    pub fn save(&self) {
        let Some(path) = Profile::path() else { return };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(self) {
            // write then rename, so a crash never leaves half a file
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, path);
            }
        }
    }

    /// Repairs values a hand-edited or older file may get wrong.
    fn sanitize(&mut self) {
        self.garage.resize_with(3, CarSave::default);
        for c in &mut self.garage {
            for i in 0..PART_COUNT {
                c.levels[i] = c.levels[i].min(crate::cars::MAX_LEVEL);
                c.equipped[i] = c.equipped[i].min(c.levels[i]);
            }
            c.color %= crate::cars::PAINTS.len();
        }
        self.car = self.car.min(2);
        let s = &mut self.settings;
        s.quality = s.quality.min(2);
        for v in [&mut s.master_volume, &mut s.engine_volume, &mut s.effects_volume, &mut s.steer_sensitivity, &mut s.assist] {
            *v = v.clamp(0.0, 1.0);
        }
        s.deadzone = s.deadzone.clamp(0.0, 0.5);
        self.name = clean_name(&self.name);
    }

    pub fn record_key(map: usize, car: usize) -> String {
        format!("{map}-{car}")
    }

    pub fn record(&self, map: usize, car: usize) -> Option<f32> {
        self.records.get(&Profile::record_key(map, car)).copied()
    }

    /// Stores a lap time; true when it beats the old record.
    pub fn offer_record(&mut self, map: usize, car: usize, time: f32) -> bool {
        let key = Profile::record_key(map, car);
        if self.records.get(&key).is_none_or(|&b| time < b) {
            self.records.insert(key, time);
            true
        } else {
            false
        }
    }
}

/// Player names: printable, at most 16 characters, never empty.
pub fn clean_name(name: &str) -> String {
    let s: String = name.chars().filter(|c| !c.is_control()).take(16).collect();
    let s = s.trim().to_string();
    if s.is_empty() { "Pilote".into() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_round_trips_and_repairs() {
        let mut p = Profile::default();
        p.money = 4321;
        p.garage[1].levels = [3, 2, 1, 0, 0];
        p.garage[1].equipped = [3, 1, 1, 0, 0];
        p.offer_record(2, 1, 61.5);
        let text = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&text).unwrap();
        assert_eq!(back.money, 4321);
        assert_eq!(back.garage[1].equipped, [3, 1, 1, 0, 0]);
        assert_eq!(back.record(2, 1), Some(61.5));

        // broken values are fixed, missing fields get their defaults
        let mut odd: Profile = serde_json::from_str(r#"{"money": 10, "garage": [{"levels": [9,0,0,0,0], "equipped": [9,1,0,0,0]}], "name": "  "}"#).unwrap();
        odd.sanitize();
        assert_eq!(odd.garage.len(), 3);
        assert_eq!(odd.garage[0].levels[0], 3);
        assert_eq!(odd.garage[0].equipped, [3, 0, 0, 0, 0]);
        assert_eq!(odd.name, "Pilote");
        assert_eq!(odd.settings.quality, 2);
    }
}

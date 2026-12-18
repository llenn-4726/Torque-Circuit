//! The player's save: money, garage (upgrades bought, loadouts, paint),
//! settings, lap records and leaderboards. JSON file.
//! Older files are migrated on load (see `migrate`).

use crate::cars::{Handling, Levels, Livery, CAR_COUNT, PART_COUNT, TUNES};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const START_MONEY: u32 = 2000;
/// 1: first release. 2: loadouts, records by layout, car and parts, leaderboards.
pub const PROFILE_VERSION: u32 = 2;
/// Scores kept per leaderboard.
pub const LEADERBOARD_SIZE: usize = 10;
/// Loadouts per car.
pub const LOADOUTS: usize = 3;

/// A saved setup of a car: which levels are fitted, and the chassis preparation.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Loadout {
    pub name: String,
    pub equipped: Levels,
    /// index in `TUNES`
    pub tune: usize,
}

impl Default for Loadout {
    fn default() -> Self {
        Loadout { name: TUNES[0].into(), equipped: [0; PART_COUNT], tune: 0 }
    }
}

/// The three loadouts of a new car: neutral, road, dirt.
pub fn default_loadouts(equipped: Levels) -> Vec<Loadout> {
    ["Polyvalent", "Route", "Terre"].iter().enumerate().map(|(k, n)| Loadout { name: (*n).into(), equipped, tune: k }).collect()
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct CarSave {
    /// highest level bought, per part (0..=3)
    pub levels: Levels,
    /// level fitted, per part (0..=levels[i]): the active loadout's, kept in step
    pub equipped: Levels,
    pub color: usize,
    /// secondary paint, design, rims, headlights
    pub livery: Livery,
    /// missing in a version 1 save: made from `equipped` by sanitize
    #[serde(default = "Vec::new")]
    pub loadouts: Vec<Loadout>,
    /// index of the loadout in use
    pub active: usize,
    /// engine swaps bought (bit k: `cars::ENGINES[k]`); the car's own is always there
    #[serde(default)]
    pub engines: u8,
}

impl Default for CarSave {
    fn default() -> Self {
        CarSave { levels: [0; PART_COUNT], equipped: [0; PART_COUNT], color: 0, livery: Livery::default(), loadouts: default_loadouts([0; PART_COUNT]), active: 0, engines: 0 }
    }
}

impl CarSave {
    pub fn tune(&self) -> usize {
        self.loadouts.get(self.active).map_or(0, |l| l.tune)
    }

    /// Fits `equipped` in the active loadout.
    pub fn set_equipped(&mut self, equipped: Levels) {
        self.equipped = equipped;
        if let Some(l) = self.loadouts.get_mut(self.active) {
            l.equipped = equipped;
        }
    }

    /// Switches to loadout `k`.
    pub fn select(&mut self, k: usize) {
        self.active = k.min(self.loadouts.len().saturating_sub(1));
        if let Some(l) = self.loadouts.get(self.active) {
            self.equipped = l.equipped;
        }
    }
}

/// One line of a leaderboard.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Score {
    pub name: String,
    pub car: usize,
    pub levels: Levels,
    pub tune: usize,
    /// finishing position (1 in a time trial)
    pub position: usize,
    /// race time (s); the session time in a time trial
    pub total: f32,
    /// best lap (s)
    pub best: f32,
    /// seconds since 1970
    pub date: u64,
}

/// The best drift score on an open road and its direction.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct DriftRecord {
    pub score: u32,
    pub car: usize,
    /// seconds since 1970
    pub date: u64,
}

/// The best results of one circuit layout and race configuration.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Board {
    /// what the configuration is, for the screen ("Course · 3 tours · Normal · 5 IA")
    pub label: String,
    /// ranked by best lap instead of position and time
    pub by_lap: bool,
    pub scores: Vec<Score>,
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
    /// window size when not in fullscreen: index in `RESOLUTIONS`
    pub resolution: usize,
    /// camera field of view at rest (degrees)
    pub fov: f32,
    /// 0 = short, 1 = medium, 2 = far: fog and how far scenery is drawn
    pub view_distance: usize,
    /// 0..1, gamepad steering response (0.5 = linear)
    pub pad_sensitivity: f32,
    /// keyboard: action id -> key names (see `input::ACTIONS`)
    pub keys: BTreeMap<String, Vec<String>>,
    /// gamepad: action id -> button names (see `input::PAD_BUTTONS`)
    pub pad_buttons: BTreeMap<String, Vec<String>>,
    /// a steering wheel (or any pad) read on raw axes instead of the stick and triggers
    pub wheel: bool,
    /// axis indices (see `input::AXES`) of the wheel and the pedals
    pub wheel_axis: usize,
    pub throttle_axis: usize,
    pub brake_axis: usize,
    /// pedals that read +1 at rest and -1 pressed
    pub pedals_inverted: bool,
    /// share of the wheel's travel that gives full lock (0.2..1)
    pub wheel_range: f32,
    /// vibration / force feedback strength (0..1)
    pub rumble: f32,
    /// the race camera last chosen (`race::CAMERA_NAMES`)
    pub camera: usize,
    /// the player changes gear with the shift keys
    pub manual_gearbox: bool,
}

/// Window sizes offered in the settings.
pub const RESOLUTIONS: [(i32, i32); 6] = [(1280, 720), (1366, 768), (1600, 900), (1920, 1080), (2560, 1440), (3840, 2160)];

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
            resolution: 2,
            fov: 55.0,
            view_distance: 2,
            pad_sensitivity: 0.5,
            keys: crate::input::default_keys(),
            pad_buttons: crate::input::default_buttons(),
            wheel: false,
            wheel_axis: 0,
            throttle_axis: 5,
            brake_axis: 4,
            pedals_inverted: false,
            wheel_range: 0.5,
            rumble: 0.7,
            camera: 0,
            manual_gearbox: false,
        }
    }
}

impl Settings {
    pub fn handling(&self) -> Handling {
        Handling { steer_sensitivity: self.steer_sensitivity, assist: self.assist, manual: self.manual_gearbox }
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
    /// best lap per "track-car-levels-tune" (see `record_key`), in seconds
    pub records: BTreeMap<String, f32>,
    /// best results per "track|configuration"
    pub leaderboards: BTreeMap<String, Board>,
    /// best drift score per open road and direction (`drift_key`)
    pub drift: BTreeMap<String, DriftRecord>,
    /// last address typed to join an online game
    pub last_host: String,
    /// set when the file on disk could not be read: saving would destroy it
    #[serde(skip)]
    pub no_save: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            version: PROFILE_VERSION,
            name: "Pilote".into(),
            money: START_MONEY,
            car: 0,
            garage: crate::cars::specs().iter().map(|s| CarSave { color: s.default_paint, ..Default::default() }).collect(),
            settings: Settings::default(),
            records: BTreeMap::new(),
            leaderboards: BTreeMap::new(),
            drift: BTreeMap::new(),
            last_host: "127.0.0.1".into(),
            no_save: false,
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

    /// Reads the save without repairing or moving anything (window settings at start-up).
    pub fn peek() -> Profile {
        let mut p: Profile = Profile::path().and_then(|path| std::fs::read_to_string(path).ok()).and_then(|text| parse(&text).ok()).unwrap_or_default();
        p.sanitize();
        p
    }

    /// Loads the save. A broken file is never dropped in silence: it is kept
    /// next to the save, the backup is restored if there is one, and the
    /// returned message tells the player what happened.
    pub fn load() -> (Profile, Option<String>) {
        match Profile::path() {
            Some(path) => Profile::load_from(&path),
            None => (Profile::default(), None),
        }
    }

    pub fn load_from(path: &Path) -> (Profile, Option<String>) {
        let backup = backup_path(path);
        let (mut p, warning) = match std::fs::read_to_string(path) {
            Ok(text) => match parse(&text) {
                Ok(p) => (p, None),
                Err(_) => {
                    // keep the broken file for the player, then try the backup
                    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                    // never over an older broken file
                    let mut kept = path.with_extension(format!("json.corrupt-{stamp}"));
                    let mut k = 1;
                    while kept.exists() {
                        kept = path.with_extension(format!("json.corrupt-{stamp}-{k}"));
                        k += 1;
                    }
                    if std::fs::rename(path, &kept).is_err() {
                        let mut p = Profile::default();
                        p.no_save = true;
                        p.sanitize();
                        return (p, Some(format!("Profil endommagé et impossible à mettre de côté ({}). La partie ne sera pas enregistrée.", path.display())));
                    }
                    let shown = kept.display();
                    match read_profile(&backup) {
                        Some(b) => (b, Some(format!("Profil endommagé : la sauvegarde précédente a été restaurée. Le fichier endommagé est gardé ici : {shown}"))),
                        None => (Profile::default(), Some(format!("Profil illisible et aucune sauvegarde valide : un nouveau profil a été créé. L'ancien fichier est gardé ici : {shown}"))),
                    }
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => match read_profile(&backup) {
                Some(b) => (b, Some("Profil introuvable : la sauvegarde précédente a été restaurée.".to_string())),
                None => (Profile::default(), None),
            },
            Err(e) => {
                // the file is there but cannot be read: never write over it
                let mut p = Profile::default();
                p.no_save = true;
                p.sanitize();
                return (p, Some(format!("Impossible de lire le profil ({e}). La partie ne sera pas enregistrée.")));
            }
        };
        p.sanitize();
        if warning.is_some() {
            let _ = p.save_to(path);
        }
        (p, warning)
    }

    pub fn save(&self) -> Result<(), String> {
        match Profile::path() {
            Some(path) => self.save_to(&path),
            None => Err("aucun dossier de données".into()),
        }
    }

    /// Writes the save; the previous version becomes the backup (`profile.json.bak`).
    pub fn save_to(&self, path: &Path) -> Result<(), String> {
        if self.no_save {
            return Err("le profil n'a pas pu être lu au démarrage".into());
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        if path.exists() {
            std::fs::copy(path, backup_path(path)).map_err(|e| format!("sauvegarde de secours : {e}"))?;
        }
        // write then rename, so a crash never leaves half a file
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Repairs values a hand-edited or older file may get wrong.
    fn sanitize(&mut self) {
        self.version = PROFILE_VERSION;
        let specs = crate::cars::all_specs();
        while self.garage.len() < CAR_COUNT {
            // a car added since the save was written: its own paint
            self.garage.push(CarSave { color: specs[self.garage.len()].default_paint, ..Default::default() });
        }
        self.garage.truncate(CAR_COUNT);
        for c in &mut self.garage {
            c.livery = c.livery.sanitized();
            // an engine swap not bought falls back to the car's own
            if c.livery.engine > 0 && c.engines & (1 << c.livery.engine) == 0 {
                c.livery.engine = 0;
            }
            for i in 0..PART_COUNT {
                c.levels[i] = c.levels[i].min(crate::cars::MAX_LEVEL);
                c.equipped[i] = c.equipped[i].min(c.levels[i]);
            }
            c.color %= crate::cars::PAINTS.len();
            if c.loadouts.is_empty() {
                c.loadouts = default_loadouts(c.equipped);
            }
            c.loadouts.truncate(LOADOUTS);
            while c.loadouts.len() < LOADOUTS {
                let k = c.loadouts.len();
                c.loadouts.push(default_loadouts(c.equipped).swap_remove(k));
            }
            for l in &mut c.loadouts {
                for i in 0..PART_COUNT {
                    l.equipped[i] = l.equipped[i].min(c.levels[i]);
                }
                l.tune = l.tune.min(TUNES.len() - 1);
                l.name = clean_name(&l.name);
            }
            c.active = c.active.min(LOADOUTS - 1);
            c.equipped = c.loadouts[c.active].equipped;
        }
        self.records.retain(|_, t| t.is_finite() && *t > 0.0);
        for b in self.leaderboards.values_mut() {
            b.scores.retain(|s| s.total.is_finite() && s.best.is_finite());
            b.scores.truncate(LEADERBOARD_SIZE);
            for sc in &mut b.scores {
                sc.car = sc.car.min(CAR_COUNT - 1);
                sc.tune = sc.tune.min(TUNES.len() - 1);
            }
        }
        self.car = self.car.min(CAR_COUNT - 1);
        let s = &mut self.settings;
        s.quality = s.quality.min(2);
        for v in [&mut s.master_volume, &mut s.engine_volume, &mut s.effects_volume, &mut s.steer_sensitivity, &mut s.assist] {
            *v = v.clamp(0.0, 1.0);
        }
        s.deadzone = s.deadzone.clamp(0.0, 0.5);
        s.resolution = s.resolution.min(RESOLUTIONS.len() - 1);
        s.fov = if s.fov.is_finite() { s.fov.clamp(45.0, 90.0) } else { 55.0 };
        s.view_distance = s.view_distance.min(2);
        s.pad_sensitivity = if s.pad_sensitivity.is_finite() { s.pad_sensitivity.clamp(0.0, 1.0) } else { 0.5 };
        crate::input::sanitize_keys(&mut s.keys);
        crate::input::sanitize_buttons(&mut s.pad_buttons);
        let axes = crate::input::AXES.len();
        s.wheel_axis = s.wheel_axis.min(axes - 1);
        s.throttle_axis = s.throttle_axis.min(axes - 1);
        s.brake_axis = s.brake_axis.min(axes - 1);
        s.wheel_range = if s.wheel_range.is_finite() { s.wheel_range.clamp(0.2, 1.0) } else { 0.5 };
        s.rumble = if s.rumble.is_finite() { s.rumble.clamp(0.0, 1.0) } else { 0.7 };
        s.camera = s.camera.min(crate::race::CAMERA_NAMES.len() - 1);
        self.name = clean_name(&self.name);
    }

    /// Key of a lap record: circuit layout (`track::track_key`), car, fitted levels and preparation.
    pub fn record_key(track: &str, car: usize, levels: &Levels, tune: usize) -> String {
        let l: String = levels.iter().map(|v| char::from(b'0' + (*v).min(9) as u8)).collect();
        format!("{track}-{car}-{l}-{tune}")
    }

    /// What an engine swap or a wing adds to a record key (nothing for the car's own).
    pub fn parts_key(livery: &Livery) -> String {
        if livery.engine == 0 && livery.wing <= 1 { String::new() } else { format!("-p{}{}", livery.engine, livery.wing) }
    }

    pub fn record(&self, key: &str) -> Option<f32> {
        self.records.get(key).copied()
    }

    /// Stores a lap time; true when it beats the old record.
    pub fn offer_record(&mut self, key: &str, time: f32) -> bool {
        if self.records.get(key).is_none_or(|&b| time < b) {
            self.records.insert(key.to_string(), time);
            true
        } else {
            false
        }
    }

    /// The best lap on a circuit layout with a car, whatever the parts.
    pub fn best_record(&self, track: &str, car: usize) -> Option<f32> {
        let prefix = format!("{track}-{car}-");
        self.records.iter().filter(|(k, _)| k.starts_with(&prefix)).map(|(_, t)| *t).fold(None, |a, t| Some(a.map_or(t, |b: f32| b.min(t))))
    }

    /// Key of a drift record: the road and its layout (`track::track_key`).
    pub fn drift_key(track: &str) -> String {
        format!("drift-{track}")
    }

    /// Stores a drift score; true when it beats the old record.
    pub fn offer_drift(&mut self, key: &str, record: DriftRecord) -> bool {
        if self.drift.get(key).is_none_or(|r| record.score > r.score) {
            self.drift.insert(key.to_string(), record);
            true
        } else {
            false
        }
    }

    /// Puts a result in its leaderboard; returns its rank (1 = best) if it made the list.
    pub fn offer_score(&mut self, key: &str, label: &str, by_lap: bool, score: Score) -> Option<usize> {
        let board = self.leaderboards.entry(key.to_string()).or_default();
        board.label = label.to_string();
        board.by_lap = by_lap;
        board.scores.push(score.clone());
        board.scores.sort_by(|a, b| {
            if by_lap {
                a.best.total_cmp(&b.best)
            } else {
                a.position.cmp(&b.position).then(a.total.total_cmp(&b.total))
            }
        });
        board.scores.truncate(LEADERBOARD_SIZE);
        board.scores.iter().position(|s| *s == score).map(|k| k + 1)
    }

    /// Folder of the ghost laps, next to the save.
    pub fn ghost_dir() -> Option<PathBuf> {
        Profile::path().and_then(|p| p.parent().map(|d| d.join("ghosts")))
    }
}

/// Reads a save of any version: older files are migrated first.
fn parse(text: &str) -> Result<Profile, serde_json::Error> {
    let mut v: Value = serde_json::from_str(text)?;
    migrate(&mut v);
    serde_json::from_value(v)
}

/// Brings an older save up to `PROFILE_VERSION`, in place:
/// - 1 to 2: lap records were "map-car"; they keep their time under
///   "map-car-?????-?" (parts unknown), shown in the leaderboards only.
///   Loadouts are made from the fitted parts by `sanitize`.
pub fn migrate(v: &mut Value) {
    let Some(obj) = v.as_object_mut() else { return };
    let version = obj.get("version").and_then(|x| x.as_u64()).unwrap_or(1);
    if version < 2 {
        if let Some(Value::Object(records)) = obj.get_mut("records") {
            let old: Vec<(String, Value)> = std::mem::take(records).into_iter().collect();
            for (k, t) in old {
                let parts: Vec<&str> = k.split('-').collect();
                let key = if parts.len() == 2 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())) { format!("{k}-?????-?") } else { k };
                records.insert(key, t);
            }
        }
    }
    obj.insert("version".into(), Value::from(PROFILE_VERSION));
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn read_profile(path: &Path) -> Option<Profile> {
    std::fs::read_to_string(path).ok().and_then(|t| parse(&t).ok())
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
        p.garage[4].livery = Livery { paint2: 3, design: 4, rims: 3, rim_color: 4, lights: 2, number: 27, wing: 3, engine: 2, interior: 3, ..Livery::default() };
        p.garage[4].engines = 1 << 2;
        let key = Profile::record_key("2", 1, &[3, 1, 1, 0, 0], 2);
        assert_eq!(key, "2-1-31100-2");
        p.offer_record(&key, 61.5);
        let text = serde_json::to_string(&p).unwrap();
        let back: Profile = serde_json::from_str(&text).unwrap();
        assert_eq!(back.money, 4321);
        assert_eq!(back.garage[1].equipped, [3, 1, 1, 0, 0]);
        assert_eq!(back.garage[4].livery, p.garage[4].livery);
        assert_eq!(back.record(&key), Some(61.5));
        assert_eq!(back.best_record("2", 1), Some(61.5));

        // broken values are fixed, missing fields get their defaults
        let mut odd: Profile = serde_json::from_str(r#"{"money": 10, "garage": [{"levels": [9,0,0,0,0], "equipped": [9,1,0,0,0], "livery": {"design": 99, "lights": 7}}], "name": "  "}"#).unwrap();
        odd.sanitize();
        assert_eq!(odd.garage.len(), CAR_COUNT);
        assert_eq!(odd.garage[0].levels[0], 3);
        assert_eq!(odd.garage[0].equipped, [3, 0, 0, 0, 0]);
        assert_eq!((odd.garage[0].livery.design, odd.garage[0].livery.lights, odd.garage[0].livery.rims), (crate::cars::DESIGNS.len() - 1, crate::cars::LIGHTS.len() - 1, 0));
        // cars added since the save keep their own paint
        assert_eq!(odd.garage[5].color, crate::cars::all_specs()[5].default_paint);
        assert_eq!(odd.name, "Pilote");
        assert_eq!(odd.settings.quality, 2);
    }

    /// A version 1 save: records and garage come through, loadouts are made.
    #[test]
    fn old_profiles_are_migrated() {
        let v1 = r#"{"version":1,"money":900,"garage":[{"levels":[2,0,0,0,0],"equipped":[1,0,0,0,0],"color":3}],"records":{"0-1":42.5,"2-0":70.25}}"#;
        let mut p = parse(v1).unwrap();
        p.sanitize();
        assert_eq!(p.version, PROFILE_VERSION);
        assert_eq!(p.money, 900);
        assert_eq!(p.record("0-1-?????-?"), Some(42.5));
        assert_eq!(p.best_record("2", 0), Some(70.25));
        assert_eq!(p.garage[0].loadouts.len(), LOADOUTS);
        assert_eq!(p.garage[0].loadouts[0].equipped, [1, 0, 0, 0, 0]);
        assert_eq!(p.garage[0].loadouts.iter().map(|l| l.tune).collect::<Vec<_>>(), [0, 1, 2]);
        // a loadout may never hold a level that was not bought
        p.garage[0].loadouts[2].equipped = [3, 3, 0, 0, 0];
        p.sanitize();
        assert_eq!(p.garage[0].loadouts[2].equipped, [2, 0, 0, 0, 0]);
        // leaderboards: sorted, capped
        for k in 0..12 {
            let sc = Score { name: format!("P{k}"), position: 1 + k % 3, total: 100.0 - k as f32, best: 30.0 + k as f32, ..Default::default() };
            p.offer_score("0|course", "Course", false, sc);
        }
        let b = &p.leaderboards["0|course"];
        assert_eq!(b.scores.len(), LEADERBOARD_SIZE);
        assert!(b.scores.windows(2).all(|w| (w[0].position, w[0].total) <= (w[1].position, w[1].total)));
        assert_eq!(b.scores[0].name, "P9");
    }

    /// A broken save is kept aside, the backup comes back, and the player is told.
    #[test]
    fn broken_profile_is_kept_and_backup_restored() {
        let dir = std::env::temp_dir().join(format!("torque-profile-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let path = dir.join("profile.json");
        let mut p = Profile::default();
        p.money = 1111;
        p.save_to(&path).unwrap();
        p.money = 2222;
        p.save_to(&path).unwrap(); // the 1111 version becomes the backup
        std::fs::write(&path, "{ not json").unwrap();
        let (back, warning) = Profile::load_from(&path);
        assert_eq!(back.money, 1111);
        assert!(warning.unwrap().contains("restaurée"));
        let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("corrupt")).collect();
        assert_eq!(kept.len(), 1);
        assert_eq!(std::fs::read_to_string(kept[0].path()).unwrap(), "{ not json");
        // the restored profile is on disk again, and loads without a warning
        let (again, warning) = Profile::load_from(&path);
        assert_eq!((again.money, warning), (1111, None));
        // no backup either: a fresh profile, still with a warning
        std::fs::write(&path, "42").unwrap();
        std::fs::write(dir.join("profile.json.bak"), "nope").unwrap();
        let (fresh, warning) = Profile::load_from(&path);
        assert_eq!(fresh.money, START_MONEY);
        assert!(warning.unwrap().contains("nouveau profil"));
        // both broken files are still there
        let kept = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok()).filter(|e| e.file_name().to_string_lossy().contains("corrupt")).count();
        assert_eq!(kept, 2);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

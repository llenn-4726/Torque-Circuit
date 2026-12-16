//! The player's save: money, garage (upgrades bought and fitted, paint),
//! settings and lap records. JSON file shared with the C# port.
//! Port twin: ../csharp/Profile.cs.

use crate::cars::{Handling, Levels, PART_COUNT};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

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
    /// set when the file on disk could not be read: saving would destroy it
    #[serde(skip)]
    pub no_save: bool,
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
        let mut p: Profile = Profile::path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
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
            Ok(text) => match serde_json::from_str::<Profile>(&text) {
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
        s.resolution = s.resolution.min(RESOLUTIONS.len() - 1);
        s.fov = if s.fov.is_finite() { s.fov.clamp(45.0, 90.0) } else { 55.0 };
        s.view_distance = s.view_distance.min(2);
        s.pad_sensitivity = if s.pad_sensitivity.is_finite() { s.pad_sensitivity.clamp(0.0, 1.0) } else { 0.5 };
        crate::input::sanitize_keys(&mut s.keys);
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

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

fn read_profile(path: &Path) -> Option<Profile> {
    std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok())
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

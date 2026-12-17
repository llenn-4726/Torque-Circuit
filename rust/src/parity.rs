//! The rules both ports must share, printed as canonical lines.
//! `cargo test --release parity_report -- --ignored --nocapture` prints them;
//! the C# port prints the same lines with `--parity`, and ../parity.sh diffs
//! the two. See ../PARITY.md. Port twin: ParityReport in ../csharp/SelfTest.cs.

#[cfg(test)]
mod tests {
    use crate::ai::{lap_time, tests::lap_with, BRAKE_PLAN, CORNER_MARGIN, LOOSE_DOUBT, STYLES};
    use crate::app::{AI_NAMES, AI_STYLES, CHAMP_BONUS, CHAMP_POINTS, DIFFICULTIES, DURATIONS};
    use crate::cars::{build_params, build_tuned, measure, specs, Handling, MAX_LEVEL, PAINTS, PART_COUNT, PART_PRICES, TUNES};
    use crate::maps::maps;
    use crate::net::{NetOptions, DISCOVERY_PORT, HELLO_TIMEOUT, MAX_ONE_WAY, MAX_PLAYERS, PING_EVERY, PORT, SEND_EVERY, SILENT_AFTER, TIMEOUT, VERSION};
    use crate::physics::{CarParams, Surface};
    use crate::input::{default_buttons, default_keys, ACTIONS, AXES, KEYS, MAX_BUTTONS, MAX_KEYS, PAD_BUTTONS};
    use crate::profile::{Profile, Settings, LEADERBOARD_SIZE, LOADOUTS, PROFILE_VERSION, RESOLUTIONS, START_MONEY};
    use crate::race::{race_prize, sample_remote, tests::circle_snaps, RaceOptions, Weather, COUNTDOWN, INTERP_DELAY, LINE_WIDTH, MAX_EXTRAPOLATION, PHYSICS_DT, PRIZES, ROLLING_BACK, ROLLING_SPEED, SECTORS, WEATHERS};
    use crate::referee::{GRID_SLACK, MAX_STRIKES, SLACK, SPEED_MARGIN};
    use crate::replay::{GHOST_VERSION, MAX_RECORDING, SAMPLE_EVERY};
    use crate::track::{generate_props, track_key, Layout, Track, CHECKPOINTS, WIDTH_FACTORS};
    use crate::world::{grid_slot, RAIL_GAP};

    fn f(v: f32) -> String {
        format!("{v:.4}")
    }

    fn params(p: &CarParams) -> String {
        [
            p.mass, p.inertia, p.cg_front, p.cg_rear, p.cg_height, p.mu_front, p.mu_rear, p.power, p.max_drive, p.reverse_drive, p.brake_force,
            p.brake_front, p.transfer_grip, p.drag, p.rolling, p.drive_front, p.max_steer, p.steer_falloff, p.steer_rate, p.max_lock,
            p.counter_steer_assist, p.offroad, p.engine_brake,
        ]
        .iter()
        .map(|&v| f(v))
        .collect::<Vec<_>>()
        .join(" ")
    }

    fn surface(s: &Surface) -> String {
        format!("{} {} {}", f(s.grip), f(s.rolling), f(s.loose))
    }

    /// Exact lines: they must be the same in both ports.
    fn lines() -> Vec<String> {
        let mut out = vec![
            format!("net version={VERSION} port={PORT} max_players={MAX_PLAYERS}"),
            format!("race countdown={} physics_dt={} checkpoints={CHECKPOINTS} rail_gap={}", f(COUNTDOWN), f(PHYSICS_DT), f(RAIL_GAP)),
            format!("profile start_money={START_MONEY}"),
            format!("prizes {}", PRIZES.map(|p| p.to_string()).join(" ")),
            format!("ai brake_plan={} corner_margin={} loose_doubt={}", f(BRAKE_PLAN), f(CORNER_MARGIN), f(LOOSE_DOUBT)),
            format!("referee speed_margin={} slack={} grid_slack={} max_strikes={MAX_STRIKES}", f(SPEED_MARGIN), f(SLACK), f(GRID_SLACK)),
        ];
        out.push(format!(
            "net ping_every={} timeout={} hello_timeout={} send_every={} max_one_way={} interp_delay={} max_extrapolation={}",
            f(PING_EVERY), f(TIMEOUT), f(HELLO_TIMEOUT), f(SEND_EVERY), f(MAX_ONE_WAY), f(INTERP_DELAY), f(MAX_EXTRAPOLATION)
        ));
        let snaps = circle_snaps();
        for t in [-0.1f32, 0.0125, 0.1, 0.2375, 0.449, 0.6, 1.0] {
            let (p, h) = sample_remote(&snaps, t);
            out.push(format!("interp t={t} at {:.3} {:.3} heading={:.3}", p.x, p.y, h));
        }
        let mut jumpy = snaps.clone();
        jumpy[5].pos.x += 200.0;
        let (p, h) = sample_remote(&jumpy, 0.23);
        out.push(format!("interp jump at {:.3} {:.3} heading={:.3}", p.x, p.y, h));
        let st = Settings::default();
        out.push(format!(
            "settings quality={} resolution={} fov={} view_distance={} pad_sensitivity={} deadzone={} steer={} assist={}",
            st.quality, st.resolution, f(st.fov), st.view_distance, f(st.pad_sensitivity), f(st.deadzone), f(st.steer_sensitivity), f(st.assist)
        ));
        out.push(format!(
            "settings wheel={} wheel_axis={} throttle_axis={} brake_axis={} pedals_inverted={} wheel_range={} rumble={}",
            st.wheel, st.wheel_axis, st.throttle_axis, st.brake_axis, st.pedals_inverted, f(st.wheel_range), f(st.rumble)
        ));
        out.push(format!("axes {}", AXES.iter().map(|a| a.0.replace(' ', "_")).collect::<Vec<_>>().join(" ")));
        // version 1.3: modes, layouts, weather, personalities, tunes, saves, LAN
        out.push(format!("net discovery_port={DISCOVERY_PORT} silent_after={}", f(SILENT_AFTER)));
        out.push(format!("net options default {}", serde_json::to_string(&NetOptions::default()).unwrap()));
        out.push(format!("profile version={PROFILE_VERSION} leaderboard={LEADERBOARD_SIZE} loadouts={LOADOUTS}"));
        out.push(format!("record key {}", Profile::record_key(&track_key(2, Layout { reverse: true, width: 1, alt: true }), 1, &[3, 1, 0, 2, 1], 2)));
        out.push(format!("replay sample_every={} ghost_version={GHOST_VERSION} max_recording={}", f(SAMPLE_EVERY), f(MAX_RECORDING)));
        out.push(format!("race rolling_speed={} rolling_back={} sectors={SECTORS} line_width={}", f(ROLLING_SPEED), f(ROLLING_BACK), f(LINE_WIDTH)));
        let o = RaceOptions::default();
        out.push(format!("race options default layout={} weather={} rolling={} collisions={} minutes={} markers={} abs={} tc={} ghost={}", track_key(0, o.layout), o.weather, o.rolling, o.collisions, o.minutes, o.markers, o.abs, o.tc, o.ghost));
        out.push(format!("weathers {}", WEATHERS.join(" ")));
        out.push(format!("widths {}", WIDTH_FACTORS.map(f).join(" ")));
        out.push(format!("durations {}", DURATIONS.iter().map(|(l, m)| format!("{l}/{m}")).collect::<Vec<_>>().join(" ")));
        out.push(format!("championship points {} bonus {}", CHAMP_POINTS.map(|p| p.to_string()).join(" "), CHAMP_BONUS.map(|p| p.to_string()).join(" ")));
        out.push(format!("ai drivers {}", AI_NAMES.iter().zip(AI_STYLES).map(|(n, s)| format!("{n}={s}")).collect::<Vec<_>>().join(" ")));
        for (name, st) in STYLES {
            out.push(format!("style {name} corner={} brake={} reach={} gap={} defend={}", f(st.corner), f(st.brake), f(st.reach), f(st.gap), st.defend));
        }
        for code in ["", "r", "a", "n", "w", "ra", "rna", "raw"] {
            let l = Layout::from_code(code);
            out.push(format!("layout '{code}' -> '{}' {}", l.code(), l.label()));
        }
        for kind in 0..WEATHERS.len() {
            let rain: Vec<String> = [0.0f32, 30.0, 60.0, 120.0, 200.0, 300.0].iter().map(|&t| format!("{:.3}", Weather::rain_at(kind, t))).collect();
            let mut w = Weather::new(kind);
            let mut at = Vec::new();
            for step in 1..=3000 {
                w.update(step as f32 * 0.1, 0.1);
                if step % 600 == 0 {
                    at.push(format!("{:.3}/{:.3}/{:.3}", w.wet, w.line_dry, w.rubber));
                }
            }
            let grip = [(true, false), (false, false), (true, true), (false, true)].map(|(line, loose)| format!("{:.3}", w.grip(line, loose)));
            out.push(format!("weather {kind} rain {} wet/line/rubber {} grip {} off {:.3}", rain.join(" "), at.join(" "), grip.join(" "), w.off_grip()));
        }
        out.push(format!("resolutions {}", RESOLUTIONS.map(|(w, h)| format!("{w}x{h}")).join(" ")));
        for (id, label) in ACTIONS {
            out.push(format!("action {id} {label} keys={} buttons={}", default_keys()[id].join(","), default_buttons()[id].join(",")));
        }
        out.push(format!("keys max={MAX_KEYS} {}", KEYS.iter().map(|k| format!("{}={}", k.0, k.1)).collect::<Vec<_>>().join(" ")));
        out.push(format!("buttons max={MAX_BUTTONS} {}", PAD_BUTTONS.iter().map(|k| format!("{}={}", k.0, k.1)).collect::<Vec<_>>().join(" ")));
        for (name, skill, level, factor) in DIFFICULTIES {
            out.push(format!("difficulty {name} skill={} level={level} prize={}", f(skill), f(factor)));
            for laps in [1, 3, 5, 10] {
                let won: Vec<String> = (1..=6).map(|pos| race_prize(pos, factor, laps).to_string()).collect();
                out.push(format!("prize {name} laps={laps} {}", won.join(" ")));
            }
        }
        for laps in [1, 3, 5, 10] {
            let won: Vec<String> = (1..=6).map(|pos| race_prize(pos, 1.0, laps).to_string()).collect();
            out.push(format!("prize online laps={laps} {}", won.join(" ")));
        }
        for (p, prices) in PART_PRICES.iter().enumerate() {
            out.push(format!("part {p} prices {}", prices.map(|v| v.to_string()).join(" ")));
        }
        for (k, (r, g, b)) in PAINTS.iter().enumerate() {
            out.push(format!("paint {k} {r} {g} {b}"));
        }
        for (ci, spec) in specs().iter().enumerate() {
            out.push(format!("car {ci} {} default_paint={} base {}", spec.name, spec.default_paint, params(&spec.base)));
            for part in 0..PART_COUNT {
                for level in 1..=MAX_LEVEL {
                    let mut levels = [0; PART_COUNT];
                    levels[part] = level;
                    out.push(format!("car {ci} part {part} level {level} {}", params(&build_params(spec, &levels, Handling::default()))));
                }
            }
            for tune in 0..TUNES.len() {
                out.push(format!("car {ci} tune {tune} {}", params(&build_tuned(spec, &[2; PART_COUNT], tune, Handling::default()))));
            }
            let tuned = Handling { steer_sensitivity: 0.9, assist: 0.2 };
            out.push(format!("car {ci} handling 0.9/0.2 {}", params(&build_params(spec, &[0; PART_COUNT], tuned))));
            for level in [0, MAX_LEVEL] {
                let s = measure(&build_params(spec, &[level; PART_COUNT], Handling::default()));
                out.push(format!("stats car {ci} level {level} top={:.2} 0-100={:.2} 100-0={:.2} grip={:.2}", s.top_speed_kmh, s.zero_to_100, s.braking_100_m, s.grip_g));
            }
        }
        for (mi, m) in maps().iter().enumerate() {
            let s = &m.shape;
            let h: Vec<String> = s.harmonics.iter().map(|(a, fr, ph)| format!("{} {} {}", f(*a), f(*fr), f(*ph))).collect();
            out.push(format!("map {mi} {} width={} barriers={} night={} road {} off {}", m.name, f(m.width), m.barriers, m.night, surface(&m.road), surface(&m.off_road)));
            out.push(format!("map {mi} shape base={} harmonics {} stretch={}", f(s.base), h.join(" "), f(s.stretch_x)));
            let track = Track::new(&m.shape, m.width);
            out.push(format!("map {mi} length={:.0} checkpoints {}", track.length, (0..CHECKPOINTS).map(|c| track.checkpoint_index(c).to_string()).collect::<Vec<_>>().join(" ")));
            let steepest = (0..track.len()).map(|i| track.grade(i).abs()).fold(0.0, f32::max);
            let heights: Vec<String> = (0..8).map(|k| format!("{:.2}", track.height[k * track.len() / 8])).collect();
            out.push(format!("map {mi} profile segments={} relief={} scale={} heights {} steepest={:.4}", s.segments, f(s.relief), f(s.relief_scale), heights.join(" "), steepest));
            for (k, off) in [(7, 2.0f32), (3, 25.0), (5, 80.0)] {
                // between two centre points, so that both ports find the same segment
                let i = k * track.len() / 8;
                let p = (track.lateral(i, off) + track.lateral(i + 1, off)) * 0.5;
                let tp = track.locate(p);
                let g = track.slope(p, &tp);
                out.push(format!("map {mi} ground at {i}+{off} height={:.3} slope {:.4} {:.4}", track.ground_height(p, &tp), g.x, g.y));
            }
            for slot in 0..MAX_PLAYERS {
                let (idx, lane) = grid_slot(&track, slot);
                let p = track.lateral(idx, lane);
                out.push(format!("grid {mi} slot {slot} index={idx} at {:.2} {:.2}", p.x, p.y));
            }
            for code in ["r", "a", "n", "w", "rna", "raw"] {
                let layout = Layout::from_code(code);
                let t = Track::for_map(m, layout);
                let line = t.racing_line();
                let samples: Vec<String> = (0..8).map(|k| format!("{:.2}", line[k * t.len() / 8])).collect();
                let (idx, lane) = grid_slot(&t, 5);
                let p = t.lateral(idx, lane);
                out.push(format!(
                    "layout {mi}{code} length={:.0} width={:.2} tightest={:.1} checkpoints {} grid5 {:.2} {:.2} line {}",
                    t.length, t.width, t.tightest_radius(), (0..CHECKPOINTS).map(|c| t.checkpoint_index(c).to_string()).collect::<Vec<_>>().join(" "), p.x, p.y, samples.join(" ")
                ));
            }
            // scenery: the same props in both ports (positions to the metre: the poles differ by an ulp)
            for density in [0.45f32, 1.0] {
                let props = generate_props(m, &track, density);
                let mut kinds = [0usize; 32];
                let mut sum = 0i64;
                let mut heights = 0i64;
                for p in &props {
                    kinds[p.kind as usize] += 1;
                    sum += p.pos.x.round() as i64 + 3 * p.pos.y.round() as i64;
                    heights += p.y.round() as i64;
                }
                let used: Vec<String> = kinds.iter().enumerate().filter(|(_, n)| **n > 0).map(|(k, n)| format!("{k}:{n}")).collect();
                out.push(format!("props {mi} density={} count={} kinds {} sum={sum} heights={heights}", f(density), props.len(), used.join(" ")));
            }
        }
        out
    }

    /// AI lap times: the float maths differ by an ulp between the ports, so
    /// parity.sh compares these with a tolerance.
    fn laps() -> Vec<String> {
        let mut out = Vec::new();
        for mi in 0..maps().len() {
            for ci in 0..3 {
                let mut runs = vec![("player".to_string(), 0.95, 0)];
                runs.extend(DIFFICULTIES.iter().map(|&(n, s, l, _)| (n.to_string(), s, l)));
                for (label, skill, level) in runs {
                    let t = lap_with(mi, ci, skill, 0.0, [level; PART_COUNT]).0;
                    out.push(format!("map {mi} car {ci} {label} {t:.2}"));
                }
            }
        }
        // AI laps on the variants and with the tunes
        for (mi, m) in maps().iter().enumerate() {
            for code in ["ra", "n", "w"] {
                let t = Track::for_map(m, Layout::from_code(code));
                let ci = mi % specs().len();
                let lap = lap_time(&t, m.road, m.off_road, &build_tuned(&specs()[ci], &[0; PART_COUNT], 0, Handling::default()), 0.93, 0.0).0;
                out.push(format!("layout {mi}{code} car {ci} {lap:.2}"));
            }
            let t = Track::new(&m.shape, m.width);
            for tune in 1..TUNES.len() {
                let lap = lap_time(&t, m.road, m.off_road, &build_tuned(&specs()[1], &[1; PART_COUNT], tune, Handling::default()), 0.95, 0.0).0;
                out.push(format!("tune {tune} map {mi} car 1 {lap:.2}"));
            }
        }
        out
    }

    #[test]
    #[ignore]
    fn parity_report() {
        for l in lines() {
            println!("PARITY {l}");
        }
        for l in laps() {
            println!("PARITYLAP {l}");
        }
    }
}

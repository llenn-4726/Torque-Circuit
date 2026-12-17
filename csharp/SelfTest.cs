// The checks of `cargo test` in ../rust, run with `--selftest`.
// Each prints the same numbers as its Rust twin, to compare the two ports.

using System.Diagnostics;
using System.Globalization;
using System.Numerics;

namespace TorqueCircuit;

public static class SelfTest
{
    const float Dt = 1f / 240f;
    static int failures;

    static void Check(bool ok, string what)
    {
        Console.WriteLine($"  {(ok ? "ok  " : "FAIL")} {what}");
        if (!ok) failures++;
    }

    static string F(float v, string fmt = "0.0") => v.ToString(fmt, CultureInfo.InvariantCulture);

    public static int Run()
    {
        var tests = new (string name, Action run)[]
        {
            ("same_numbers_as_drift_yard", SameNumbersAsDriftYard),
            ("steering_right_turns_right_on_screen", SteeringRight),
            ("abs_keeps_steering_and_locked_wheels_slide", AbsSteering),
            ("cars_are_distinct_and_upgrades_help", CarsDistinct),
            ("ai_laps_every_map_with_every_car", AiLaps),
            ("ai_laps_every_layout", AiLapsEveryLayout),
            ("tunes_trade_off", TunesTradeOff),
            ("six_ai_cars_finish_a_race_on_every_map", SixCars),
            ("training_has_no_clock_and_never_ends", Training),
            ("every_option_still_makes_a_race", EveryOption),
            ("timed_race_ends_with_the_flag", TimedRace),
            ("player_laps_make_sectors_a_ghost_and_a_replay", PlayerLaps),
            ("ghosts_play_back_and_time_the_lap", Ghosts),
            ("key_bindings_are_repaired", KeyBindings),
            ("each_car_has_a_home_and_upgrades_pay", Balance),
            ("profile_round_trips_and_repairs", ProfileRoundTrip),
            ("old_profiles_are_migrated", OldProfiles),
            ("broken_profile_is_kept_and_backup_restored", BrokenProfile),
            ("honest_lap_is_counted_and_timed", HonestLap),
            ("teleports_and_shortcuts_do_not_count", Teleports),
            ("synth_is_bounded_and_reacts", Synth),
            ("messages_use_the_shared_json_shape", JsonShape),
            ("host_and_clients_talk_over_loopback", Loopback),
            ("failed_join_is_reported", FailedJoin),
            ("remote_cars_follow_their_curve", RemoteCurve),
        };
        foreach (var (name, run) in tests)
        {
            Console.WriteLine(name);
            var sw = Stopwatch.StartNew();
            try { run(); }
            catch (Exception e)
            {
                Console.WriteLine($"  FAIL exception: {e}");
                failures++;
            }
            Console.WriteLine($"  ({sw.ElapsedMilliseconds} ms)");
        }
        Console.WriteLine(failures == 0 ? "all checks passed" : $"{failures} check(s) failed");
        return failures == 0 ? 0 : 1;
    }

    static void RunCar(Car car, Input input, float seconds)
    {
        for (int i = 0; i < (int)(seconds / Dt); i++)
        {
            car.Step(input, Surface.Asphalt, Dt);
            if (!V2.Finite(car.Pos) || !V2.Finite(car.Vel) || !float.IsFinite(car.Heading)) throw new InvalidOperationException("car state is not finite");
        }
    }

    static void SameNumbersAsDriftYard()
    {
        // Drift Yard printed: 92.2 km/h after 5 s, top 209.1 km/h, 24.0° after the handbrake
        var car = new Car(Vector2.Zero, 0f, CarParams.DriftYard());
        var full = new Input { Throttle = 1f };
        RunCar(car, full, 5f);
        float v5 = car.Speed * 3.6f;
        RunCar(car, full, 40f);
        float top = car.Speed * 3.6f;
        var hb = new Car(Vector2.Zero, 0f, CarParams.DriftYard()) { Vel = new Vector2(0f, 22f) };
        RunCar(hb, new Input { Steer = 1f, Handbrake = true }, 0.6f);
        float slip = hb.SlipAngle() * 180f / MathF.PI;
        Console.WriteLine($"  drift yard car: {F(v5)} km/h after 5 s, top {F(top)} km/h, handbrake slip {F(slip)}°");
        Check(MathF.Abs(v5 - 92.2f) < 0.2f && MathF.Abs(top - 209.1f) < 0.2f && MathF.Abs(slip - 24f) < 0.2f, "92.2 / 209.1 / 24.0");
    }

    static void SteeringRight()
    {
        var car = new Car(Vector2.Zero, 0f, CarParams.DriftYard()) { Vel = new Vector2(0f, 12f) };
        RunCar(car, new Input { Throttle = 0.3f, Steer = 1f }, 1f);
        Check(car.YawRate < 0f, "steer +1 gives a negative yaw rate");
    }

    static void AbsSteering()
    {
        // full brake and full lock at 25 m/s: without ABS the wheels lock and the car ploughs on
        (float heading, bool locked) Turn(bool abs)
        {
            var car = new Car(Vector2.Zero, 0f, Cars.BuildParams(Cars.Specs[0], new int[Cars.PartCount], new Handling())) { Abs = abs, Vel = new Vector2(0f, 25f) };
            bool locked = false;
            var input = new Input { Brake = 1f, Steer = 1f };
            for (int i = 0; i < (int)(0.8f / Dt); i++)
            {
                car.Step(input, Surface.Asphalt, Dt);
                locked |= car.Locked;
            }
            return (MathF.Abs(car.Heading), locked);
        }
        var (withAbs, absLocked) = Turn(true);
        var (without, locks) = Turn(false);
        Console.WriteLine($"  abs: heading {withAbs:F3} rad with ABS, {without:F3} rad locked");
        Check(!absLocked && locks && withAbs > without * 1.5f, "ABS steers, locked wheels slide");
    }

    static void CarsDistinct()
    {
        var all = new List<Stats>();
        foreach (var s in Cars.Specs)
        {
            var stock = Cars.Measure(Cars.BuildParams(s, new int[Cars.PartCount], new Handling()));
            var maxed = Cars.Measure(Cars.BuildParams(s, Enumerable.Repeat(Cars.MaxLevel, Cars.PartCount).ToArray(), new Handling()));
            Console.WriteLine($"  {s.Name,-10} stock: {F(stock.TopSpeedKmh),5} km/h, 0-100 {F(stock.ZeroTo100, "0.00")} s, 100-0 {F(stock.Braking100M)} m, grip {F(stock.GripG, "0.00")} g | maxed: {F(maxed.TopSpeedKmh),5} km/h, 0-100 {F(maxed.ZeroTo100, "0.00")} s, 100-0 {F(maxed.Braking100M)} m, grip {F(maxed.GripG, "0.00")} g");
            Check(maxed.TopSpeedKmh > stock.TopSpeedKmh + 5f && maxed.ZeroTo100 < stock.ZeroTo100 && maxed.Braking100M < stock.Braking100M && maxed.GripG > stock.GripG, $"{s.Name}: upgrades help");
            all.Add(stock);
        }
        // the muscle car is the fastest, the sports car handles best
        Check(all[1].TopSpeedKmh > all[0].TopSpeedKmh && all[0].GripG > all[1].GripG, "Bison fastest, Lynx grippiest");
    }

    /// One lap from the grid; returns (lap time, time off the road, lap done).
    static (float time, float off, bool done) Lap(int map, int carIndex, float skill, float lane) =>
        LapWith(map, carIndex, skill, lane, new int[Cars.PartCount]);

    static int[] Levels(int l) => Enumerable.Repeat(l, Cars.PartCount).ToArray();

    static (float time, float off, bool done) LapWith(int map, int carIndex, float skill, float lane, int[] levels)
    {
        var m = Maps.All[map];
        var track = new Track(m.Shape, m.Width);
        return AiDriver.LapTime(track, m.Road, m.OffRoad, Cars.BuildParams(Cars.Specs[carIndex], levels, new Handling()), skill, lane);
    }

    static void AiLaps()
    {
        var bad = new List<string>();
        for (int mi = 0; mi < Maps.All.Length; mi++)
        {
            var m = Maps.All[mi];
            for (int ci = 0; ci < Cars.Specs.Length; ci++)
                foreach (float skill in new[] { 0.86f, 0.985f })
                    foreach (float lane in new[] { -2f, 0f, 2f })
                    {
                        var (time, off, done) = Lap(mi, ci, skill, lane);
                        if (lane == 0f)
                            Console.WriteLine($"  map {mi} {m.Name,-18} {Cars.Specs[ci].Name,-10} skill {F(skill, "0.000")}: lap {F(time),5} s, off road {F(off),4} s, avg {F(new Track(m.Shape, m.Width).Length / time * 3.6f),5} km/h");
                        if (!done || off > time * 0.05f) bad.Add($"{m.Name} / {Cars.Specs[ci].Name} skill {skill} lane {lane}: {F(time)} s, {F(off)} s off");
                    }
        }
        foreach (var b in bad) Console.WriteLine($"  {b}");
        Check(bad.Count == 0, "the AI stays on the road");
    }

    /// <summary>Every layout of every circuit (reversed, alternative section, narrow,
    /// wide) is drivable by the AI.</summary>
    static void AiLapsEveryLayout()
    {
        var bad = new List<string>();
        for (int mi = 0; mi < Maps.All.Length; mi++)
        {
            var m = Maps.All[mi];
            foreach (string code in new[] { "r", "a", "ra", "n", "w", "rna", "raw" })
            {
                var layout = Layout.FromCode(code);
                var track = Track.ForMap(m, layout);
                var (time, off, done) = AiDriver.LapTime(track, m.Road, m.OffRoad, Cars.BuildTuned(Cars.Specs[mi % Cars.Specs.Length], Levels(0), 0, new Handling()), 0.93f, 0f);
                Console.WriteLine($"  map {mi} {m.Name,-18} {layout.Label(),-24}: lap {F(time),5} s, off road {F(off),4} s, {F(track.Length / 1000f, "0.00")} km");
                if (!done || off > time * 0.05f) bad.Add($"{m.Name} / {layout.Label()}: {F(time)} s, {F(off)} s off");
            }
        }
        foreach (var b in bad) Console.WriteLine($"  {b}");
        Check(bad.Count == 0, "the AI stays on the road on every layout");
    }

    /// <summary>Tunes are trade-offs: the road tune wins on asphalt, the dirt tune on the dirt.</summary>
    static void TunesTradeOff()
    {
        float LapTuned(int mi, int tune)
        {
            var m = Maps.All[mi];
            return AiDriver.LapTime(new Track(m.Shape, m.Width), m.Road, m.OffRoad, Cars.BuildTuned(Cars.Specs[1], Levels(1), tune, new Handling()), 0.95f, 0f).time;
        }
        var night = Enumerable.Range(0, 3).Select(t => LapTuned(0, t)).ToArray();
        var canyon = Enumerable.Range(0, 3).Select(t => LapTuned(2, t)).ToArray();
        Console.WriteLine($"  tunes (polyvalent, asphalte, terre): night [{string.Join(", ", night.Select(x => F(x, "0.00")))}], canyon [{string.Join(", ", canyon.Select(x => F(x, "0.00")))}]");
        Check(night[1] < night[2], "the road tune beats the dirt tune on asphalt");
        Check(canyon[2] < canyon[1], "the dirt tune beats the road tune on the dirt");
    }

    /// <summary>Balance that the tables must keep: every car has a circuit, and upgrades pay off.</summary>
    static void Balance()
    {
        var stock = new float[3, 3];
        var maxed = new float[3, 3];
        for (int mi = 0; mi < 3; mi++)
            for (int ci = 0; ci < 3; ci++)
            {
                stock[mi, ci] = LapWith(mi, ci, 0.95f, 0f, Levels(0)).time;
                maxed[mi, ci] = LapWith(mi, ci, 0.95f, 0f, Levels(Cars.MaxLevel)).time;
            }
        string Grid(float[,] g) => "[" + string.Join(", ", Enumerable.Range(0, 3).Select(mi => "[" + string.Join(", ", Enumerable.Range(0, 3).Select(ci => F(g[mi, ci]))) + "]")) + "]";
        Console.WriteLine($"  stock laps {Grid(stock)}, maxed {Grid(maxed)}");
        float Best(int mi) => Enumerable.Range(0, 3).Min(ci => stock[mi, ci]);
        // Bison: the fast night circuit; Lynx: the narrow mountain road; Ridge: the dirt
        Check(stock[0, 1] <= Best(0) + 0.15f, "Bison (about) fastest at night");
        Check(stock[1, 0] <= Best(1), "Lynx fastest in the mountains");
        Check(stock[2, 2] <= Best(2), "Ridge fastest on the dirt");
        bool pay = true;
        for (int mi = 0; mi < 3; mi++)
            for (int ci = 0; ci < 3; ci++)
                pay &= maxed[mi, ci] < stock[mi, ci] * 0.92f;
        Check(pay, "level 3 saves over 8 % everywhere");
    }

    /// <summary>Balance numbers (not a check): lap times by car, map, upgrades and AI level. `--balance`</summary>
    public static int BalanceReport()
    {
        for (int mi = 0; mi < 3; mi++)
        {
            Console.WriteLine(Maps.All[mi].Name);
            for (int ci = 0; ci < 3; ci++)
            {
                float stock = LapWith(mi, ci, 0.95f, 0f, Levels(0)).time;
                var parts = Enumerable.Range(0, Cars.PartCount).Select(p =>
                {
                    var l = Levels(0);
                    l[p] = 3;
                    float d = LapWith(mi, ci, 0.95f, 0f, l).time - stock;
                    return (d >= 0 ? "+" : "") + F(d);
                });
                float maxedT = LapWith(mi, ci, 0.95f, 0f, Levels(3)).time;
                var ai = App.Difficulties.Select(d => F(LapWith(mi, ci, d.skill, 0f, Levels(d.level)).time));
                Console.WriteLine($"  {Cars.Specs[ci].Name,-10} stock {F(stock)}  parts L3 {string.Join(" ", parts)}  all L3 {F(maxedT)}  AI F/N/D {string.Join(" / ", ai)}");
            }
        }
        return 0;
    }

    // ---------------------------------------------------------------- parity

    // through double: a float format keeps only 7 digits, Rust prints the exact value
    static string P3(float v) => ((double)v).ToString("0.000", CultureInfo.InvariantCulture);
    static string P4(float v) => ((double)v).ToString("0.0000", CultureInfo.InvariantCulture);
    static string P2(float v) => ((double)v).ToString("0.00", CultureInfo.InvariantCulture);

    static string Params(CarParams p) => string.Join(" ", new[]
    {
        p.Mass, p.Inertia, p.CgFront, p.CgRear, p.CgHeight, p.MuFront, p.MuRear, p.Power, p.MaxDrive, p.ReverseDrive, p.BrakeForce,
        p.BrakeFront, p.TransferGrip, p.Drag, p.Rolling, p.DriveFront, p.MaxSteer, p.SteerFalloff, p.SteerRate, p.MaxLock,
        p.CounterSteerAssist, p.Offroad, p.EngineBrake,
    }.Select(P4));

    static string B(bool b) => b ? "true" : "false";

    static string Surf(Surface s) => $"{P4(s.Grip)} {P4(s.Rolling)} {P4(s.Loose)}";

    /// <summary>The rules both ports must share, as canonical lines: `--parity`.
    /// Same lines as parity_report in ../rust/src/parity.rs; ../parity.sh diffs the two (see ../PARITY.md).</summary>
    public static int ParityReport()
    {
        var o = new List<string>
        {
            $"net version={Net.Version} port={Net.Port} max_players={Net.MaxPlayers}",
            $"race countdown={P4(Race.Countdown)} physics_dt={P4(Race.PhysicsDt)} checkpoints={Track.Checkpoints} rail_gap={P4(World.RailGap)}",
            $"profile start_money={Profile.StartMoney}",
            $"prizes {string.Join(" ", Race.Prizes)}",
            $"ai brake_plan={P4(AiDriver.BrakePlan)} corner_margin={P4(AiDriver.CornerMargin)} loose_doubt={P4(AiDriver.LooseDoubt)}",
            $"referee speed_margin={P4(Referee.SpeedMargin)} slack={P4(Referee.Slack)} grid_slack={P4(Referee.GridSlack)} max_strikes={Referee.MaxStrikes}",
        };
        o.Add($"net ping_every={P4(Net.PingEvery)} timeout={P4(Net.Timeout)} hello_timeout={P4(Net.HelloTimeout)} send_every={P4(Net.SendEvery)} max_one_way={P4(Net.MaxOneWay)} interp_delay={P4(Race.InterpDelay)} max_extrapolation={P4(Race.MaxExtrapolation)}");
        var snaps = CircleSnaps();
        foreach (float t in new[] { -0.1f, 0.0125f, 0.1f, 0.2375f, 0.449f, 0.6f, 1f })
        {
            var (p, h) = Race.SampleRemote(snaps, t);
            o.Add($"interp t={t.ToString(CultureInfo.InvariantCulture)} at {P3(p.X)} {P3(p.Y)} heading={P3(h)}");
        }
        var jumpy = new List<NetState>(snaps);
        jumpy[5] = jumpy[5] with { Pos = jumpy[5].Pos + new Vector2(200f, 0f) };
        var (jp, jh) = Race.SampleRemote(jumpy, 0.23f);
        o.Add($"interp jump at {P3(jp.X)} {P3(jp.Y)} heading={P3(jh)}");
        var defSet = new Settings();
        o.Add($"settings quality={defSet.Quality} resolution={defSet.Resolution} fov={P4(defSet.Fov)} view_distance={defSet.ViewDistance} pad_sensitivity={P4(defSet.PadSensitivity)} deadzone={P4(defSet.Deadzone)} steer={P4(defSet.SteerSensitivity)} assist={P4(defSet.Assist)}");
        o.Add($"settings wheel={B(defSet.Wheel)} wheel_axis={defSet.WheelAxis} throttle_axis={defSet.ThrottleAxis} brake_axis={defSet.BrakeAxis} pedals_inverted={B(defSet.PedalsInverted)} wheel_range={P4(defSet.WheelRange)} rumble={P4(defSet.Rumble)}");
        o.Add($"axes {string.Join(" ", Controls.Axes.Select(a => a.label.Replace(' ', '_')))}");
        // version 1.3: modes, layouts, weather, personalities, tunes, saves, LAN
        o.Add($"net discovery_port={Net.DiscoveryPort} silent_after={P4(Net.SilentAfter)}");
        o.Add($"net options default {new NetOptions().ToJson()}");
        o.Add($"profile version={Profile.ProfileVersion} leaderboard={Profile.LeaderboardSize} loadouts={Profile.Loadouts}");
        o.Add($"record key {Profile.RecordKey(Layout.TrackKey(2, new Layout(true, 1, true)), 1, [3, 1, 0, 2, 1], 2)}");
        o.Add($"replay sample_every={P4(Ghost.SampleEvery)} ghost_version={Ghost.GhostVersion} max_recording={P4(Ghost.MaxRecording)}");
        o.Add($"race rolling_speed={P4(Race.RollingSpeed)} rolling_back={P4(Race.RollingBack)} sectors={Race.Sectors} line_width={P4(Race.LineWidth)}");
        var ro = new RaceOptions();
        o.Add($"race options default layout={Layout.TrackKey(0, ro.Layout)} weather={ro.Weather} rolling={B(ro.Rolling)} collisions={B(ro.Collisions)} minutes={ro.Minutes} markers={B(ro.Markers)} abs={B(ro.Abs)} tc={B(ro.Tc)} ghost={B(ro.Ghost)}");
        o.Add($"weathers {string.Join(" ", Race.Weathers)}");
        o.Add($"widths {string.Join(" ", Layout.WidthFactors.Select(P4))}");
        o.Add($"durations {string.Join(" ", App.Durations.Select(d => $"{d.laps}/{d.minutes}"))}");
        o.Add($"championship points {string.Join(" ", App.ChampPoints)} bonus {string.Join(" ", App.ChampBonus)}");
        o.Add($"ai drivers {string.Join(" ", App.AiNames.Zip(App.AiStyles, (n, st) => $"{n}={st}"))}");
        foreach (var (name, st) in AiDriver.Styles)
            o.Add($"style {name} corner={P4(st.Corner)} brake={P4(st.Brake)} reach={P4(st.Reach)} gap={P4(st.Gap)} defend={B(st.Defend)}");
        foreach (string code in new[] { "", "r", "a", "n", "w", "ra", "rna", "raw" })
        {
            var l = Layout.FromCode(code);
            o.Add($"layout '{code}' -> '{l.Code()}' {l.Label()}");
        }
        for (int kind = 0; kind < Race.Weathers.Length; kind++)
        {
            var rain = new[] { 0f, 30f, 60f, 120f, 200f, 300f }.Select(t => P3(Weather.RainAt(kind, t)));
            var w = new Weather(kind);
            var at = new List<string>();
            for (int step = 1; step <= 3000; step++)
            {
                w.Update(step * 0.1f, 0.1f);
                if (step % 600 == 0) at.Add($"{P3(w.Wet)}/{P3(w.LineDry)}/{P3(w.Rubber)}");
            }
            var grip = new[] { (true, false), (false, false), (true, true), (false, true) }.Select(x => P3(w.Grip(x.Item1, x.Item2)));
            o.Add($"weather {kind} rain {string.Join(" ", rain)} wet/line/rubber {string.Join(" ", at)} grip {string.Join(" ", grip)} off {P3(w.OffGrip())}");
        }
        o.Add($"resolutions {string.Join(" ", Settings.Resolutions.Select(r => $"{r.w}x{r.h}"))}");
        var defaults = Controls.DefaultKeys();
        var defaultButtons = Controls.DefaultButtons();
        foreach (var (id, label) in Controls.Actions) o.Add($"action {id} {label} keys={string.Join(",", defaults[id])} buttons={string.Join(",", defaultButtons[id])}");
        o.Add($"keys max={Controls.MaxKeys} {string.Join(" ", Controls.Keys.Select(k => $"{k.name}={k.label}"))}");
        o.Add($"buttons max={Controls.MaxButtons} {string.Join(" ", Controls.PadButtons.Select(k => $"{k.name}={k.label}"))}");
        int[] lapCounts = [1, 3, 5, 10];
        foreach (var (name, skill, level, factor) in App.Difficulties)
        {
            o.Add($"difficulty {name} skill={P4(skill)} level={level} prize={P4(factor)}");
            foreach (int laps in lapCounts)
                o.Add($"prize {name} laps={laps} {string.Join(" ", Enumerable.Range(1, 6).Select(pos => Race.Prize(pos, factor, laps)))}");
        }
        foreach (int laps in lapCounts)
            o.Add($"prize online laps={laps} {string.Join(" ", Enumerable.Range(1, 6).Select(pos => Race.Prize(pos, 1f, laps)))}");
        for (int p = 0; p < Cars.PartCount; p++) o.Add($"part {p} prices {string.Join(" ", Cars.PartPrices[p])}");
        for (int k = 0; k < Cars.Paints.Length; k++) o.Add($"paint {k} {Cars.Paints[k].r} {Cars.Paints[k].g} {Cars.Paints[k].b}");
        for (int ci = 0; ci < Cars.Specs.Length; ci++)
        {
            var spec = Cars.Specs[ci];
            o.Add($"car {ci} {spec.Name} default_paint={spec.DefaultPaint} base {Params(spec.Base)}");
            for (int part = 0; part < Cars.PartCount; part++)
                for (int level = 1; level <= Cars.MaxLevel; level++)
                {
                    var levels = new int[Cars.PartCount];
                    levels[part] = level;
                    o.Add($"car {ci} part {part} level {level} {Params(Cars.BuildParams(spec, levels, new Handling()))}");
                }
            for (int tune = 0; tune < Cars.Tunes.Length; tune++)
                o.Add($"car {ci} tune {tune} {Params(Cars.BuildTuned(spec, Levels(2), tune, new Handling()))}");
            o.Add($"car {ci} handling 0.9/0.2 {Params(Cars.BuildParams(spec, new int[Cars.PartCount], new Handling(0.9f, 0.2f)))}");
            foreach (int level in new[] { 0, Cars.MaxLevel })
            {
                var st = Cars.Measure(Cars.BuildParams(spec, Levels(level), new Handling()));
                o.Add($"stats car {ci} level {level} top={P2(st.TopSpeedKmh)} 0-100={P2(st.ZeroTo100)} 100-0={P2(st.Braking100M)} grip={P2(st.GripG)}");
            }
        }
        for (int mi = 0; mi < Maps.All.Length; mi++)
        {
            var m = Maps.All[mi];
            var sh = m.Shape;
            string h = string.Join(" ", sh.Harmonics.Select(x => $"{P4(x.amp)} {P4(x.freq)} {P4(x.phase)}"));
            o.Add($"map {mi} {m.Name} width={P4(m.Width)} barriers={(m.Barriers ? "true" : "false")} night={(m.Night ? "true" : "false")} road {Surf(m.Road)} off {Surf(m.OffRoad)}");
            o.Add($"map {mi} shape base={P4(sh.Base)} harmonics {h} stretch={P4(sh.StretchX)}");
            var track = new Track(m.Shape, m.Width);
            o.Add($"map {mi} length={((double)track.Length).ToString("0", CultureInfo.InvariantCulture)} checkpoints {string.Join(" ", Enumerable.Range(0, Track.Checkpoints).Select(track.CheckpointIndex))}");
            float steepest = 0f;
            for (int i = 0; i < track.Len; i++) steepest = MathF.Max(steepest, MathF.Abs(track.Grade(i)));
            var heightsAt = Enumerable.Range(0, 8).Select(k => P2(track.Height[k * track.Len / 8]));
            o.Add($"map {mi} profile segments={sh.Segments} relief={P4(sh.Relief)} scale={P4(sh.ReliefScale)} heights {string.Join(" ", heightsAt)} steepest={P4(steepest)}");
            foreach (var (k, off) in new[] { (7, 2f), (3, 25f), (5, 80f) })
            {
                // between two centre points, so that both ports find the same segment
                int i = k * track.Len / 8;
                var p = (track.Lateral(i, off) + track.Lateral(i + 1, off)) * 0.5f;
                var tp = track.Locate(p);
                var g = track.Slope(p, tp);
                o.Add($"map {mi} ground at {i}+{(double)off} height={P3(track.GroundHeight(p, tp))} slope {P4(g.X)} {P4(g.Y)}");
            }
            for (int slot = 0; slot < Net.MaxPlayers; slot++)
            {
                var (idx, lane) = World.GridSlot(track, slot);
                var p = track.Lateral(idx, lane);
                o.Add($"grid {mi} slot {slot} index={idx} at {P2(p.X)} {P2(p.Y)}");
            }
            foreach (string code in new[] { "r", "a", "n", "w", "rna", "raw" })
            {
                var t = Track.ForMap(m, Layout.FromCode(code));
                var line = t.RacingLine();
                var samples = Enumerable.Range(0, 8).Select(k => P2(line[k * t.Len / 8]));
                var (gi, gl) = World.GridSlot(t, 5);
                var gp = t.Lateral(gi, gl);
                o.Add($"layout {mi}{code} length={((double)t.Length).ToString("0", CultureInfo.InvariantCulture)} width={P2(t.Width)} tightest={((double)t.TightestRadius()).ToString("0.0", CultureInfo.InvariantCulture)} checkpoints {string.Join(" ", Enumerable.Range(0, Track.Checkpoints).Select(t.CheckpointIndex))} grid5 {P2(gp.X)} {P2(gp.Y)} line {string.Join(" ", samples)}");
            }
            // scenery: the same props in both ports (positions to the metre: the poles differ by an ulp)
            foreach (float density in new[] { 0.45f, 1f })
            {
                var props = Scenery3.Generate(m, track, density);
                var kinds = new int[32];
                long sum = 0, heights = 0;
                foreach (var p in props)
                {
                    kinds[(int)p.Kind]++;
                    sum += (long)MathF.Round(p.Pos.X, MidpointRounding.AwayFromZero) + 3 * (long)MathF.Round(p.Pos.Y, MidpointRounding.AwayFromZero);
                    heights += (long)MathF.Round(p.Y, MidpointRounding.AwayFromZero);
                }
                string used = string.Join(" ", kinds.Select((n, k) => (n, k)).Where(x => x.n > 0).Select(x => $"{x.k}:{x.n}"));
                o.Add($"props {mi} density={P4(density)} count={props.Count} kinds {used} sum={sum} heights={heights}");
            }
        }
        foreach (var l in o) Console.WriteLine($"PARITY {l}");
        // AI lap times: compared with a tolerance by parity.sh (float maths differ by an ulp)
        for (int mi = 0; mi < Maps.All.Length; mi++)
            for (int ci = 0; ci < 3; ci++)
            {
                var runs = new List<(string label, float skill, int level)> { ("player", 0.95f, 0) };
                runs.AddRange(App.Difficulties.Select(d => (d.name, d.skill, d.level)));
                foreach (var (label, skill, level) in runs)
                    Console.WriteLine($"PARITYLAP map {mi} car {ci} {label} {P2(LapWith(mi, ci, skill, 0f, Levels(level)).time)}");
            }
        // AI laps on the variants and with the tunes
        for (int mi = 0; mi < Maps.All.Length; mi++)
        {
            var m = Maps.All[mi];
            foreach (string code in new[] { "ra", "n", "w" })
            {
                var t = Track.ForMap(m, Layout.FromCode(code));
                int ci = mi % Cars.Specs.Length;
                float lap = AiDriver.LapTime(t, m.Road, m.OffRoad, Cars.BuildTuned(Cars.Specs[ci], Levels(0), 0, new Handling()), 0.93f, 0f).time;
                Console.WriteLine($"PARITYLAP layout {mi}{code} car {ci} {P2(lap)}");
            }
            var std = new Track(m.Shape, m.Width);
            for (int tune = 1; tune < Cars.Tunes.Length; tune++)
            {
                float lap = AiDriver.LapTime(std, m.Road, m.OffRoad, Cars.BuildTuned(Cars.Specs[1], Levels(1), tune, new Handling()), 0.95f, 0f).time;
                Console.WriteLine($"PARITYLAP tune {tune} map {mi} car 1 {P2(lap)}");
            }
        }
        return 0;
    }

    /// <summary>Training: no countdown, no laps, no finish, but "R" still knows the last checkpoint.</summary>
    static void KeyBindings()
    {
        var keys = Controls.DefaultKeys();
        Check(keys["throttle"].SequenceEqual(["Z", "W", "Up"]), "default throttle keys");
        // unknown names, duplicates, too many keys, a missing action, an unknown action
        keys["brake"] = ["Nope", "Z", "B", "N", "M", "K"];
        keys.Remove("pause");
        keys["fly"] = ["F"];
        keys = Controls.SanitizeKeys(keys);
        Check(keys["brake"].SequenceEqual(["B", "N", "M"]), "Z belongs to throttle already");
        Check(keys["pause"].SequenceEqual(["P"]), "missing action gets its defaults");
        Check(!keys.ContainsKey("fly"), "unknown action dropped");
        Check(keys.Count == Controls.Actions.Length, "one entry per action");
        Check(Controls.KeyLabel("Space") == "Espace", "key label");
        // stick response: linear at 0.5, softer below, sharper above, ends fixed
        Check(MathF.Abs(Controls.StickCurve(0.5f, 0.5f) - 0.5f) < 1e-6f, "linear at 0.5");
        Check(Controls.StickCurve(0.5f, 0f) < 0.3f && Controls.StickCurve(0.5f, 1f) > 0.7f, "soft and sharp");
        Check(MathF.Abs(Controls.StickCurve(-1f, 0f) + 1f) < 1e-6f, "ends fixed");
        // wheel and pedals: rest is 0, a pedal may read the other way round
        Check(Controls.Pedal(-1f, false) == 0f && Controls.Pedal(1f, false) == 1f && Controls.Pedal(1f, true) == 0f, "pedal ends");
        Check(MathF.Abs(Controls.Pedal(0f, true) - 0.5f) < 1e-6f, "pedal half way");
        Check(MathF.Abs(Controls.WheelSteer(0.25f, 0.5f) - 0.5f) < 1e-6f && Controls.WheelSteer(-0.9f, 0.5f) == -1f, "wheel range");
        // gamepad buttons: same rules, two per action, steering free by default
        var pad = Controls.DefaultButtons();
        Check(pad["handbrake"].SequenceEqual(["South", "RB"]) && pad["left"].Count == 0, "default buttons");
        pad["camera"] = ["RB", "Nope", "West", "East"];
        pad.Remove("pause");
        pad = Controls.SanitizeButtons(pad);
        Check(pad["camera"].SequenceEqual(["West", "East"]), "RB belongs to the handbrake already");
        Check(pad["pause"].SequenceEqual(["Start"]), "missing action gets its default buttons");
        Check(Controls.ButtonLabel("RT") == "RT / R2", "button label");
    }

    static void Training()
    {
        var setup = new RaceSetup { Map = 0, Laps = 3, Mode = Mode.Training, Quality = 0 };
        setup.Entrants.Add(new EntrantSetup("Essai", 0, 0, new int[Cars.PartCount], Driver.Ai, 0.95f, 0));
        using var race = new Race(setup, gpu: false);
        Check(race.Started, "training starts at once");
        int events = 0;
        var checkpoints = new HashSet<int>();
        for (int k = 0; k < 150 * 60; k++)
        {
            race.Update(1f / 60f, new Input());
            events += race.Events.Count(e => e is RaceEvent.Lap or RaceEvent.Finish or RaceEvent.Light or RaceEvent.Go);
            checkpoints.Add(race.Entrants[0].LastCpIndex);
        }
        Console.WriteLine($"  training: {checkpoints.Count} checkpoints seen, clock {F(race.Clock)} s");
        Check(events == 0, "no lap, finish or countdown event");
        Check(race.Entrants[0].FinishTime is null && race.Entrants[0].LapsDone == 0, "never finishes");
        Check(checkpoints.Count >= Track.Checkpoints, "every checkpoint passed");
    }

    static EntrantSetup AiEntrant(string name, int car, float skill, int style = 0) =>
        new(name, car, car, new int[Cars.PartCount], Driver.Ai, skill, 0, 0, style);

    /// <summary>Reversed narrow layout with the alternative section, changing weather,
    /// rolling start and no contact: everybody still finishes.</summary>
    static void EveryOption()
    {
        for (int map = 0; map < Maps.Count; map++)
        {
            var opts = new RaceOptions { Layout = new Layout(true, -1, true), Weather = 3, Rolling = true, Collisions = false };
            var setup = new RaceSetup { Map = map, Laps = 2, Mode = Mode.Race, Quality = 0, Opts = opts };
            for (int k = 0; k < 4; k++) setup.Entrants.Add(AiEntrant($"IA {k}", k % 3, 0.9f, k));
            using var race = new Race(setup, gpu: false);
            // a rolling start: the cars are already moving when the lights go out
            Check(race.Entrants.All(e => e.Car.Speed > 1f), $"map {map}: rolling start");
            float km = MathF.Max(race.World.Track.Length / 1000f, 1f);
            float t = 0f;
            while (!race.AllFinished && t < 400f * km)
            {
                race.Update(1f / 60f, new Input());
                t += 1f / 60f;
            }
            Console.WriteLine($"  map {map}: finished in {F(t)} s, wet {F(race.Weather.Wet, "0.00")}, rain {F(race.Weather.Rain, "0.00")}");
            Check(race.AllFinished, $"map {map}: every car finished");
        }
    }

    /// <summary>A timed race ends at the first crossing of the leader after the time is up.</summary>
    static void TimedRace()
    {
        var setup = new RaceSetup { Map = 0, Laps = 999, Mode = Mode.Race, Quality = 0, Opts = new RaceOptions { Minutes = 1 } };
        for (int k = 0; k < 3; k++) setup.Entrants.Add(AiEntrant($"IA {k}", k, 0.9f));
        using var race = new Race(setup, gpu: false);
        float t = 0f;
        while (!race.AllFinished && t < 400f)
        {
            race.Update(1f / 60f, new Input());
            t += 1f / 60f;
        }
        Check(race.AllFinished, "everybody gets the flag");
        var leader = race.Entrants[race.Standings()[0]];
        Console.WriteLine($"  timed race: leader {leader.LapsDone} laps in {F(leader.FinishTime ?? -1f)} s");
        Check(leader.FinishTime >= 60f, "not before the time is up");
        Check(race.Entrants.All(e => e.LapsDone >= 1 && e.LapsDone <= leader.LapsDone), "nobody ahead of the leader");
    }

    /// <summary>The player's laps: sectors add up to the lap, the best lap becomes the
    /// session ghost, the gap to it is live, and the replay puts the cars back.</summary>
    static void PlayerLaps()
    {
        var setup = new RaceSetup { Map = 0, Laps = 3, Mode = Mode.TimeTrial, Quality = 0 };
        setup.Entrants.Add(AiEntrant("Moi", 1, 0.95f) with { Driver = Driver.Player });
        using var race = new Race(setup, gpu: false);
        var pilot = new AiDriver(0.95f, 0f);
        int deltas = 0;
        float t = 0f;
        while (!race.AllFinished && t < 400f)
        {
            var e0 = race.Entrants[0];
            float grip = AiDriver.RoadGrip(e0.Car.P, race.World.Map.Road);
            race.Update(1f / 60f, pilot.Drive(race.World.Track, e0.Car, e0.Tp, grip, [], 1f / 60f));
            if (race.LiveDelta() is not null) deltas++;
            t += 1f / 60f;
        }
        Check(race.AllFinished, $"3 laps in {F(t, "0")} s");
        var e = race.Entrants[0];
        Check(race.SessionGhost is { } g && MathF.Abs(g.Lap - e.BestLap!.Value) < 1e-4f, "the best lap is the session ghost");
        bool timed = race.LastSectors.All(x => x.HasValue);
        float last = race.LastSectors.Sum(x => x ?? 0f);
        Console.WriteLine($"  last lap {F(e.LastLap ?? -1f, "0.000")}, sectors [{string.Join(", ", race.LastSectors.Select(x => F(x ?? -1f, "0.000")))}], best [{string.Join(", ", race.BestSectors.Select(x => F(x ?? -1f, "0.000")))}], {deltas} frames with a gap");
        Check(timed && MathF.Abs(last - e.LastLap!.Value) < 0.02f, "sectors add up to the lap");
        Check(deltas > 60 * 30, "a live gap during laps 2 and 3");
        // the replay
        var end = race.Entrants[0].Car.Pos;
        Check(race.Recording.Duration > 100f, "the race is recorded");
        race.StartReplay();
        race.Replay = race.Recording.Duration * 0.5f;
        race.ReplayUpdate(1f / 60f);
        var mid = race.Entrants[0].Car.Pos;
        Check((mid - end).Length() > 20f, "the replay moved the car");
        Check(race.World.Track.OnTrack(race.World.Track.Locate(mid)), "and put it on the road");
    }

    static void Ghosts()
    {
        // a car along x at 20 m/s for 3 s, on a 30-segment "track"
        var rec = new LapRecorder();
        rec.Start(30);
        float t = 0f;
        while (t <= 3f)
        {
            rec.Push(t, (int)(t * 10f) % 30, new Vector2(t * 20f, 0f), 0f, 0f);
            t += 1f / 60f;
        }
        var g = rec.Finish(1, 4, 3f);
        Check(g.Samples.Count is >= 60 and <= 61, $"{g.Samples.Count} samples");
        Check(g.PoseAt(1.025f) is { } pose && MathF.Abs(pose.pos.X - 20.5f) < 0.4f, "pose between samples");
        Check(g.PoseAt(3.5f) is null, "nothing after the lap");
        // the live gap: the ghost reached segment 15 after 1.5 s
        Check(g.TimeAt(15, 0.5f) is float at && MathF.Abs(at - 1.55f) < 0.03f, "time at a point of the lap");
        // the JSON shape both ports read: Rust writes 3.0 where C# writes 3
        string text = g.ToJson();
        Console.WriteLine($"  {text[..Math.Min(text.Length, 70)]}...");
        Check(text.StartsWith("""{"version":1,"car":1,"paint":4,"lap":3,"samples":[[0,0,0,0],""", StringComparison.Ordinal), "same keys and order as serde");
        var back = Ghost.FromJson(text)!;
        Check(back.Lap == g.Lap && back.Samples.Count == g.Samples.Count && back.Samples.Zip(g.Samples).All(x => x.First.SequenceEqual(x.Second)) && back.Splits.SequenceEqual(g.Splits), "round trip");
        var rust = Ghost.FromJson("""{"version":1,"car":2,"paint":0,"lap":3.0,"samples":[[0.0,0.0,0.0,0.0],[1.0,2.5,0.1,-0.2]],"splits":[0.0,-1.0]}""")!;
        Check(rust is { Car: 2, Lap: 3f } && rust.Samples[1][1] == 2.5f && rust.Splits[1] == -1f, "reads the Rust file");
    }

    static void SixCars()
    {
        for (int map = 0; map < Maps.Count; map++)
        {
            var setup = new RaceSetup { Map = map, Laps = 2, Mode = Mode.Race, Quality = 0 };
            for (int k = 0; k < 6; k++)
                setup.Entrants.Add(AiEntrant($"IA {k}", k % 3, 0.86f + 0.025f * k, k % AiDriver.Styles.Length));
            using var race = new Race(setup, gpu: false);
            // a long stage takes longer
            float km = MathF.Max(race.World.Track.Length / 1000f, 1f);
            float t = 0f;
            while (!race.AllFinished && t < 300f * km)
            {
                race.Update(1f / 60f, new Input());
                t += 1f / 60f;
            }
            var order = race.Standings();
            Console.WriteLine($"  map {map}: " + string.Join("  ", order.Select(i => $"{race.Entrants[i].Setup.Name}:{F(race.Entrants[i].FinishTime ?? -1f)}")));
            bool all = race.AllFinished;
            Check(all, $"map {map}: every car finished in {F(300f * km, "0")} s");
            if (all)
            {
                float first = race.Entrants[order[0]].FinishTime!.Value, lastT = race.Entrants[order[^1]].FinishTime!.Value;
                Check(lastT - first < 40f * km, $"map {map}: field within {F(40f * km, "0")} s ({F(first)} .. {F(lastT)})");
            }
        }
    }

    static void ProfileRoundTrip()
    {
        var p = new Profile { Money = 4321 };
        p.Garage[1].Levels = [3, 2, 1, 0, 0];
        p.Garage[1].Equipped = [3, 1, 1, 0, 0];
        string key = Profile.RecordKey("2", 1, [3, 1, 1, 0, 0], 2);
        Check(key == "2-1-31100-2", $"record key {key}");
        p.OfferRecord(key, 61.5f);
        var back = Profile.FromJson(p.ToJson())!;
        Check(back.Money == 4321 && back.Garage[1].Equipped.SequenceEqual([3, 1, 1, 0, 0]) && back.Record(key) == 61.5f, "round trip");
        Check(back.BestRecord("2", 1) == 61.5f, "best record of the car");
        // broken values are fixed, missing fields get their defaults
        var odd = Profile.FromJson("""{"money": 10, "garage": [{"levels": [9,0,0,0,0], "equipped": [9,1,0,0,0]}], "name": "  "}""")!;
        odd.Sanitize();
        Check(odd.Garage.Count == 3 && odd.Garage[0].Levels[0] == 3 && odd.Garage[0].Equipped.SequenceEqual([3, 0, 0, 0, 0]) && odd.Name == "Pilote" && odd.Settings.Quality == 2, "repair");
        // the file the Rust port writes reads back the same
        const string rust = """{"version":1,"name":"Ana","money":2500,"car":1,"garage":[{"levels":[1,0,0,0,0],"equipped":[1,0,0,0,0],"color":0}],"settings":{"master_volume":0.5,"quality":1,"show_fps":true},"records":{"0-1":42.25},"last_host":"10.0.0.2"}""";
        var r = Profile.FromJson(rust)!;
        r.Sanitize();
        Check(r.Name == "Ana" && r.Money == 2500 && r.Car == 1 && r.Settings.MasterVolume == 0.5f && r.Settings.ShowFps && r.Settings.Assist == 0.75f && r.Record("0-1-?????-?") == 42.25f && r.LastHost == "10.0.0.2", "reads the Rust file shape");
        Check(p.ToJson().Contains("\"master_volume\"") && p.ToJson().Contains("\"last_host\""), "writes snake_case keys");
    }

    /// <summary>A version 1 save: records and garage come through, loadouts are made.</summary>
    static void OldProfiles()
    {
        const string v1 = """{"version":1,"money":900,"garage":[{"levels":[2,0,0,0,0],"equipped":[1,0,0,0,0],"color":3}],"records":{"0-1":42.5,"2-0":70.25}}""";
        var p = Profile.FromJson(v1)!;
        p.Sanitize();
        Check(p.Version == Profile.ProfileVersion && p.Money == 900, "version and money");
        Check(p.Record("0-1-?????-?") == 42.5f && p.BestRecord("2", 0) == 70.25f, "records keyed by layout, car and parts");
        var g = p.Garage[0];
        Check(g.Loadouts.Count == Profile.Loadouts && g.Loadouts[0].Equipped.SequenceEqual([1, 0, 0, 0, 0]) && g.Loadouts.Select(l => l.Tune).SequenceEqual([0, 1, 2]), "loadouts made");
        // a loadout may never hold a level that was not bought
        g.Loadouts[2].Equipped = [3, 3, 0, 0, 0];
        p.Sanitize();
        Check(p.Garage[0].Loadouts[2].Equipped.SequenceEqual([2, 0, 0, 0, 0]), "loadout repaired");
        // leaderboards: sorted, capped
        for (int k = 0; k < 12; k++)
            p.OfferScore("0|course", "Course", false, new Score { Name = $"P{k}", Position = 1 + k % 3, Total = 100f - k, Best = 30f + k });
        var b = p.Leaderboards["0|course"];
        bool sorted = b.Scores.Zip(b.Scores.Skip(1)).All(w => (w.First.Position, w.First.Total).CompareTo((w.Second.Position, w.Second.Total)) <= 0);
        Check(b.Scores.Count == Profile.LeaderboardSize && sorted && b.Scores[0].Name == "P9", "leaderboard sorted and capped");
        // the shape Rust writes reads back
        var again = Profile.FromJson(p.ToJson())!;
        again.Sanitize();
        Check(again.Leaderboards["0|course"].Scores.Count == Profile.LeaderboardSize && again.Garage[0].Loadouts.Count == Profile.Loadouts, "round trip of the new fields");
    }

    /// <summary>A broken save is kept aside, the backup comes back, and the player is told.</summary>
    static void BrokenProfile()
    {
        string dir = System.IO.Path.Combine(System.IO.Path.GetTempPath(), $"torque-profile-test-cs-{Environment.ProcessId}");
        if (Directory.Exists(dir)) Directory.Delete(dir, true);
        string path = System.IO.Path.Combine(dir, "profile.json");
        var p = new Profile { Money = 1111 };
        Check(p.SaveTo(path) is null, "save");
        p.Money = 2222;
        p.SaveTo(path); // the 1111 version becomes the backup
        File.WriteAllText(path, "{ not json");
        var (back, warning) = Profile.LoadFrom(path);
        Check(back.Money == 1111 && warning is not null && warning.Contains("restaurée"), "backup restored, player told");
        var kept = Directory.GetFiles(dir).Where(f => f.Contains("corrupt")).ToList();
        Check(kept.Count == 1 && File.ReadAllText(kept[0]) == "{ not json", "broken file kept aside");
        // the restored profile is on disk again, and loads without a warning
        var (again, w2) = Profile.LoadFrom(path);
        Check(again.Money == 1111 && w2 is null, "restored profile saved");
        // no backup either: a fresh profile, still with a warning
        File.WriteAllText(path, "42");
        File.WriteAllText(System.IO.Path.Combine(dir, "profile.json.bak"), "nope");
        var (fresh, w3) = Profile.LoadFrom(path);
        Check(fresh.Money == Profile.StartMoney && w3 is not null && w3.Contains("nouveau profil"), "fresh profile, player told");
        Check(Directory.GetFiles(dir).Count(f => f.Contains("corrupt")) == 2, "both broken files kept");
        Directory.Delete(dir, true);
    }

    static List<PlayerInfo> RefPlayers() => [new PlayerInfo(0, "Hôte", 0, 0), new PlayerInfo(1, "Ana", 0, 1)];

    /// <summary>Where grid slot `slot` of map `map` is: the only place a car may be before the start.</summary>
    public static Vector2 GridSpot(int map, Layout layout, int slot)
    {
        var track = Track.ForMap(Maps.All[map], layout);
        var (idx, lane) = World.GridSlot(track, slot);
        return track.Lateral(idx, lane);
    }

    /// <summary>An honest car driven from its grid box: one lap, timed by the referee
    /// like the car's own race clock would time it.</summary>
    static void HonestLap()
    {
        const int map = 0;
        var m = Maps.All[map];
        var track = new Track(m.Shape, m.Width);
        var referee = new Referee(map, new Layout(), 1, RefPlayers());
        var (idx, lane) = World.GridSlot(track, 1);
        var p = Cars.BuildParams(Cars.Specs[0], new int[Cars.PartCount], new Handling());
        float grip = AiDriver.RoadGrip(p, m.Road);
        var car = new Car(track.Lateral(idx, lane), track.HeadingAt(idx), p);
        var ai = new AiDriver(0.95f, lane * 0.4f);
        var tp = track.Locate(car.Pos);
        float clock = -4f;
        bool started = false;
        int nextCp = 0, frame = 0;
        float? own = null, official = null;
        string? refused = null;
        int n = track.Len;
        while (clock < 120f && official is null && refused is null)
        {
            var input = clock >= 0f ? ai.Drive(track, car, tp, grip, [], Dt * 4f) : new Input { Handbrake = true };
            for (int k = 0; k < 4; k++) car.Step(input, track.OnTrack(tp) ? m.Road : m.OffRoad, Dt);
            clock += Dt * 4f;
            tp = track.LocateNear(car.Pos, tp.Index);
            // the car's own lap logic (Race.UpdateLaps), for comparison
            if (clock >= 0f && own is null)
            {
                int cp = track.CheckpointIndex(nextCp);
                if ((tp.Index + n - cp) % n < 10 && tp.Dist < track.Width * 0.5f + 14f)
                {
                    if (nextCp == 0)
                    {
                        if (started) own = clock;
                        started = true;
                    }
                    nextCp = (nextCp + 1) % Track.Checkpoints;
                }
            }
            // a state every 3 frames (20 Hz at 60 fps)
            if (++frame % 3 == 0)
            {
                switch (referee.Observe(1, car.Pos, clock))
                {
                    case Verdict.Finished f: official = f.Time; break;
                    case Verdict.Accept: break;
                    case var v: refused = $"{v} at {F(clock, "0.00")} s"; break;
                }
            }
        }
        Console.WriteLine($"  own lap {F(own ?? -1f, "0.00")} s, official {F(official ?? -1f, "0.00")} s");
        Check(refused is null, $"honest states accepted {refused}");
        Check(own is float o && official is float r && MathF.Abs(o - r) < 0.2f, "official time matches the car's");
    }

    static void Teleports()
    {
        const int map = 0;
        var m = Maps.All[map];
        var track = new Track(m.Shape, m.Width);
        var referee = new Referee(map, new Layout(), 1, RefPlayers());
        var (idx, lane) = World.GridSlot(track, 1);
        var grid = track.Lateral(idx, lane);
        // leaving the grid before the start
        Check(referee.Observe(1, grid + new Vector2(0f, 20f), -1f) is Verdict.Drop, "off the grid before the start: dropped");
        Check(referee.Observe(1, grid, -0.5f) is Verdict.Accept, "on the grid: accepted");
        // a jump half a lap away
        Check(referee.Observe(1, track.Center[track.Len / 2], 0.5f) is Verdict.Drop, "teleport dropped");
        // hopping from checkpoint to checkpoint fast enough to look possible,
        // but skipping one: the lap is never completed
        float clock = 1f;
        bool finished = false;
        for (int round = 0; round < 3; round++)
            for (int cp = 0; cp < Track.Checkpoints; cp++)
            {
                if (round == 1 && cp == 3) continue;
                clock += 8f;
                finished |= referee.Observe(1, track.Center[track.CheckpointIndex(cp)], clock) is Verdict.Finished;
            }
        Check(!finished, "a lap with a skipped checkpoint does not count");
        // too many impossible states: the player is sent away
        Verdict last = new Verdict.Drop();
        for (int k = 0; k < Referee.MaxStrikes; k++) last = referee.Observe(1, new Vector2(1e6f, 1e6f), clock);
        Check(last is Verdict.Kick, "kicked after too many");
    }

    static void Synth()
    {
        var s = new Synth(48_000f);
        s.Set(true, 0.8f, 1f, 0.7f);
        s.Trigger(new Sfx.Hit(1f));
        float peak = 0f, energy = 0f;
        bool bounded = true;
        for (int i = 0; i < 48_000; i++)
        {
            float v = s.Sample();
            bounded &= float.IsFinite(v) && MathF.Abs(v) <= 1f;
            peak = MathF.Max(peak, MathF.Abs(v));
            energy += v * v;
        }
        s.Set(false, 0f, 0f, 0f);
        for (int i = 0; i < 96_000; i++) s.Sample();
        float quiet = 0f;
        for (int i = 0; i < 4800; i++) quiet = MathF.Max(quiet, MathF.Abs(s.Sample()));
        Console.WriteLine($"  synth peak {F(peak, "0.00")}, rms {F(MathF.Sqrt(energy / 48_000f), "0.000")}");
        Check(bounded && peak > 0.1f && quiet < 0.02f, "bounded, audible, quiet when off");
    }

    static void JsonShape()
    {
        var m = new Msg.State(2, 1.5f, -3f, 0.5f, 0f, 10f, 0.1f, -0.2f, 1.25f, true, 0f, 0f);
        string text = m.Encode();
        Console.WriteLine($"  {text}");
        Check(text.StartsWith("""{"t":"state","id":2,"x":1.5""", StringComparison.Ordinal), "state starts like serde's");
        Check(text.EndsWith(""","slide":0,"ts":0}""", StringComparison.Ordinal), "ts last");
        // "ts" may be missing: it reads as 0
        Check(Msg.Decode("""{"t":"state","id":2,"x":1.5,"z":-3,"h":0.5,"vx":0,"vz":10,"yaw":0.1,"steer":-0.2,"cp":1.25,"brake":true,"slide":0}""") == m, "state without ts");
        Check(new Msg.Ping(1234).Encode() == """{"t":"ping","ms":1234}""", "ping");
        Check(Msg.Decode("""{"name":"Ana","t":"hello","car":1,"color":4,"version":1}""") == new Msg.Hello("Ana", 1, 4, 1), "hello with \"t\" not first");
        // what serde writes for floats ("-3.0", "1e-5") reads back
        Check(Msg.Decode("""{"t":"state","id":1,"x":-3.0,"z":1e-5,"h":0.0,"vx":0.0,"vz":0.0,"yaw":0.0,"steer":0.0,"cp":-0.5,"brake":false,"slide":0.0}""") is Msg.State { X: -3f, Cp: -0.5f }, "serde floats");
        var lobby = new Msg.Lobby([new PlayerInfo(0, "Hôte", 0, 0), new PlayerInfo(3, "Bob", 2, 5)], 1, 3, new NetOptions());
        Check(Msg.Decode(lobby.Encode()) is Msg.Lobby { Players.Count: 2, Map: 1, Laps: 3 } l && l.Players[1] == lobby.Players[1], "lobby round trip");
        // race options: the layout in full, missing fields get their defaults
        var opts = new NetOptions(new Layout(true, -1, false), 3, false);
        string start = new Msg.Start([], 2, 4, opts).Encode();
        Console.WriteLine($"  {start}");
        Check(start == """{"t":"start","players":[],"map":2,"laps":4,"opts":{"layout":{"reverse":true,"width":-1,"alt":false},"weather":3,"collisions":false}}""", "start with options");
        Check(Msg.Decode(start) is Msg.Start { Opts: var so } && so == opts, "options round trip");
        Check(Msg.Decode("""{"t":"lobby","players":[],"map":1,"laps":3,"opts":{"weather":2}}""") is Msg.Lobby { Opts: var lo } && lo == new NetOptions() with { Weather = 2 }, "missing options get their defaults");
        Check(Msg.Decode("""{"t":"lobby","players":[],"map":1,"laps":3}""") is Msg.Lobby { Opts: var none } && none == new NetOptions(), "v3 lobby without options");
        Check(new Beacon.Find(Net.Version).Encode() == $$"""{"t":"find","version":{{Net.Version}}}""", "find beacon");
        var game = new Beacon.Game("Ana", 47820, 2, 1, true, Net.Version);
        Check(Beacon.Decode(System.Text.Encoding.UTF8.GetBytes(game.Encode())) == game, "game beacon round trip");
    }

    static List<NetEvent>? WaitFor(Net host, Net net, Func<NetEvent, bool> what)
    {
        var sw = Stopwatch.StartNew();
        while (sw.Elapsed < TimeSpan.FromSeconds(3))
        {
            host.Poll();
            var evs = net.Poll();
            if (evs.Any(what)) return evs;
            Thread.Sleep(5);
        }
        return null;
    }

    /// A host and two clients on this computer: join, lobby, start, states relayed.
    static void Loopback()
    {
        const int port = 47901;
        var host = new Host(new PlayerInfo(0, "Hôte", 0, 0), 1, 3, port);
        string addr = $"127.0.0.1:{port}";
        try
        {
            var a = Client.Connect(addr, "Alice", 1, 2);
            Check(WaitFor(host, a, e => e is NetEvent.Joined { Id: 1 }) is not null, "Alice joins as 1");
            var b = Client.Connect(addr, "Bob", 2, 5);
            Check(WaitFor(host, b, e => e is NetEvent.Joined { Id: 2 }) is not null, "Bob joins as 2");
            var lobby = WaitFor(host, a, e => e is NetEvent.Lobby { Players.Count: 3 });
            var l = lobby?.OfType<NetEvent.Lobby>().Last(x => x.Players.Count == 3);
            Check(l is { Map: 1, Laps: 3 } && l.Players[2].Name == "Bob", "lobby lists 3 players");
            host.StartRace();
            Check(WaitFor(host, b, e => e is NetEvent.Start) is not null, "start reaches Bob");

            // a state far from Bob's grid box is dropped; one on it goes through the
            // host to Alice, with Bob's id forced and the host's own progress
            var grid = GridSpot(1, new Layout(), 2);
            b.Send(new Msg.State(9, grid.X + 300f, grid.Y, 0f, 0f, 0f, 0f, 0f, 2.9f, false, 0f, 0f));
            b.Send(new Msg.State(9, grid.X, grid.Y, 0f, 0f, 0f, 0f, 0f, 2.9f, false, 0f, 0f));
            // a client cannot announce its own finish
            b.Send(new Msg.Finish(2, 1f));
            var got = new List<Msg.State>();
            bool finish = false;
            var sw = Stopwatch.StartNew();
            while (sw.ElapsedMilliseconds < 600)
            {
                host.Poll();
                foreach (var e in a.Poll())
                {
                    if (e is NetEvent.State st) got.Add(st.Msg);
                    if (e is NetEvent.Finish) finish = true;
                }
                Thread.Sleep(5);
            }
            Check(got.Count == 1 && got[0] is { Id: 2 } && got[0].X == grid.X, $"only the plausible state relayed, with the sender's id ({got.Count})");
            Check(got.Count == 1 && got[0].Cp < 0f, "progress rewritten by the host");
            Check(!finish, "client finish not relayed");

            // a late player is turned away during the race
            var late = Client.Connect(addr, "Tard", 0, 0);
            Check(WaitFor(host, late, e => e is NetEvent.Rejected) is not null, "late player rejected");

            // Bob leaves: Alice hears about it
            b.Close();
            Check(WaitFor(host, a, e => e is NetEvent.Left { Id: 2 }) is not null, "Alice hears that Bob left");

            // pings went both ways: each side knows the round trip
            var pw = Stopwatch.StartNew();
            while (pw.ElapsedMilliseconds < 1500)
            {
                host.Poll();
                a.Poll();
                Thread.Sleep(5);
            }
            Check(a.Rtt is >= 0f and < 0.2f, $"client round trip {a.Rtt}");
            Check(host.PeerRtt(1) is < 0.2f, "host round trip");

            // the host answers the LAN search
            using (var finder = new Finder())
            {
                var fw = Stopwatch.StartNew();
                while (finder.Games.Count == 0 && fw.Elapsed < TimeSpan.FromSeconds(3))
                {
                    host.Poll();
                    finder.Poll();
                    Thread.Sleep(20);
                }
                Console.WriteLine($"  LAN: {string.Join(", ", finder.Games)}");
                Check(finder.Games.Any(g => g.Name == "Hôte" && g.Addr.EndsWith($":{port}", StringComparison.Ordinal) && g.Racing), "the LAN search finds the host");
            }
            a.Close();
        }
        finally { host.Close(); }
        // closing the host frees the port at once
        Thread.Sleep(100);
        var again = new Host(new PlayerInfo(0, "Hôte", 0, 0), 1, 3, port);
        again.Close();
        Console.WriteLine("  ok   port free again");
    }

    static void FailedJoin()
    {
        var sw = Stopwatch.StartNew();
        var c = Client.Connect("127.0.0.1:1", "Ana", 0, 0);
        Check(sw.ElapsedMilliseconds < 100, "connect does not block");
        string? why = null;
        while (why is null && sw.Elapsed < TimeSpan.FromSeconds(5))
        {
            why = c.Poll().OfType<NetEvent.Disconnected>().FirstOrDefault()?.Reason;
            Thread.Sleep(10);
        }
        Console.WriteLine($"  {why}");
        Check(why?.StartsWith("Connexion impossible", StringComparison.Ordinal) == true, "failure reported");
    }

    /// <summary>A car on a circle (radius 50 m, 25 m/s), as its states would arrive.</summary>
    internal static List<NetState> CircleSnaps()
    {
        const float r = 50f, v = 25f;
        var list = new List<NetState>();
        for (int k = 0; k < 10; k++)
        {
            float ts = k * 0.05f;
            float a = v / r * ts;
            list.Add(new NetState { Pos = new Vector2(r * MathF.Cos(a), r * MathF.Sin(a)), Vel = new Vector2(-MathF.Sin(a), MathF.Cos(a)) * v, Heading = a, YawRate = v / r, Ts = ts });
        }
        return list;
    }

    static void RemoteCurve()
    {
        var snaps = CircleSnaps();
        // between two states the car stays on the circle (a straight lerp would cut 4 cm inside)
        float worst = 0f;
        for (int k = 0; k < 90; k++)
        {
            var (p, _) = Race.SampleRemote(snaps, k * 0.005f);
            worst = MathF.Max(worst, MathF.Abs(p.Length() - 50f));
        }
        Console.WriteLine($"  largest gap to the circle: {F(worst, "0.0000")} m");
        Check(worst < 0.005f, "on the curve");
        // after the last state: a straight line, MaxExtrapolation at most
        var last = snaps[^1];
        var (q, _) = Race.SampleRemote(snaps, last.Ts + 2f);
        Check((q - (last.Pos + last.Vel * Race.MaxExtrapolation)).Length() < 1e-4f, "extrapolation capped");
        // a jump (back on the road) is not smoothed into a slide
        var jumpy = new List<NetState>(snaps);
        jumpy[5] = jumpy[5] with { Pos = jumpy[5].Pos + new Vector2(200f, 0f) };
        Check(Race.SampleRemote(jumpy, 0.23f).pos == jumpy[4].Pos, "jump held");
    }
}

/// <summary>
/// Cross-port check with the Rust build: `--net-test host PORT` or `--net-test join ADDR`;
/// the other side runs the Rust probe (see README). Same script as the Rust probe test.
/// </summary>
public static class NetProbe
{
    public static int Run(string role, string arg)
    {
        bool ok = role == "host" ? Host(int.Parse(arg)) : Join(arg);
        Console.WriteLine($"probe {role}: {(ok ? "OK" : "FAILED")}");
        return ok ? 0 : 1;
    }

    /// <summary>The options both probes use.</summary>
    static readonly NetOptions ProbeOptions = new(new Layout(true, 1, true), 2, true);

    static bool Host(int port)
    {
        // a reversed, wide layout in the rain: the grid boxes must agree across the ports
        var host = new TorqueCircuit.Host(new PlayerInfo(0, "CSharp", 0, 0), 2, 1, port) { Opts = ProbeOptions };
        var sw = Stopwatch.StartNew();
        bool started = false, gotState = false, gotFinish = false;
        float gridX = SelfTest.GridSpot(2, ProbeOptions.Layout, 1).X;
        while (sw.Elapsed < TimeSpan.FromSeconds(20) && !gotState)
        {
            foreach (var e in host.Poll())
            {
                Console.WriteLine($"host <- {e}");
                switch (e)
                {
                    case NetEvent.Joined when !started:
                        host.StartRace();
                        started = true;
                        break;
                    // the client's grid box, with the host's progress (before the line: below 0)
                    case NetEvent.State st when st.Msg.X == gridX && st.Msg.Cp < 0f: gotState = true; break;
                    // the client's own finish is never accepted
                    case NetEvent.Finish: gotFinish = true; break;
                }
            }
            if (started) host.Send(new Msg.State(0, 1.5f, -2f, 0.25f, 3f, 4f, 0f, 0f, 0.5f, false, 0f, 0f));
            Thread.Sleep(50);
        }
        // the client's fake finish would arrive with its states: wait for it a moment
        var t1 = Stopwatch.StartNew();
        while (t1.ElapsedMilliseconds < 500)
        {
            gotFinish |= host.Poll().Any(e => e is NetEvent.Finish);
            Thread.Sleep(20);
        }
        host.Close();
        return gotState && !gotFinish;
    }

    static bool Join(string addr)
    {
        var net = Client.Connect(addr, "CSharp", 1, 3);
        var sw = Stopwatch.StartNew();
        bool racing = false, gotState = false;
        while (sw.Elapsed < TimeSpan.FromSeconds(20) && !gotState)
        {
            foreach (var e in net.Poll())
            {
                Console.WriteLine($"join <- {e}");
                switch (e)
                {
                    case NetEvent.Start s: racing = s.Players.Count == 2 && s.Map == 2 && s.Laps == 1 && s.Opts == ProbeOptions; break;
                    case NetEvent.State { Msg: { Id: 0, X: 1.5f } }: gotState = true; break;
                }
            }
            if (racing)
            {
                byte id = net.MyId ?? 0;
                // slot 1 of map 2: where the host expects this car before the start
                var grid = SelfTest.GridSpot(2, ProbeOptions.Layout, 1);
                net.Send(new Msg.State(id, grid.X, grid.Y, 0f, 0f, 0f, 0f, 0f, 0.25f, true, 0f, 0f));
                net.Send(new Msg.Finish(id, 12.5f));
            }
            Thread.Sleep(50);
        }
        Thread.Sleep(300);
        net.Close();
        return gotState;
    }
}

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
            ("cars_are_distinct_and_upgrades_help", CarsDistinct),
            ("ai_laps_every_map_with_every_car", AiLaps),
            ("six_ai_cars_finish_a_race_on_every_map", SixCars),
            ("profile_round_trips_and_repairs", ProfileRoundTrip),
            ("synth_is_bounded_and_reacts", Synth),
            ("messages_use_the_shared_json_shape", JsonShape),
            ("host_and_clients_talk_over_loopback", Loopback),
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
    static (float time, float off, bool done) Lap(int map, int carIndex, float skill, float lane)
    {
        var m = Maps.All[map];
        var spec = Cars.Specs[carIndex];
        var track = new Track(m.Shape, m.Width);
        int n = track.Len;
        var p = Cars.BuildParams(spec, new int[Cars.PartCount], new Handling());
        float grip = AiDriver.RoadGrip(p, m.Road);
        var car = new Car(track.Lateral(n - 6, lane), track.HeadingAt(n - 6), p);
        var ai = new AiDriver(skill, lane);
        var tp = track.Locate(car.Pos);
        int progress = 0, last = tp.Index;
        float time = 0f, off = 0f;
        while (progress < n && time < 240f)
        {
            // the game runs the AI once per frame and the physics 4 times
            var input = ai.Drive(track, car, tp, grip, [], Dt * 4f);
            var surface = track.OnTrack(tp) ? m.Road : m.OffRoad;
            for (int k = 0; k < 4; k++) car.Step(input, surface, Dt);
            time += Dt * 4f;
            tp = track.LocateNear(car.Pos, tp.Index);
            if (!track.OnTrack(tp)) off += Dt * 4f;
            int step = (tp.Index + n - last) % n;
            if (step < n / 2) progress += step;
            last = tp.Index;
        }
        return (time, off, progress >= n);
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

    static void SixCars()
    {
        for (int map = 0; map < 3; map++)
        {
            var setup = new RaceSetup { Map = map, Laps = 2, Mode = Mode.Race, Quality = 0 };
            for (int k = 0; k < 6; k++)
                setup.Entrants.Add(new EntrantSetup($"IA {k}", k % 3, k % 3, new int[Cars.PartCount], Driver.Ai, 0.86f + 0.025f * k, 0));
            using var race = new Race(setup, gpu: false);
            float t = 0f;
            while (!race.AllFinished && t < 300f)
            {
                race.Update(1f / 60f, new Input());
                t += 1f / 60f;
            }
            var order = race.Standings();
            Console.WriteLine($"  map {map}: " + string.Join("  ", order.Select(i => $"{race.Entrants[i].Setup.Name}:{F(race.Entrants[i].FinishTime ?? -1f)}")));
            bool all = race.AllFinished;
            Check(all, $"map {map}: every car finished in 300 s");
            if (all)
            {
                float first = race.Entrants[order[0]].FinishTime!.Value, lastT = race.Entrants[order[^1]].FinishTime!.Value;
                Check(lastT - first < 40f, $"map {map}: field within 40 s ({F(first)} .. {F(lastT)})");
            }
        }
    }

    static void ProfileRoundTrip()
    {
        var p = new Profile { Money = 4321 };
        p.Garage[1].Levels = [3, 2, 1, 0, 0];
        p.Garage[1].Equipped = [3, 1, 1, 0, 0];
        p.OfferRecord(2, 1, 61.5f);
        var back = Profile.FromJson(p.ToJson())!;
        Check(back.Money == 4321 && back.Garage[1].Equipped.SequenceEqual([3, 1, 1, 0, 0]) && back.Record(2, 1) == 61.5f, "round trip");
        // broken values are fixed, missing fields get their defaults
        var odd = Profile.FromJson("""{"money": 10, "garage": [{"levels": [9,0,0,0,0], "equipped": [9,1,0,0,0]}], "name": "  "}""")!;
        odd.Sanitize();
        Check(odd.Garage.Count == 3 && odd.Garage[0].Levels[0] == 3 && odd.Garage[0].Equipped.SequenceEqual([3, 0, 0, 0, 0]) && odd.Name == "Pilote" && odd.Settings.Quality == 2, "repair");
        // the file the Rust port writes reads back the same
        const string rust = """{"version":1,"name":"Ana","money":2500,"car":1,"garage":[{"levels":[1,0,0,0,0],"equipped":[1,0,0,0,0],"color":0}],"settings":{"master_volume":0.5,"quality":1,"show_fps":true},"records":{"0-1":42.25},"last_host":"10.0.0.2"}""";
        var r = Profile.FromJson(rust)!;
        r.Sanitize();
        Check(r.Name == "Ana" && r.Money == 2500 && r.Car == 1 && r.Settings.MasterVolume == 0.5f && r.Settings.ShowFps && r.Settings.Assist == 0.75f && r.Record(0, 1) == 42.25f && r.LastHost == "10.0.0.2", "reads the Rust file shape");
        Check(p.ToJson().Contains("\"master_volume\"") && p.ToJson().Contains("\"last_host\""), "writes snake_case keys");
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
        var m = new Msg.State(2, 1.5f, -3f, 0.5f, 0f, 10f, 0.1f, -0.2f, 1.25f, true, 0f);
        string text = m.Encode();
        Console.WriteLine($"  {text}");
        Check(text.StartsWith("""{"t":"state","id":2,"x":1.5""", StringComparison.Ordinal), "state starts like serde's");
        Check(Msg.Decode("""{"name":"Ana","t":"hello","car":1,"color":4,"version":1}""") == new Msg.Hello("Ana", 1, 4, 1), "hello with \"t\" not first");
        // what serde writes for floats ("-3.0", "1e-5") reads back
        Check(Msg.Decode("""{"t":"state","id":1,"x":-3.0,"z":1e-5,"h":0.0,"vx":0.0,"vz":0.0,"yaw":0.0,"steer":0.0,"cp":-0.5,"brake":false,"slide":0.0}""") is Msg.State { X: -3f, Cp: -0.5f }, "serde floats");
        var lobby = new Msg.Lobby([new PlayerInfo(0, "Hôte", 0, 0), new PlayerInfo(3, "Bob", 2, 5)], 1, 3);
        Check(Msg.Decode(lobby.Encode()) is Msg.Lobby { Players.Count: 2, Map: 1, Laps: 3 } l && l.Players[1] == lobby.Players[1], "lobby round trip");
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

            // Bob's state goes through the host to Alice, with Bob's id forced
            b.Send(new Msg.State(9, 4f, 5f, 0f, 0f, 0f, 0f, 0f, 0.5f, false, 0f));
            var got = WaitFor(host, a, e => e is NetEvent.State)?.OfType<NetEvent.State>().First().Msg;
            Check(got is { Id: 2, X: 4f }, "state relayed with the sender's id");

            // a late player is turned away during the race
            var late = Client.Connect(addr, "Tard", 0, 0);
            Check(WaitFor(host, late, e => e is NetEvent.Rejected) is not null, "late player rejected");

            // Bob leaves: Alice hears about it
            b.Close();
            Check(WaitFor(host, a, e => e is NetEvent.Left { Id: 2 }) is not null, "Alice hears that Bob left");
            a.Close();
        }
        finally { host.Close(); }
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

    static bool Host(int port)
    {
        var host = new TorqueCircuit.Host(new PlayerInfo(0, "CSharp", 0, 0), 2, 1, port);
        var sw = Stopwatch.StartNew();
        bool started = false, gotState = false, gotFinish = false;
        while (sw.Elapsed < TimeSpan.FromSeconds(20) && !(gotState && gotFinish))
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
                    case NetEvent.State { Msg.X: 7.25f }: gotState = true; break;
                    case NetEvent.Finish { Time: 12.5f }: gotFinish = true; break;
                }
            }
            if (started) host.Send(new Msg.State(0, 1.5f, -2f, 0.25f, 3f, 4f, 0f, 0f, 0.5f, false, 0f));
            Thread.Sleep(50);
        }
        // let the last states reach the client before closing
        Thread.Sleep(500);
        host.Close();
        return gotState && gotFinish;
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
                    case NetEvent.Start s: racing = s.Players.Count == 2 && s.Map == 2 && s.Laps == 1; break;
                    case NetEvent.State { Msg: { Id: 0, X: 1.5f } }: gotState = true; break;
                }
            }
            if (racing)
            {
                byte id = net.MyId ?? 0;
                net.Send(new Msg.State(id, 7.25f, 0f, 0f, 0f, 0f, 0f, 0f, 0.25f, true, 0f));
                net.Send(new Msg.Finish(id, 12.5f));
            }
            Thread.Sleep(50);
        }
        Thread.Sleep(300);
        net.Close();
        return gotState;
    }
}

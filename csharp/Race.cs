// One race: the grid, the countdown, physics for every car, laps and
// checkpoints, standings, collisions (cars, scenery, guard rails), smoke,
// dust and skid marks, and the camera.
// Port twin: ../rust/src/race.rs.

using System.Numerics;
using Raylib_cs;
using static Raylib_cs.Raylib;
using static TorqueCircuit.Gfx;

namespace TorqueCircuit;

/// <summary>Training: free driving, no opponents, no countdown, no clock, no laps.</summary>
public enum Mode { TimeTrial, Race, Online, Training }

public enum Driver
{
    Player,
    Ai,
    /// <summary>a player on another computer: its state arrives over the network</summary>
    Remote,
}

/// <summary>Who takes part, as chosen in the menus or the online lobby.</summary>
public sealed record EntrantSetup(string Name, int Car, int Paint, int[] Levels, Driver Driver, float Skill, byte NetId)
{
    public string Name { get; set; } = Name;
}

public sealed class RaceSetup
{
    public int Map, Laps;
    public Mode Mode;
    public List<EntrantSetup> Entrants = [];
    public Handling Handling = new();
    public int Quality;
}

/// <summary>A network state of a remote car; Ts is the sender's race clock.</summary>
public struct NetState
{
    public Vector2 Pos, Vel;
    public float Heading, YawRate, Steer;
    public bool Braking;
    public float Slide, Progress, Ts;
}

public sealed class Entrant
{
    public required EntrantSetup Setup;
    public required Car Car;
    public required AiDriver Ai;
    public TrackPos Tp;
    public Input Input;
    public bool Started;
    public int NextCp, LastCpIndex, LapsDone;
    public float LapStart;
    public float? LastLap, BestLap, FinishTime;
    public bool OffRoad, WrongWay;
    public float Stuck, WheelSpin, Roll, Pitch;
    public readonly Vector2?[] LastSkid = new Vector2?[2];
    public float SmokeAcc;
    public NetState? Net;
    /// <summary>remote car: its last states, oldest first</summary>
    public readonly List<NetState> Snaps = [];
    /// <summary>remote car: this computer's clock minus the sender's, as low as seen</summary>
    public float? ClockOffset;
    /// <summary>rough top speed (km/h), for the gear and rev display</summary>
    public float TopKmh;

    /// <summary>Laps plus the share of the current lap, used to rank the cars.</summary>
    public float Progress(int n)
    {
        if (Net is { } net) return net.Progress;
        float frac = (Tp.Index + Tp.T) / n;
        return Started ? LapsDone + frac : frac - 1f;
    }

    public CarPose Pose() => new()
    {
        Pos = Car.Pos, Heading = Car.Heading, Steer = Car.Steer, Roll = Roll, Pitch = Pitch,
        WheelSpin = WheelSpin, Braking = Input.Brake > 0.1f || Input.Handbrake,
    };

    public bool IsLocal => Setup.Driver != Driver.Remote;
}

/// <summary>Something that happened this frame (sounds, messages).</summary>
public abstract record RaceEvent
{
    /// <summary>a countdown light came on (1..5)</summary>
    public sealed record Light(int Count) : RaceEvent;
    public sealed record Go : RaceEvent;
    public sealed record Lap(int Entrant, float Time, bool Best) : RaceEvent;
    public sealed record Finish(int Entrant, float Time) : RaceEvent;
    /// <summary>a hit, with its strength 0..1</summary>
    public sealed record Hit(float Strength) : RaceEvent;
}

public sealed class Race : IDisposable
{
    public const float PhysicsDt = 1f / 240f;
    /// <summary>Countdown length before the lights go out (s).</summary>
    public const float Countdown = 4f;
    public static readonly string[] CameraNames = ["Poursuite", "Poursuite loin", "Capot"];
    /// <summary>Prize money by finishing position (race against the AI or online).</summary>
    public static readonly int[] Prizes = [1200, 800, 500, 300, 200, 100];

    /// <summary>Prize for finishing at `position` (1 = winner): `Prizes` times the
    /// difficulty factor (1 online) times laps / 3, rounded to 10 (half away from zero, like Rust).</summary>
    public static int Prize(int position, float factor, int laps)
    {
        float b = Prizes[Math.Clamp(position, 1, Prizes.Length) - 1];
        return (int)AiDriver.RoundAway(b * (factor * laps / 3f) / 10f) * 10;
    }

    struct Particle
    {
        public Vector3 Pos, Vel;
        public float Age, Life, Size0, Size1;
        public Color Color;
    }

    public readonly World World;
    public readonly Mode Mode;
    public readonly int Laps;
    public readonly List<Entrant> Entrants = [];
    /// <summary>local player's entrant, null in the menu demo</summary>
    public readonly int? Player;
    /// <summary>race clock: negative during the countdown</summary>
    public float Clock = -Countdown;
    public readonly List<RaceEvent> Events = [];
    public Camera3D Camera;
    public int CamMode;
    /// <summary>camera field of view at rest (degrees), from the settings</summary>
    public float Fov = 55f;
    /// <summary>labels of the camera and "back on the road" keys, for the HUD</summary>
    public (string camera, string respawn) KeyHints = ("C", "R");
    float camYaw;
    // demo camera: which car it follows and for how long
    int demoFocus;
    float demoTimer;
    float accumulator;
    readonly List<Particle> particles = [];
    readonly Queue<(Vector3 a, Vector3 b, Vector3 c, Vector3 d, float k)> skids = new();
    readonly int maxParticles;
    readonly Rng rng = new(0xBADC_0FFE);
    int lightsShown;

    /// <summary>gpu = false builds no meshes (self-test without a window).</summary>
    public Race(RaceSetup setup, bool gpu = true)
    {
        World = new World(setup.Map, setup.Quality, gpu);
        Mode = setup.Mode;
        Laps = setup.Laps;
        if (Mode == Mode.Training) Clock = 0f;
        var track = World.Track;
        for (int slot = 0; slot < setup.Entrants.Count; slot++)
        {
            var e = setup.Entrants[slot];
            var spec = Cars.Specs[e.Car];
            var handling = e.Driver == Driver.Player ? setup.Handling : new Handling();
            var p = Cars.BuildParams(spec, e.Levels, handling);
            var (idx, lane) = World.GridSlot(track, slot);
            var pos = track.Lateral(idx, lane);
            var car = new Car(pos, track.HeadingAt(idx), p.Clone());
            var tp = track.Locate(pos);
            float topKmh = 0.9f * MathF.Cbrt(p.Power / p.Drag) * 3.6f;
            Entrants.Add(new Entrant
            {
                Setup = e with { },
                Car = car,
                Ai = new AiDriver(e.Skill, lane * 0.4f),
                Tp = tp,
                LastCpIndex = idx,
                Net = e.Driver == Driver.Remote
                    ? new NetState { Pos = pos, Heading = track.HeadingAt(idx), Progress = tp.Index / (float)track.Len - 1f }
                    : null,
                TopKmh = topKmh,
            });
        }
        int pl = Entrants.FindIndex(x => x.Setup.Driver == Driver.Player);
        Player = pl >= 0 ? pl : null;
        camYaw = Entrants.Count > 0 ? Entrants[0].Car.Heading : 0f;
        // the demo camera starts behind the last car, where nothing blocks the view
        demoFocus = Math.Max(setup.Entrants.Count - 1, 0);
        maxParticles = new[] { 250, 500, 800 }[Math.Clamp(setup.Quality, 0, 2)];
    }

    public void Dispose() => World.Dispose();

    public int N => World.Track.Len;
    public bool Started => Clock >= 0f;

    /// <summary>Countdown lights lit (0..5) and whether they turned green.</summary>
    public (int lit, bool green) Lights()
    {
        if (Clock >= 0f) return (0, Clock < 1.5f);
        int lit = (int)MathF.Floor((Clock + Countdown) / 0.7f);
        return (Math.Min(lit, 5), false);
    }

    public bool AllFinished => Entrants.All(e => e.FinishTime.HasValue);
    public bool PlayerFinished => Player is int p && Entrants[p].FinishTime.HasValue;

    /// <summary>Entrant indices from first to last.</summary>
    public List<int> Standings()
    {
        int n = N;
        var order = Enumerable.Range(0, Entrants.Count).ToList();
        // a stable sort, like Rust's sort_by
        return order.OrderBy(i => i, Comparer<int>.Create((a, b) =>
        {
            var (ea, eb) = (Entrants[a], Entrants[b]);
            return (ea.FinishTime, eb.FinishTime) switch
            {
                (float ta, float tb) => ta.CompareTo(tb),
                (float, null) => -1,
                (null, float) => 1,
                _ => eb.Progress(n).CompareTo(ea.Progress(n)),
            };
        })).ToList();
    }

    public int PositionOf(int entrant)
    {
        int i = Standings().IndexOf(entrant);
        return Math.Max(i, 0) + 1;
    }

    /// <summary>Puts a car back on the road at its last checkpoint.</summary>
    public void Respawn(int i)
    {
        var e = Entrants[i];
        int idx = e.LastCpIndex % N;
        var pos = World.Track.Lateral(idx, e.Ai.Lane);
        e.Car = new Car(pos, World.Track.HeadingAt(idx), e.Car.P.Clone());
        e.Tp = World.Track.Locate(pos);
        e.LastSkid[0] = e.LastSkid[1] = null;
        e.Stuck = 0f;
    }

    // ---------------------------------------------------------------- update

    /// <summary>Advances the race by dt; playerInput drives the local player.</summary>
    public void Update(float dt, Input playerInput)
    {
        Events.Clear();
        dt = MathF.Min(dt, 0.1f);
        bool wasRunning = Started;
        Clock += dt;
        var (lit, _) = Lights();
        if (!Started && lit > lightsShown)
        {
            lightsShown = lit;
            Events.Add(new RaceEvent.Light(lit));
        }
        if (!wasRunning && Started) Events.Add(new RaceEvent.Go());

        // inputs: players, AI (once per frame), nothing before the start
        int n = N;
        var map = World.Map;
        var positions = Entrants.Select(e => e.Car.Pos).ToArray();
        for (int i = 0; i < Entrants.Count; i++)
        {
            var e = Entrants[i];
            bool finished = e.FinishTime.HasValue;
            switch (e.Setup.Driver)
            {
                case Driver.Player when Clock >= 0f && !finished:
                    e.Input = playerInput;
                    break;
                case Driver.Player when finished:
                    e.Input = new Input { Brake = 0.4f };
                    break;
                case Driver.Ai when Clock >= 0f:
                {
                    float grip = AiDriver.RoadGrip(e.Car.P, map.Road);
                    var near = new List<Vector2>();
                    for (int k = 0; k < positions.Length; k++)
                        if (k != i && Vector2.DistanceSquared(positions[k], e.Car.Pos) < 400f) near.Add(positions[k]);
                    var input = e.Ai.Drive(World.Track, e.Car, e.Tp, grip, near, dt);
                    if (finished) input.Throttle *= 0.5f;
                    e.Input = input;
                    break;
                }
                default:
                    e.Input = new Input { Handbrake = true };
                    break;
            }
        }

        // physics at a fixed step
        accumulator += dt;
        while (accumulator >= PhysicsDt)
        {
            foreach (var e in Entrants)
            {
                if (!e.IsLocal) continue;
                var surface = e.OffRoad ? map.OffRoad : map.Road;
                e.Car.Step(e.Input, surface, PhysicsDt);
            }
            accumulator -= PhysicsDt;
        }

        // remote cars: played InterpDelay in the past, between two known states
        foreach (var e in Entrants)
        {
            if (e.Net is not { } net || e.ClockOffset is not float offset) continue;
            var (target, h) = SampleRemote(e.Snaps, Clock - offset - InterpDelay);
            // a light easing hides the small corrections when a late state lands
            float k = 1f - MathF.Exp(-dt * 25f);
            e.Car.Pos += (target - e.Car.Pos) * k;
            if (Vector2.Distance(e.Car.Pos, target) > 12f) e.Car.Pos = target;
            e.Car.Heading += AiDriver.WrapAngle(h - e.Car.Heading) * k;
            e.Car.Vel = net.Vel;
            e.Car.YawRate = net.YawRate;
            e.Car.Steer = net.Steer;
            e.Car.RearSlide = net.Slide;
            e.Input.Brake = net.Braking ? 1f : 0f;
        }

        foreach (var e in Entrants)
        {
            e.Tp = World.Track.LocateNear(e.Car.Pos, e.Tp.Index);
            e.OffRoad = !World.Track.OnTrack(e.Tp);
        }

        CollideRails();
        CollideProps();
        CollideCars();
        if (Started) UpdateLaps(n);
        UpdateStuck(dt);
        UpdateBody(dt);
        UpdateEffects(dt);
        UpdateCamera(dt);
    }

    void UpdateLaps(int n)
    {
        float width = World.Track.Width;
        for (int i = 0; i < Entrants.Count; i++)
        {
            var e = Entrants[i];
            if (!e.IsLocal || e.FinishTime.HasValue) continue;
            int cpIndex = World.Track.CheckpointIndex(e.NextCp);
            int rel = (e.Tp.Index + n - cpIndex) % n;
            if (rel < 10 && e.Tp.Dist < width * 0.5f + 14f)
            {
                e.LastCpIndex = cpIndex;
                // training: checkpoints only say where "R" puts the car back
                if (Mode != Mode.Training && e.NextCp == 0)
                {
                    if (!e.Started) e.Started = true;
                    else
                    {
                        float lapTime = Clock - e.LapStart;
                        e.LapStart = Clock;
                        e.LapsDone++;
                        e.LastLap = lapTime;
                        bool best = e.BestLap is not float b || lapTime < b;
                        if (best) e.BestLap = lapTime;
                        Events.Add(new RaceEvent.Lap(i, lapTime, best));
                        if (e.LapsDone >= Laps)
                        {
                            e.FinishTime = Clock;
                            Events.Add(new RaceEvent.Finish(i, Clock));
                        }
                    }
                }
                e.NextCp = (e.NextCp + 1) % Track.Checkpoints;
            }
            var dir = World.Track.Dir[e.Tp.Index];
            e.WrongWay = e.Car.Speed > 4f && Vector2.Dot(V2.NormalizeOrZero(e.Car.Vel), dir) < -0.3f;
        }
    }

    /// <summary>AI cars that are stuck, lost or going the wrong way go back on the road.</summary>
    void UpdateStuck(float dt)
    {
        if (!Started) return;
        float width = World.Track.Width;
        for (int i = 0; i < Entrants.Count; i++)
        {
            var e = Entrants[i];
            if (e.Setup.Driver != Driver.Ai) continue;
            bool bad = e.Car.Speed < 2f || e.WrongWay || e.Tp.Dist > width * 0.5f + 20f;
            e.Stuck = bad ? e.Stuck + dt : 0f;
            if (e.Stuck > 3f) Respawn(i);
        }
    }

    // ---------------------------------------------------------------- collisions

    void CollideRails()
    {
        if (!World.Map.Barriers) return;
        float limit = World.Track.Width * 0.5f + World.RailGap - 1f;
        foreach (var e in Entrants)
        {
            if (!e.IsLocal) continue;
            float over = MathF.Abs(e.Tp.Offset) - limit;
            if (over <= 0f) continue;
            var nrm = World.Track.Normal[e.Tp.Index] * -MathF.Sign(e.Tp.Offset);
            e.Car.Pos += nrm * over;
            float vn = Vector2.Dot(e.Car.Vel, nrm);
            if (vn < 0f)
            {
                // bounce a little and scrape along the rail
                e.Car.Vel -= nrm * vn * 1.3f;
                e.Car.Vel *= 0.985f;
                e.Car.YawRate *= 0.7f;
                if (vn < -3f && e.Setup.Driver == Driver.Player) Events.Add(new RaceEvent.Hit(MathF.Min(-vn / 15f, 1f)));
            }
        }
    }

    void CollideProps()
    {
        foreach (var e in Entrants)
        {
            if (!e.IsLocal) continue;
            var f = e.Car.Forward;
            foreach (var p in World.Props)
            {
                if (p.Radius <= 0f || Vector2.DistanceSquared(p.Pos, e.Car.Pos) > 64f) continue;
                foreach (float k in (ReadOnlySpan<float>)[-1.4f, 0f, 1.4f])
                {
                    var c = e.Car.Pos + f * k;
                    var d = c - p.Pos;
                    float min = 1f + p.Radius;
                    float dist = d.Length();
                    if (dist < min && dist > 1e-4f)
                    {
                        var nrm = d / dist;
                        e.Car.Pos += nrm * (min - dist);
                        float vn = Vector2.Dot(e.Car.Vel, nrm);
                        if (vn < 0f)
                        {
                            e.Car.Vel -= nrm * vn * 1.35f;
                            e.Car.YawRate *= 0.5f;
                            if (vn < -3f && e.Setup.Driver == Driver.Player) Events.Add(new RaceEvent.Hit(MathF.Min(-vn / 15f, 1f)));
                        }
                    }
                }
            }
        }
    }

    /// <summary>Each car is three circles along its length; pairs push each other apart.</summary>
    void CollideCars()
    {
        int count = Entrants.Count;
        ReadOnlySpan<float> ks = [-1.4f, 0f, 1.4f];
        for (int a = 0; a < count; a++)
            for (int b = a + 1; b < count; b++)
            {
                Car ca = Entrants[a].Car, cb = Entrants[b].Car;
                Vector2 pa = ca.Pos, pb = cb.Pos;
                if (Vector2.DistanceSquared(pa, pb) > 49f) continue;
                Vector2 fa = ca.Forward, fb = cb.Forward;
                const float radius = 1f;
                Vector2 nrm = default;
                float pen = 0f;
                bool found = false;
                foreach (float ka in ks)
                    foreach (float kb in ks)
                    {
                        var d = (pa + fa * ka) - (pb + fb * kb);
                        float dist = d.Length();
                        float pn = radius * 2f - dist;
                        if (pn > 0f && dist > 1e-4f && (!found || pn > pen))
                        {
                            nrm = d / dist;
                            pen = pn;
                            found = true;
                        }
                    }
                if (!found) continue;
                bool la = Entrants[a].IsLocal, lb = Entrants[b].IsLocal;
                float ma = ca.P.Mass, mb = cb.P.Mass;
                // a remote car is moved by its own computer: treat it as very heavy here
                float wa, wb;
                if (la && lb) { wa = mb / (ma + mb); wb = ma / (ma + mb); }
                else if (la) { wa = 1f; wb = 0f; }
                else if (lb) { wa = 0f; wb = 1f; }
                else continue;
                ca.Pos += nrm * pen * wa;
                cb.Pos -= nrm * pen * wb;
                float rel = Vector2.Dot(ca.Vel - cb.Vel, nrm);
                if (rel < 0f)
                {
                    float j = -rel * 1.25f;
                    ca.Vel += nrm * j * wa;
                    cb.Vel -= nrm * j * wb;
                    float spin = MathF.Min(MathF.Abs(rel), 8f) * 0.06f;
                    ca.YawRate += spin * Sign(V2.PerpDot(fa, nrm)) * wa;
                    cb.YawRate -= spin * Sign(V2.PerpDot(fb, nrm)) * wb;
                    bool involvesPlayer = Player is int pl && (pl == a || pl == b);
                    if (involvesPlayer && rel < -2f) Events.Add(new RaceEvent.Hit(MathF.Min(-rel / 12f, 1f)));
                }
            }
    }

    /// <summary>Rust's signum: 1 for +0, -1 for -0 (never 0).</summary>
    static float Sign(float x) => float.IsNegative(x) ? -1f : 1f;

    // ---------------------------------------------------------------- effects

    void UpdateBody(float dt)
    {
        float k = 1f - MathF.Exp(-dt * 8f);
        foreach (var e in Entrants)
        {
            var spec = Cars.Specs[e.Setup.Car];
            var (vx, _) = e.Car.LocalVelocity();
            e.WheelSpin = (e.WheelSpin + vx / spec.WheelRadius * dt) % MathF.Tau;
            // body leans out of the turn and dives under braking
            e.Roll += (e.Car.AccelLat * spec.Roll - e.Roll) * k;
            e.Pitch += (-e.Car.AccelLong * spec.Roll * 0.8f - e.Pitch) * k;
        }
    }

    void UpdateEffects(float dt)
    {
        var map = World.Map;
        bool looseRoad = map.Road.Loose > 0.5f;
        foreach (var e in Entrants)
        {
            var spec = Cars.Specs[e.Setup.Car];
            var (w0, w1) = e.Car.RearWheels(spec.HalfTrack);
            Span<Vector2> wheels = [w0, w1];
            float speed = e.Car.Speed;
            float slide = Math.Clamp((e.Car.RearSlide - 1.5f) / 5f, 0f, 1f);
            float spin = MathF.Min(e.Car.Wheelspin, 1f);
            float intensity = speed > 1.5f || spin > 0.05f ? MathF.Min(slide + spin * 0.8f, 1f) : 0f;

            // skid marks on paved roads only
            for (int k = 0; k < 2; k++)
            {
                var w = wheels[k];
                if (intensity > 0.25f && !e.OffRoad && !looseRoad)
                {
                    if (e.LastSkid[k] is Vector2 last)
                    {
                        if (Vector2.Distance(last, w) > 0.4f)
                        {
                            var d = Vector2.Normalize(w - last);
                            var side = new Vector2(d.Y, -d.X) * 0.13f;
                            skids.Enqueue((To3(last - side, 0.03f), To3(last + side, 0.03f), To3(w + side, 0.03f), To3(w - side, 0.03f), intensity));
                            if (skids.Count > 3000) skids.Dequeue();
                            e.LastSkid[k] = w;
                        }
                    }
                    else e.LastSkid[k] = w;
                }
                else e.LastSkid[k] = null;
            }

            // tyre smoke, or dust on loose ground (always a little when fast)
            bool dusty = e.OffRoad || looseRoad;
            float rate = dusty ? MathF.Min(speed / 30f, 1f) * 18f + intensity * 30f : intensity * 45f;
            e.SmokeAcc += rate * dt;
            var color = World.DustColor(map, e.OffRoad);
            while (e.SmokeAcc >= 1f)
            {
                e.SmokeAcc -= 1f;
                foreach (var w in wheels)
                {
                    if (particles.Count >= maxParticles) break;
                    var r = rng;
                    float px = w.X + r.Range(-0.25f, 0.25f), pz = w.Y + r.Range(-0.25f, 0.25f);
                    float vx = e.Car.Vel.X * 0.2f + r.Range(-0.8f, 0.8f), vy = r.Range(0.4f, 1.2f), vz = e.Car.Vel.Y * 0.2f + r.Range(-0.8f, 0.8f);
                    float life = r.Range(1f, 2f), size1 = r.Range(2.6f, 4f);
                    particles.Add(new Particle { Pos = new(px, 0.3f, pz), Vel = new(vx, vy, vz), Life = life, Size0 = 0.5f, Size1 = size1, Color = color });
                }
            }
        }
        float damp = MathF.Exp(-1.6f * dt);
        for (int i = 0; i < particles.Count; i++)
        {
            var p = particles[i];
            p.Age += dt;
            p.Pos += p.Vel * dt;
            p.Vel *= damp;
            p.Vel.Y += 0.25f * dt;
            particles[i] = p;
        }
        particles.RemoveAll(p => p.Age >= p.Life);
    }

    /// <summary>Car the camera follows: the player, or in the demo a car that changes.</summary>
    public int Focus => Player ?? Math.Min(demoFocus, Math.Max(Entrants.Count - 1, 0));

    void UpdateCamera(float dt)
    {
        if (Player is null)
        {
            demoTimer += dt;
            if (demoTimer > 9f)
            {
                demoTimer = 0f;
                demoFocus = (demoFocus + 1) % Math.Max(Entrants.Count, 1);
                camYaw = Entrants[demoFocus].Car.Heading;
            }
        }
        var e = Entrants[Focus];
        var car = To3(e.Car.Pos, 0f);
        float speed = e.Car.Speed;
        float velHeading = speed > 3f ? MathF.Atan2(e.Car.Vel.X, e.Car.Vel.Y) : e.Car.Heading;
        float desired = e.Car.Heading + AiDriver.WrapAngle(velHeading - e.Car.Heading) * 0.55f;
        camYaw += AiDriver.WrapAngle(desired - camYaw) * (1f - MathF.Exp(-dt * 5f));
        var back = new Vector3(MathF.Sin(camYaw), 0f, MathF.Cos(camYaw));
        var fwd = To3(e.Car.Forward, 0f);
        float fov = Fov + MathF.Min(speed * 3.6f * 0.05f, 14f);
        float tall = Cars.Specs[e.Setup.Car].Model.Deck();
        int mode = Player is null ? 1 : CamMode;
        var (position, target) = mode switch
        {
            0 => (car - back * 7.5f + Vector3.UnitY * (2.3f + tall), car + back * 3f + Vector3.UnitY * 1f),
            1 => (car - back * 12f + Vector3.UnitY * (4f + tall), car + back * 3f + Vector3.UnitY * 1.2f),
            _ => (car + fwd * 0.4f + Vector3.UnitY * (tall + 0.35f), car + fwd * 10f + Vector3.UnitY * (tall * 0.8f)),
        };
        Camera = new Camera3D { Position = position, Target = target, Up = Vector3.UnitY, FovY = fov, Projection = CameraProjection.Perspective };
    }

    // ---------------------------------------------------------------- network

    Entrant? RemoteById(byte netId) => Entrants.Find(e => e.Setup.NetId == netId && e.Setup.Driver == Driver.Remote);

    /// <summary>Applies a state received for a remote car.</summary>
    public void ApplyRemote(byte netId, NetState s)
    {
        if (RemoteById(netId) is not { } e) return;
        // how far behind the sender this computer's clock runs, transit included:
        // the lowest value seen (the least delayed state), drifting up slowly
        float sample = Clock - s.Ts;
        e.ClockOffset = e.ClockOffset is float o && sample >= o ? o + (sample - o) * 0.02f : sample;
        // the sender's clock went back (a new race): start over
        if (e.Snaps.Count > 0 && s.Ts <= e.Snaps[^1].Ts) e.Snaps.Clear();
        e.Snaps.Add(s);
        if (e.Snaps.Count > SnapsKept) e.Snaps.RemoveRange(0, e.Snaps.Count - SnapsKept);
        e.Net = s;
    }

    /// <summary>The host's official finish time for a player, this computer's player included:
    /// it replaces the time measured here.</summary>
    public void ConfirmFinish(byte netId, float time)
    {
        var e = Entrants.Find(e => e.Setup.NetId == netId && e.Setup.Driver is Driver.Remote or Driver.Player);
        if (e is not null)
        {
            e.FinishTime = time;
            if (e.Net is { } net)
            {
                net.Progress = Laps + 0.01f;
                e.Net = net;
            }
        }
    }

    /// <summary>Removes a player who left: they stay in the list, ranked last.</summary>
    public void RemoteLeft(byte netId)
    {
        if (RemoteById(netId) is not { } e) return;
        if (e.Net is { } net)
        {
            net.Progress = -10f;
            net.Vel = Vector2.Zero;
            e.Net = net;
        }
        // the car stops where it was last seen
        if (e.Snaps.Count > 0) e.Snaps[^1] = e.Snaps[^1] with { Vel = Vector2.Zero, YawRate = 0f };
        e.Setup.Name = $"{e.Setup.Name} (parti)";
        e.FinishTime ??= float.MaxValue;
    }

    public NetState? LocalState()
    {
        if (Player is not int p) return null;
        var e = Entrants[p];
        return new NetState
        {
            Pos = e.Car.Pos, Vel = e.Car.Vel, Heading = e.Car.Heading, YawRate = e.Car.YawRate,
            Steer = e.Car.Steer, Braking = e.Input.Brake > 0.1f || e.Input.Handbrake,
            Slide = e.Car.RearSlide, Progress = e.Progress(N), Ts = Clock,
        };
    }

    /// <summary>Remote cars are shown this far in the past (seconds), between two known states.</summary>
    public const float InterpDelay = 0.1f;
    /// <summary>When states stop coming, a remote car goes on in a straight line this long at most.</summary>
    public const float MaxExtrapolation = 0.3f;
    /// <summary>States kept per remote car (a bit more than a second at 20 a second).</summary>
    const int SnapsKept = 24;

    /// <summary>Where a remote car is at the sender's time t, from its states (oldest
    /// first): between two states a cubic curve that matches both speeds, after
    /// the last one a straight line for MaxExtrapolation at most. A jump (back
    /// on the road) is not smoothed. Returns the position and the heading.</summary>
    public static (Vector2 pos, float heading) SampleRemote(List<NetState> snaps, float t)
    {
        if (snaps.Count == 0) return (Vector2.Zero, 0f);
        var first = snaps[0];
        var last = snaps[^1];
        if (t <= first.Ts) return (first.Pos, first.Heading);
        if (t >= last.Ts)
        {
            float a = MathF.Min(t - last.Ts, MaxExtrapolation);
            return (last.Pos + last.Vel * a, last.Heading + last.YawRate * a);
        }
        int k = snaps.FindLastIndex(x => x.Ts <= t);
        if (k < 0) k = 0;
        var s0 = snaps[k];
        var s1 = snaps[Math.Min(k + 1, snaps.Count - 1)];
        float h = s1.Ts - s0.Ts;
        if (h < 1e-4f) return (s1.Pos, s1.Heading);
        float fastest = MathF.Max(s0.Vel.Length(), s1.Vel.Length());
        if (Vector2.Distance(s0.Pos, s1.Pos) > fastest * h * 2f + 8f) return (s0.Pos, s0.Heading);
        float u = (t - s0.Ts) / h;
        float u2 = u * u, u3 = u * u * u;
        var pos = s0.Pos * (2f * u3 - 3f * u2 + 1f) + s0.Vel * (h * (u3 - 2f * u2 + u)) + s1.Pos * (3f * u2 - 2f * u3) + s1.Vel * (h * (u3 - u2));
        return (pos, s0.Heading + AiDriver.WrapAngle(s1.Heading - s0.Heading) * u);
    }

    // ---------------------------------------------------------------- draw

    public void Draw(Billboards glows, Texture2D sprite)
    {
        Gfx.Light = World.Light;
        ClearBackground(World.Horizon());
        Rlgl.SetClipPlanes(0.3, 3000.0);
        BeginMode3D(Camera);
        Rlgl.DisableBackfaceCulling();
        var cam = Camera.Position;
        World.DrawSky(cam);
        World.DrawStatic(glows, cam);
        Begin();
        foreach (var (a, b, c, d, k) in skids) Quad(a, b, c, d, Rgba(0.05f, 0.05f, 0.06f, 0.5f * k));
        var (lit, green) = Lights();
        World.DrawGantry(lit, green);
        bool night = World.Map.Night;
        foreach (var e in Entrants)
        {
            if (Vector2.DistanceSquared(e.Car.Pos, new Vector2(cam.X, cam.Z)) > 700f * 700f) continue;
            World.DrawCar(glows, Cars.Specs[e.Setup.Car], e.Setup.Paint, e.Pose(), night);
        }
        End();
        Rlgl.DrawRenderBatchActive();
        World.EndFog();
        foreach (var p in particles)
        {
            float t = p.Age / p.Life;
            float s = p.Size0 + (p.Size1 - p.Size0) * t;
            glows.Push(p.Pos, s, WithAlpha(p.Color, p.Color.A / 255f * (1f - t)));
        }
        Rlgl.DisableDepthMask();
        glows.Draw(Camera, sprite);
        Rlgl.DrawRenderBatchActive();
        Rlgl.EnableDepthMask();
        Rlgl.EnableBackfaceCulling();
        EndMode3D();
    }

    /// <summary>Gear (1..6) and rev bar (0..1) shown on the speedometer.</summary>
    public static (int gear, float rpm) GearAndRpm(float kmh, float topKmh, float wheelspin)
    {
        ReadOnlySpan<float> tops = [0.19f, 0.33f, 0.48f, 0.63f, 0.80f, 1.05f];
        float lo = 0f;
        for (int i = 0; i < tops.Length; i++)
        {
            float top = tops[i] * topKmh;
            if (kmh < top || i == tops.Length - 1)
            {
                float f = Math.Clamp((kmh - lo * 0.6f) / (top - lo * 0.6f), 0f, 1f);
                return (i + 1, MathF.Min(f + wheelspin * 0.35f, 1f));
            }
            lo = top;
        }
        return (1, 0f);
    }
}

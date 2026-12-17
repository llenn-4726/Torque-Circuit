// One race: the grid (standing or rolling start), the countdown, physics for
// every car on the grip of the weather, laps, sectors and checkpoints,
// standings, timed races, collisions (cars, scenery, guard rails), smoke,
// dust, spray and skid marks, the ghost, the replay and the camera.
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

/// <summary>Who takes part, as chosen in the menus or the online lobby.
/// Tune: chassis preparation (Cars.Tunes); Style: AI personality (AiDriver.Styles).</summary>
public sealed record EntrantSetup(string Name, int Car, int Paint, int[] Levels, Driver Driver, float Skill, byte NetId, int Tune = 0, int Style = 0)
{
    public string Name { get; set; } = Name;
}

/// <summary>The race setup options besides the circuit, the cars and the length.</summary>
public record struct RaceOptions
{
    public Layout Layout;
    /// <summary>index in Race.Weathers</summary>
    public int Weather;
    /// <summary>a rolling start behind a speed limit instead of a standing start</summary>
    public bool Rolling;
    /// <summary>cars hit each other (else they drive through)</summary>
    public bool Collisions;
    /// <summary>&gt; 0: a timed race of this many minutes (plus the lap the leader is on)</summary>
    public int Minutes;
    /// <summary>assists: braking hints, anti-lock brakes, traction control</summary>
    public bool Markers, Abs, Tc;
    /// <summary>time trial: race against the ghost of the record lap</summary>
    public bool Ghost;

    public RaceOptions() { Collisions = true; Ghost = true; }
}

/// <summary>Track conditions: rain falling, water on the road, the racing line that
/// dries first, and rubber laid down by the cars.</summary>
public struct Weather
{
    public int Kind;
    /// <summary>0..1, rain falling now</summary>
    public float Rain;
    /// <summary>0..1, water on the road</summary>
    public float Wet;
    /// <summary>0..1, how much drier the racing line is than the rest</summary>
    public float LineDry;
    /// <summary>0..1, rubber on the racing line (laps driven)</summary>
    public float Rubber;

    public Weather(int kind)
    {
        Kind = Math.Clamp(kind, 0, Race.Weathers.Length - 1);
        Rain = RainAt(Kind, 0f);
        Wet = new[] { 0f, 0.6f, 0.9f, 0f }[Kind];
    }

    /// <summary>Rain falling at race time t: none, none, steady, or a shower every
    /// 5 minutes (it starts after about a minute and lasts two).</summary>
    public static float RainAt(int kind, float t) => kind switch
    {
        2 => 1f,
        3 => Math.Clamp(1.8f * MathF.Sin(MathF.Tau * (MathF.Max(t, 0f) - 40f) / 300f) - 0.5f, 0f, 1f),
        _ => 0f,
    };

    /// <summary>The road gets wet in about 25 s of rain and dries in about 3 minutes;
    /// the racing line dries first, rain washes the rubber away.</summary>
    public void Update(float clock, float dt)
    {
        Rain = RainAt(Kind, clock);
        if (Rain > Wet) Wet += (Rain - Wet) * MathF.Min(dt / 25f, 1f);
        else Wet = MathF.Max(Wet - dt / 200f, Rain);
        if (Rain < 0.3f && Wet > 0f) LineDry = MathF.Min(LineDry + dt / 60f, 0.6f);
        else if (Rain >= 0.3f) LineDry = MathF.Max(LineDry - dt / 20f, 0f);
        Rubber = MathF.Max(Rubber - dt * 0.01f * Rain, 0f);
    }

    /// <summary>Grip factor on the road: water takes up to 28 % (15 % on a loose road),
    /// rubber gives up to 3 % on the line, loose gravel off the line takes 6 %.</summary>
    public readonly float Grip(bool nearLine, bool loose)
    {
        float water = nearLine ? Wet * (1f - LineDry) : Wet;
        float g = 1f - water * (loose ? 0.15f : 0.28f);
        if (nearLine) g *= 1f + 0.03f * Rubber;
        else if (loose) g *= 0.94f;
        return g;
    }

    /// <summary>Off the road: wet grass is slippery.</summary>
    public readonly float OffGrip() => 1f - 0.25f * Wet;
}

/// <summary>What the braking hint shows: the next corner. Dist: metres to the apex;
/// Kmh: speed to take it at; BrakeIn: metres before braking must start (&lt;= 0: brake now).</summary>
public readonly record struct CornerHint(float Dist, float Kmh, bool Left, float BrakeIn);

public sealed class RaceSetup
{
    public int Map, Laps;
    public Mode Mode;
    public List<EntrantSetup> Entrants = [];
    public Handling Handling = new();
    public int Quality;
    public RaceOptions Opts = new();
    /// <summary>time trial: the record lap to race against</summary>
    public Ghost? Ghost;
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
    /// <summary>the ground under the car: (height, pitch, roll), see Track.Tilt</summary>
    public (float y, float pitch, float roll) Ground;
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
        Y = Ground.y, GroundPitch = Ground.pitch, GroundRoll = Ground.roll,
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
    public static readonly int[] Prizes = [1500, 1000, 700, 450, 300, 200];
    /// <summary>Weather choices, in the order of RaceOptions.Weather.</summary>
    public static readonly string[] Weathers = ["Sec", "Humide", "Pluie", "Variable"];
    /// <summary>Rolling start: speed limit of the formation before the lights go out (m/s).</summary>
    public const float RollingSpeed = 16f;
    /// <summary>Rolling start: the grid stands this much further back (m).</summary>
    public const float RollingBack = 70f;
    /// <summary>A lap is timed in three sectors, at the thirds of the track.</summary>
    public const int Sectors = 3;
    /// <summary>A car this close to the racing line (m) drives on the rubbered, drier line.</summary>
    public const float LineWidth = 2f;

    /// <summary>Surface s with its grip scaled.</summary>
    static Surface Scaled(Surface s, float k) => s with { Grip = s.Grip * k };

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
    public readonly RaceOptions Opts;
    public Weather Weather;
    /// <summary>racing line offset at each segment</summary>
    readonly float[] line;
    /// <summary>the corners: (apex index, radius m, turns left)</summary>
    readonly List<(int apex, float radius, bool left)> corners;
    /// <summary>timed race: the leader crossed the line after the time ran out</summary>
    public bool Flag;
    /// <summary>every car, 20 times a second, for the replay</summary>
    public readonly Recording Recording = new();
    float recNext;
    /// <summary>the player's lap in progress, and its sectors</summary>
    readonly LapRecorder lapRec = new();
    public float?[] SectorTimes = new float?[Sectors];
    public float?[] LastSectors = new float?[Sectors];
    public readonly float?[] BestSectors = new float?[Sectors];
    /// <summary>the record lap's ghost, and the best lap of this session</summary>
    public Ghost? RecordGhost, SessionGhost;
    /// <summary>the player's lap just completed (the app keeps it if it is a record)</summary>
    public Ghost? Completed;
    /// <summary>replay: time from the start of the recording, and the car followed</summary>
    public float? Replay;
    public int ReplayFocus;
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
        World = new World(setup.Map, setup.Opts.Layout, setup.Quality, gpu);
        Mode = setup.Mode;
        Laps = setup.Laps;
        Opts = setup.Opts;
        Weather = new Weather(setup.Opts.Weather);
        RecordGhost = setup.Ghost;
        if (Mode == Mode.Training) Clock = 0f;
        var track = World.Track;
        int n = track.Len;
        float seg = track.Length / n;
        int rollingBack = Opts.Rolling ? (int)AiDriver.RoundAway(RollingBack / seg) : 0;
        for (int slot = 0; slot < setup.Entrants.Count; slot++)
        {
            var e = setup.Entrants[slot];
            var spec = Cars.Specs[e.Car];
            var handling = e.Driver == Driver.Player ? setup.Handling : new Handling();
            var p = Cars.BuildTuned(spec, e.Levels, e.Tune, handling);
            var (idx, lane) = World.GridSlot(track, slot);
            idx = (idx + n - rollingBack) % n;
            var pos = track.Lateral(idx, lane);
            // the AI brakes like a driver with anti-lock brakes; the player only with the assist
            var car = new Car(pos, track.HeadingAt(idx), p.Clone()) { Abs = e.Driver != Driver.Player || Opts.Abs };
            if (Opts.Rolling) car.Vel = car.Forward * RollingSpeed * 0.8f;
            var tp = track.Locate(pos);
            float topKmh = 0.9f * MathF.Cbrt(p.Power / p.Drag) * 3.6f;
            Entrants.Add(new Entrant
            {
                Setup = e with { },
                Car = car,
                Ai = new AiDriver(e.Skill, lane * 0.4f).WithStyle(e.Style),
                Tp = tp,
                Ground = track.Tilt(pos, track.HeadingAt(idx), tp),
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
        line = track.RacingLine();
        corners = track.Corners(0.03f).Select(c => (c.apex, 2f * seg / MathF.Max(MathF.Abs(c.turn), 1e-4f), c.turn < 0f)).ToList();
        Recording.Start = Clock;
        recNext = Clock;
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
        e.Car = new Car(pos, World.Track.HeadingAt(idx), e.Car.P.Clone()) { Abs = e.Car.Abs };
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
        // (a rolling start drives behind a speed limit)
        int n = N;
        var map = World.Map;
        var positions = Entrants.Select(e => e.Car.Pos).ToArray();
        bool rolling = Opts.Rolling && Clock < 0f;
        bool moving = Clock >= 0f || rolling;
        bool loose = map.Road.Loose > 0.5f;
        Weather.Update(MathF.Max(Clock, 0f), dt);
        var aiRoad = Scaled(map.Road, Weather.Grip(true, loose));
        for (int i = 0; i < Entrants.Count; i++)
        {
            var e = Entrants[i];
            bool finished = e.FinishTime.HasValue;
            switch (e.Setup.Driver)
            {
                case Driver.Player when moving && !finished:
                {
                    var input = playerInput;
                    // traction control eases off when the wheels spin (ABS is in the car: Car.Abs)
                    if (Opts.Tc && input.Throttle > 0f && e.Car.Wheelspin > 0.15f)
                        input.Throttle *= Math.Clamp(1f - (e.Car.Wheelspin - 0.15f) * 3f, 0.3f, 1f);
                    e.Input = input;
                    break;
                }
                case Driver.Player when finished:
                    e.Input = new Input { Brake = 0.4f };
                    break;
                case Driver.Ai when moving:
                {
                    float grip = AiDriver.RoadGrip(e.Car.P, aiRoad);
                    var near = new List<Vector2>();
                    for (int k = 0; k < positions.Length; k++)
                        if (k != i && Vector2.DistanceSquared(positions[k], e.Car.Pos) < 625f) near.Add(positions[k]);
                    var input = e.Ai.Drive(World.Track, e.Car, e.Tp, grip, near, dt);
                    if (finished) input.Throttle *= 0.5f;
                    e.Input = input;
                    break;
                }
                default:
                    e.Input = new Input { Handbrake = true };
                    break;
            }
            if (rolling && e.Car.Speed > RollingSpeed)
            {
                e.Input.Throttle = 0f;
                e.Input.Brake = MathF.Max(e.Input.Brake, 0.2f);
            }
        }

        // physics at a fixed step, each car on the grip of where it is
        var surfaces = new Surface[Entrants.Count];
        for (int i = 0; i < Entrants.Count; i++)
        {
            var e = Entrants[i];
            if (e.OffRoad) surfaces[i] = Scaled(map.OffRoad, Weather.OffGrip());
            else
            {
                bool near = MathF.Abs(e.Tp.Offset - line[e.Tp.Index % n]) < LineWidth;
                surfaces[i] = Scaled(map.Road, Weather.Grip(near, loose));
            }
        }
        // on hills gravity pulls each car down the slope it is on
        foreach (var e in Entrants) e.Car.Slope = World.Track.Slope(e.Car.Pos, e.Tp);
        accumulator += dt;
        while (accumulator >= PhysicsDt)
        {
            for (int i = 0; i < Entrants.Count; i++)
            {
                var e = Entrants[i];
                if (!e.IsLocal) continue;
                e.Car.Step(e.Input, surfaces[i], PhysicsDt);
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
            e.Ground = World.Track.Tilt(e.Car.Pos, e.Car.Heading, e.Tp);
        }

        CollideRails();
        CollideProps();
        if (Opts.Collisions) CollideCars();
        if (Started) UpdateLaps(n);
        UpdateStuck(dt);
        UpdateBody(dt);
        UpdateEffects(dt);
        UpdateCamera(dt);
        World.Overcast = MathF.Min(Weather.Rain * 0.85f + Weather.Wet * 0.15f, 1f);
        Record();
    }

    /// <summary>Samples every car for the replay, and the player's lap for its ghost and sectors.</summary>
    void Record()
    {
        if (Player is not int p) return;
        while (Clock >= recNext && Recording.Duration < Ghost.MaxRecording)
        {
            Recording.Frames.Add(Entrants.Select(e => new Frame
            {
                Pos = e.Car.Pos, Heading = e.Car.Heading, Steer = e.Car.Steer, Roll = e.Roll, Pitch = e.Pitch,
                Speed = e.Car.LocalVelocity().vx, Braking = e.Input.Brake > 0.1f || e.Input.Handbrake,
            }).ToArray());
            recNext += Ghost.SampleEvery;
        }
        var me = Entrants[p];
        if (me.Started && !me.FinishTime.HasValue && Mode != Mode.Training)
        {
            float t = Clock - me.LapStart;
            lapRec.Push(t, me.Tp.Index, me.Car.Pos, me.Car.Heading, me.Car.Steer);
            int n = N;
            for (int k = 0; k < Sectors - 1; k++)
            {
                if (SectorTimes[k].HasValue) continue;
                int at_i = (k + 1) * n / Sectors;
                float at = at_i < lapRec.Splits.Count ? lapRec.Splits[at_i] : -1f;
                if (at >= 0f)
                {
                    float before = k == 0 ? 0f : MathF.Max(lapRec.Splits[k * n / Sectors], 0f);
                    SectorTimes[k] = at - before;
                }
            }
        }
    }

    /// <summary>The ghost to beat: the faster of the record lap and the session's best.</summary>
    public Ghost? Reference() => (RecordGhost, SessionGhost) switch
    {
        ({ } a, { } b) => b.Lap < a.Lap ? b : a,
        (var a, var b) => a ?? b,
    };

    /// <summary>Sector times of a ghost lap.</summary>
    public float?[] GhostSectors(Ghost g)
    {
        int n = N;
        var res = new float?[Sectors];
        float before = 0f;
        for (int k = 0; k < Sectors; k++)
        {
            int i = (k + 1) * n / Sectors;
            float at = k == Sectors - 1 ? g.Lap : i < g.Splits.Count ? g.Splits[i] : -1f;
            if (at < 0f) return res;
            res[k] = at - before;
            before = at;
        }
        return res;
    }

    /// <summary>Live gap to the reference lap (s): &lt; 0 when ahead of it.</summary>
    public float? LiveDelta()
    {
        if (Player is not int p) return null;
        var e = Entrants[p];
        if (!e.Started || e.FinishTime.HasValue || Mode == Mode.Training) return null;
        if (Reference()?.TimeAt(e.Tp.Index, e.Tp.T) is not float at) return null;
        return Clock - e.LapStart - at;
    }

    /// <summary>Where the time trial ghost is now: its pose, car and paint.</summary>
    public (CarPose pose, int car, int paint)? GhostPose()
    {
        if (Mode != Mode.TimeTrial || !Opts.Ghost || Replay.HasValue || Player is not int p) return null;
        var e = Entrants[p];
        if (!e.Started || e.FinishTime.HasValue) return null;
        if (Reference() is not { } g || g.PoseAt(Clock - e.LapStart) is not { } at) return null;
        var track = World.Track;
        var (y, gp, gr) = track.Tilt(at.pos, at.heading, track.LocateNear(at.pos, e.Tp.Index));
        return (new CarPose { Pos = at.pos, Heading = at.heading, Steer = at.steer, Y = y, GroundPitch = gp, GroundRoll = gr }, g.Car, g.Paint);
    }

    /// <summary>The next corner ahead of the player, for the braking hint.</summary>
    public CornerHint? NextCorner()
    {
        if (Player is not int p) return null;
        var e = Entrants[p];
        int n = N;
        float seg = World.Track.Length / n;
        (int apex, float radius, bool left)? found = null;
        int bestAhead = int.MaxValue;
        foreach (var c in corners)
        {
            int ahead = (c.apex + n - e.Tp.Index) % n;
            if (ahead > 0 && ahead * seg < 320f && ahead < bestAhead)
            {
                bestAhead = ahead;
                found = c;
            }
        }
        if (found is not { } fc) return null;
        float dist = ((fc.apex + n - e.Tp.Index) % n) * seg - e.Tp.T * seg;
        bool loose = World.Map.Road.Loose > 0.5f;
        var road = Scaled(World.Map.Road, Weather.Grip(true, loose));
        float grip = AiDriver.RoadGrip(e.Car.P, road);
        float vc = MathF.Min(MathF.Sqrt(grip * 9.81f * fc.radius * 0.9f), 80f);
        float brakeG = e.Car.P.BrakeForce / (e.Car.P.Mass * 9.81f);
        float decel = 0.75f * MathF.Min(grip, brakeG) * 9.81f;
        float v = e.Car.Speed;
        float need = MathF.Max((v * v - vc * vc) / (2f * decel), 0f);
        // braking ends a little before the apex, where the turn starts
        float entry = MathF.Max(dist - fc.radius * 0.3f, 0f);
        return new CornerHint(dist, vc * 3.6f, fc.left, entry - need);
    }

    // ---------------------------------------------------------------- replay

    /// <summary>Switches to playing the recording back from its start.</summary>
    public void StartReplay()
    {
        Replay = 0f;
        ReplayFocus = Player ?? 0;
        particles.Clear();
    }

    /// <summary>Moves every car to the replay time (advanced by the caller); dt is the
    /// playback step, for the wheels and the camera.</summary>
    public void ReplayUpdate(float dt)
    {
        if (Replay is not float t0) return;
        float t = Math.Clamp(t0, 0f, Recording.Duration);
        Replay = t;
        Clock = Recording.Start + t;
        for (int i = 0; i < Entrants.Count; i++)
        {
            if (Recording.FrameAt(t, i) is not { } f) continue;
            var spec = Cars.Specs[Entrants[i].Setup.Car];
            var e = Entrants[i];
            e.Car.Pos = f.Pos;
            e.Car.Heading = f.Heading;
            e.Car.Steer = f.Steer;
            e.Car.Vel = new Vector2(MathF.Sin(f.Heading), MathF.Cos(f.Heading)) * f.Speed;
            e.Roll = f.Roll;
            e.Pitch = f.Pitch;
            e.WheelSpin = (e.WheelSpin + f.Speed / spec.WheelRadius * dt) % MathF.Tau;
            e.Input.Brake = f.Braking ? 1f : 0f;
            e.Tp = World.Track.LocateNear(e.Car.Pos, e.Tp.Index);
            e.Ground = World.Track.Tilt(e.Car.Pos, e.Car.Heading, e.Tp);
        }
        UpdateCamera(MathF.Min(MathF.Abs(dt), 0.1f));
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
                // training: checkpoints only say where "R" puts the car back
                bool crossing = Mode != Mode.Training && e.NextCp == 0;
                e.LastCpIndex = cpIndex;
                e.NextCp = (e.NextCp + 1) % Track.Checkpoints;
                if (crossing) CrossLine(i, n);
            }
            var dir = World.Track.Dir[e.Tp.Index];
            e.WrongWay = e.Car.Speed > 4f && Vector2.Dot(V2.NormalizeOrZero(e.Car.Vel), dir) < -0.3f;
        }
    }

    /// <summary>Car i crossed the line: a lap, maybe the finish, the player's ghost and sectors.</summary>
    void CrossLine(int i, int n)
    {
        bool mine = Player == i;
        var e = Entrants[i];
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
            if (mine)
            {
                var g = lapRec.Finish(e.Setup.Car, e.Setup.Paint, lapTime);
                // the last sector, then the session's best sectors
                int bi = (Sectors - 1) * n / Sectors;
                float before = bi < g.Splits.Count ? g.Splits[bi] : -1f;
                if (before >= 0f) SectorTimes[Sectors - 1] = lapTime - before;
                for (int k = 0; k < Sectors; k++)
                    if (SectorTimes[k] is float t && (BestSectors[k] is not float bs || t < bs)) BestSectors[k] = t;
                LastSectors = (float?[])SectorTimes.Clone();
                if (best) SessionGhost = g;
                Completed = g;
            }
            // a timed race ends when the leader crosses the line after the time
            // is up; then everybody finishes at the line
            bool done;
            if (Opts.Minutes > 0)
            {
                // ranked with the lap just counted (its progress is near 0 right after the line)
                bool leader = Standings()[0] == i;
                bool timeUp = Clock >= Opts.Minutes * 60f;
                done = Flag || (timeUp && leader);
            }
            else done = e.LapsDone >= Laps;
            if (done)
            {
                Flag = true;
                e.FinishTime = Clock;
                Events.Add(new RaceEvent.Finish(i, Clock));
            }
        }
        if (mine && !e.FinishTime.HasValue)
        {
            lapRec.Start(n);
            SectorTimes = new float?[Sectors];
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
                            // the road under the wheels, from the car's height and the slope
                            float Y(Vector2 q) => e.Ground.y + Vector2.Dot(e.Car.Slope, q - e.Car.Pos) + 0.03f;
                            skids.Enqueue((To3(last - side, Y(last)), To3(last + side, Y(last)), To3(w + side, Y(w)), To3(w - side, Y(w)), intensity));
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
            // spray behind the wheels on a wet road
            bool spray = !dusty && Weather.Wet > 0.15f && speed > 8f;
            float rate = dusty ? MathF.Min(speed / 30f, 1f) * 18f + intensity * 30f
                : spray ? intensity * 45f + Weather.Wet * MathF.Min(speed / 25f, 1f) * 14f
                : intensity * 45f;
            e.SmokeAcc += rate * dt;
            var color = spray ? Rgba(0.78f, 0.8f, 0.84f, 0.32f) : World.DustColor(map, e.OffRoad);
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
                    particles.Add(new Particle { Pos = new(px, e.Ground.y + 0.3f, pz), Vel = new(vx, vy, vz), Life = life, Size0 = 0.5f, Size1 = size1, Color = color });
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
    public int Focus => Replay.HasValue
        ? Math.Min(ReplayFocus, Math.Max(Entrants.Count - 1, 0))
        : Player ?? Math.Min(demoFocus, Math.Max(Entrants.Count - 1, 0));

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
        var car = To3(e.Car.Pos, e.Ground.y);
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
        World.DrawStatic(glows, Camera);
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
        // braking hint: a band across the road where braking must start
        if (Opts.Markers && !Replay.HasValue && NextCorner() is { } h && Player is int pl)
        {
            var tp = Entrants[pl].Tp;
            float seg = World.Track.Length / N;
            if (h.BrakeIn > 0f && h.BrakeIn < 200f)
            {
                int i = tp.Index + (int)AiDriver.RoundAway((h.BrakeIn + tp.T * seg) / seg);
                float half = World.Track.Width * 0.5f;
                var c = h.BrakeIn < 40f ? Rgba(1f, 0.2f, 0.15f, 0.55f) : Rgba(1f, 0.8f, 0.1f, 0.45f);
                var tr = World.Track;
                float hi = tr.Height[((i % N) + N) % N] + 0.05f, hj = tr.Height[(((i + 1) % N) + N) % N] + 0.05f;
                Quad(To3(tr.Lateral(i, half), hi), To3(tr.Lateral(i + 1, half), hj), To3(tr.Lateral(i + 1, -half), hj), To3(tr.Lateral(i, -half), hi), c);
            }
        }
        // the ghost: see-through, drawn last
        if (GhostPose() is { } gp)
        {
            Gfx.Fade = 0.35f;
            World.DrawCar(null, Cars.Specs[gp.car], gp.paint, gp.pose, night);
            Gfx.Fade = 1f;
        }
        // rain: streaks that fall around the camera
        if (Weather.Rain > 0.02f)
        {
            int count = (int)(Weather.Rain * 700f);
            var r = new Rng(0x0BAD_5EED);
            var look = Camera.Target - cam;
            var right = new Vector3(look.Z, 0f, -look.X);
            right = right.LengthSquared() > 0f ? Vector3.Normalize(right) * 0.025f : Vector3.Zero;
            var col = Rgba(0.75f, 0.8f, 0.9f, 0.35f);
            for (int k = 0; k < count; k++)
            {
                float x = r.Range(-28f, 28f), z = r.Range(-28f, 28f), speed = r.Range(14f, 20f), phase = r.Range(0f, 20f);
                float y = 14f - (((Clock * speed + phase) % 20f) + 20f) % 20f;
                var top = cam + new Vector3(x, y, z);
                var bottom = top - new Vector3(0f, 0.7f, 0f);
                Quad(top - right, top + right, bottom + right, bottom - right, col);
            }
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

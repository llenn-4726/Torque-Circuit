// The three cars, their upgrades, their 3D models (as data) and their stats.
// Port twin: ../rust/src/cars.rs (keep the tables identical).

using System.Numerics;

namespace TorqueCircuit;

/// <summary>Which colour a model part takes.</summary>
public enum Role { Paint, Dark, Glass, Chrome, Stripe, Head, Tail }

/// <summary>One box of a car model, in car space (x = left, y = up, z = forward).</summary>
public readonly record struct ModelBox(Vector3 Center, Vector3 Size, Role Role);

/// <summary>One cross-section of a lofted car shape, in car space: on each side three
/// points, from the sill (0) by the shoulder (1) to the edge of the top (2);
/// Y heights, W half widths.</summary>
public readonly record struct Station(float Z, Vector3 Y, Vector3 W)
{
    public float Yat(int j) => j == 0 ? Y.X : j == 1 ? Y.Y : Y.Z;
    public float Wat(int j) => j == 0 ? W.X : j == 1 ? W.Y : W.Z;
}

/// <summary>A car's look: a body and a cabin lofted through cross-sections (front to
/// back), boxes for the lamps and the trim, and the wheel style. The
/// proportions follow real cars of each class (no real model is copied).</summary>
public sealed class CarModel
{
    public required Station[] Body;
    /// <summary>sides in glass up to the shoulder, then the roof rail; the top in glass where it is steep</summary>
    public required Station[] Cabin;
    public required ModelBox[] Details;
    /// <summary>two stripes along the top: from this offset to that one on each side of the middle</summary>
    public (float inner, float outer)? Stripes;
    /// <summary>door cuts on the body sides (z)</summary>
    public required float[] Seams;
    /// <summary>pillars across the side windows (z)</summary>
    public required float[] Pillars;
    public Role Pillar;
    public int Spokes;
    public Role Rim;
    /// <summary>red brake callipers behind the spokes</summary>
    public bool Caliper;
    /// <summary>the lip around the wheel arches: colour and width</summary>
    public (Role role, float width) Lip;
    /// <summary>a spare wheel on the tailgate: centre and radius</summary>
    public (Vector3 center, float radius)? Spare;

    /// <summary>The lofted section at z (clamped to the ends).</summary>
    public Station BodyAt(float z) => SectionAt(Body, z);
    public Station CabinAt(float z) => SectionAt(Cabin, z);

    /// <summary>From the middle to the front or back end, whichever is further.</summary>
    public float HalfLength()
    {
        float body = Body.Max(s => MathF.Abs(s.Z));
        return Details.Aggregate(body, (m, d) => MathF.Max(m, MathF.Abs(d.Center.Z) + d.Size.Z * 0.5f));
    }

    public float HalfWidth() => Body.Max(s => MathF.Max(s.W.X, s.W.Y));

    /// <summary>Height of the top of the body (bonnet and boot), for the cameras.</summary>
    public float Deck() => Body.Max(s => s.Y.Z);

    static Station SectionAt(Station[] list, float z)
    {
        var first = list[0];
        var last = list[^1];
        if (z >= first.Z) return first;
        if (z <= last.Z) return last;
        int k = Math.Max(Array.FindIndex(list, s => s.Z < z), 1);
        var (a, c) = (list[k - 1], list[k]);
        float t = (a.Z - z) / (a.Z - c.Z);
        return new Station(z, a.Y + (c.Y - a.Y) * t, a.W + (c.W - a.W) * t);
    }
}

public sealed class CarSpec
{
    public required string Name, Class, Description;
    public required CarParams Base;
    public float WheelRadius, WheelWidth, HalfTrack;
    /// <summary>body roll per m/s² of lateral acceleration (rad)</summary>
    public float Roll;
    public int DefaultPaint;
    public required CarModel Model;
}

/// <summary>Player settings that change the handling.</summary>
public readonly record struct Handling(float SteerSensitivity, float Assist)
{
    // `new Handling()` would otherwise give (0, 0): default parameter values do not apply to it
    public Handling() : this(0.5f, 0.75f) { }
}

/// <summary>Measured performance, shown as bars and numbers.</summary>
public readonly record struct Stats(float TopSpeedKmh, float ZeroTo100, float Braking100M, float GripG)
{
    /// <summary>0..1 bars: top speed, acceleration, handling, braking.</summary>
    public float[] Bars() =>
    [
        Math.Clamp((TopSpeedKmh - 150f) / 120f, 0.05f, 1f),
        Math.Clamp((9f - ZeroTo100) / 6.5f, 0.05f, 1f),
        Math.Clamp((GripG - 0.75f) / 0.55f, 0.05f, 1f),
        Math.Clamp((60f - Braking100M) / 30f, 0.05f, 1f),
    ];
}

public static class Cars
{
    public const int PartCount = 5;
    public const int MaxLevel = 3;
    public static readonly string[] PartNames = ["Moteur", "Turbo / Transmission", "Pneus", "Freins", "Suspensions"];
    /// <summary>What each part gives, and what it costs besides the money.</summary>
    public static readonly string[] PartEffects =
    [
        "+ vitesse de pointe   ·   - plus lourd (+20 kg par niveau)",
        "+ accélération   ·   - plus lourd (+10 kg), patine plus facilement",
        "+ adhérence sur le bitume   ·   - un peu de vitesse et de motricité sur la terre",
        "- distance de freinage   ·   - un peu plus lourd (+6 kg)",
        "+ stabilité en virage sur le bitume   ·   - moins à l'aise sur la terre",
    ];
    /// <summary>Price of levels 1, 2 and 3 of each part.</summary>
    public static readonly int[][] PartPrices =
    [
        // priced by what level 3 saves per lap (balance report in SelfTest.cs):
        // tyres the most, then suspension, engine, turbo, brakes; 17 800 $ for a full car
        [500, 1100, 2200],
        [400, 900, 1800],
        [700, 1400, 2800],
        [300, 600, 1300],
        [500, 1100, 2200],
    ];

    /// <summary>Chassis preparations, one per loadout: 0 is neutral.</summary>
    public static readonly string[] Tunes = ["Polyvalent", "Asphalte", "Terre"];
    public static readonly string[] TuneEffects =
    [
        "Réglage d'origine, bon partout",
        "Plus bas et plus ferme : + adhérence sur le bitume, - sur la terre et l'herbe",
        "Plus haut et plus souple : + motricité sur la terre, - adhérence sur le bitume",
    ];

    /// <summary>Body colours offered in the garage (RGB).</summary>
    public static readonly (byte r, byte g, byte b)[] Paints =
    [
        (240, 92, 36), (220, 30, 45), (250, 200, 30), (40, 170, 90), (30, 120, 230),
        (120, 60, 200), (240, 240, 240), (35, 35, 40), (0, 190, 200), (255, 110, 170),
    ];
    public static readonly string[] PaintNames = ["Orange", "Rouge", "Jaune", "Vert", "Bleu", "Violet", "Blanc", "Noir", "Turquoise", "Rose"];
    public static readonly string[] StatNames = ["Vitesse max", "Accélération", "Maniabilité", "Freinage"];

    static ModelBox B(float cx, float cy, float cz, float sx, float sy, float sz, Role r) => new(new(cx, cy, cz), new(sx, sy, sz), r);
    static Station St(float z, float y0, float y1, float y2, float w0, float w1, float w2) => new(z, new(y0, y1, y2), new(w0, w1, w2));

    static readonly CarModel LynxModel = new()
    {
        Body =
        [
        St(2.19f, 0.22f, 0.42f, 0.52f, 0.7f, 0.74f, 0.6f),
        St(2.05f, 0.17f, 0.52f, 0.62f, 0.84f, 0.86f, 0.7f),
        St(1.22f, 0.17f, 0.64f, 0.72f, 0.88f, 0.9f, 0.74f),
        St(0.55f, 0.17f, 0.72f, 0.8f, 0.88f, 0.89f, 0.76f),
        St(-0.6f, 0.17f, 0.76f, 0.84f, 0.88f, 0.9f, 0.76f),
        St(-1.28f, 0.18f, 0.79f, 0.88f, 0.89f, 0.91f, 0.74f),
        St(-1.95f, 0.22f, 0.78f, 0.86f, 0.86f, 0.86f, 0.7f),
        St(-2.19f, 0.28f, 0.72f, 0.82f, 0.8f, 0.8f, 0.66f),
        ],
        Cabin =
        [
        St(0.58f, 0.8f, 0.8f, 0.8f, 0.76f, 0.74f, 0.7f),
        St(-0.2f, 0.82f, 1.21f, 1.27f, 0.8f, 0.7f, 0.62f),
        St(-0.95f, 0.84f, 1.19f, 1.25f, 0.8f, 0.7f, 0.62f),
        St(-1.85f, 0.86f, 0.86f, 0.87f, 0.72f, 0.7f, 0.66f),
        ],
        Details =
        [
            B(0.55f, 0.46f, 2.18f, 0.3f, 0.08f, 0.06f, Role.Head),
            B(-0.55f, 0.46f, 2.18f, 0.3f, 0.08f, 0.06f, Role.Head),
            B(0.0f, 0.3f, 2.18f, 0.9f, 0.12f, 0.06f, Role.Dark),
            B(0.0f, 0.2f, 2.12f, 1.5f, 0.04f, 0.18f, Role.Dark),
            B(0.58f, 0.66f, -2.2f, 0.36f, 0.08f, 0.05f, Role.Tail),
            B(-0.58f, 0.66f, -2.2f, 0.36f, 0.08f, 0.05f, Role.Tail),
            B(0.0f, 0.34f, -2.18f, 1.3f, 0.12f, 0.08f, Role.Dark),
            B(0.0f, 0.5f, -2.205f, 0.42f, 0.11f, 0.03f, Role.Chrome),
            B(0.35f, 0.3f, -2.21f, 0.1f, 0.08f, 0.1f, Role.Chrome),
            B(-0.35f, 0.3f, -2.21f, 0.1f, 0.08f, 0.1f, Role.Chrome),
            B(0.0f, 0.98f, -1.98f, 1.5f, 0.04f, 0.26f, Role.Paint),
            B(0.45f, 0.92f, -1.98f, 0.04f, 0.1f, 0.1f, Role.Dark),
            B(-0.45f, 0.92f, -1.98f, 0.04f, 0.1f, 0.1f, Role.Dark),
            B(0.92f, 0.88f, 0.45f, 0.12f, 0.08f, 0.16f, Role.Paint),
            B(-0.92f, 0.88f, 0.45f, 0.12f, 0.08f, 0.16f, Role.Paint),
            B(0.895f, 0.21f, -0.03f, 0.04f, 0.06f, 1.7f, Role.Dark),
            B(-0.895f, 0.21f, -0.03f, 0.04f, 0.06f, 1.7f, Role.Dark),
        ],
        Stripes = (0.12f, 0.3f),
        Seams = [0.5f, -0.62f],
        Pillars = [],
        Pillar = Role.Paint,
        Spokes = 5,
        Rim = Role.Chrome,
        Caliper = true,
        Lip = (Role.Paint, 0.05f),
        Spare = null,
    };

    static readonly CarModel BisonModel = new()
    {
        Body =
        [
        St(2.4f, 0.24f, 0.52f, 0.7f, 0.88f, 0.92f, 0.8f),
        St(2.25f, 0.2f, 0.7f, 0.8f, 0.94f, 0.96f, 0.84f),
        St(1.3f, 0.2f, 0.76f, 0.84f, 0.95f, 0.96f, 0.84f),
        St(0.25f, 0.2f, 0.8f, 0.88f, 0.95f, 0.96f, 0.85f),
        St(-1.4f, 0.21f, 0.84f, 0.92f, 0.95f, 0.97f, 0.84f),
        St(-2.2f, 0.24f, 0.84f, 0.93f, 0.93f, 0.94f, 0.82f),
        St(-2.4f, 0.3f, 0.78f, 0.9f, 0.9f, 0.9f, 0.8f),
        ],
        Cabin =
        [
        St(0.25f, 0.88f, 0.88f, 0.88f, 0.84f, 0.82f, 0.8f),
        St(-0.45f, 0.9f, 1.3f, 1.37f, 0.88f, 0.8f, 0.74f),
        St(-1.3f, 0.92f, 1.3f, 1.36f, 0.88f, 0.8f, 0.74f),
        St(-1.85f, 0.93f, 0.93f, 0.94f, 0.84f, 0.82f, 0.78f),
        ],
        Details =
        [
            B(0.0f, 0.58f, 2.41f, 1.4f, 0.22f, 0.05f, Role.Dark),
            B(0.58f, 0.6f, 2.42f, 0.16f, 0.14f, 0.04f, Role.Head),
            B(-0.58f, 0.6f, 2.42f, 0.16f, 0.14f, 0.04f, Role.Head),
            B(0.76f, 0.6f, 2.42f, 0.14f, 0.13f, 0.04f, Role.Head),
            B(-0.76f, 0.6f, 2.42f, 0.14f, 0.13f, 0.04f, Role.Head),
            B(0.0f, 0.36f, 2.44f, 1.86f, 0.12f, 0.1f, Role.Chrome),
            B(0.0f, 0.4f, -2.44f, 1.86f, 0.12f, 0.1f, Role.Chrome),
            B(0.0f, 0.9f, 1.25f, 0.56f, 0.14f, 0.9f, Role.Dark),
            B(0.0f, 0.72f, -2.42f, 1.5f, 0.1f, 0.04f, Role.Tail),
            B(0.0f, 0.95f, -2.3f, 1.56f, 0.05f, 0.16f, Role.Paint),
            B(0.52f, 0.3f, -2.42f, 0.12f, 0.1f, 0.2f, Role.Chrome),
            B(-0.52f, 0.3f, -2.42f, 0.12f, 0.1f, 0.2f, Role.Chrome),
            B(1.0f, 0.98f, 0.15f, 0.1f, 0.08f, 0.14f, Role.Chrome),
            B(-1.0f, 0.98f, 0.15f, 0.1f, 0.08f, 0.14f, Role.Chrome),
        ],
        Stripes = (0.1f, 0.3f),
        Seams = [0.22f, -1.08f],
        Pillars = [-1.15f],
        Pillar = Role.Paint,
        Spokes = 5,
        Rim = Role.Chrome,
        Caliper = false,
        Lip = (Role.Paint, 0.05f),
        Spare = null,
    };

    static readonly CarModel RidgeModel = new()
    {
        Body =
        [
        St(2.2f, 0.45f, 0.95f, 1.1f, 0.86f, 0.9f, 0.8f),
        St(2.05f, 0.42f, 1.08f, 1.18f, 0.92f, 0.95f, 0.86f),
        St(1.35f, 0.42f, 1.12f, 1.2f, 0.93f, 0.95f, 0.86f),
        St(0.95f, 0.42f, 1.14f, 1.22f, 0.93f, 0.95f, 0.87f),
        St(-1.35f, 0.42f, 1.16f, 1.22f, 0.93f, 0.95f, 0.88f),
        St(-2.05f, 0.45f, 1.16f, 1.22f, 0.92f, 0.94f, 0.88f),
        St(-2.2f, 0.5f, 1.14f, 1.2f, 0.9f, 0.92f, 0.86f),
        ],
        Cabin =
        [
        St(0.95f, 1.22f, 1.22f, 1.22f, 0.88f, 0.88f, 0.84f),
        St(0.35f, 1.22f, 1.74f, 1.8f, 0.9f, 0.86f, 0.82f),
        St(-2.05f, 1.22f, 1.74f, 1.8f, 0.9f, 0.86f, 0.82f),
        St(-2.15f, 1.2f, 1.72f, 1.78f, 0.9f, 0.86f, 0.82f),
        ],
        Details =
        [
            B(0.0f, 0.85f, 2.21f, 1.2f, 0.3f, 0.05f, Role.Dark),
            B(0.0f, 0.92f, 2.235f, 1.2f, 0.04f, 0.03f, Role.Chrome),
            B(0.0f, 0.8f, 2.235f, 1.2f, 0.04f, 0.03f, Role.Chrome),
            B(0.66f, 0.98f, 2.215f, 0.3f, 0.14f, 0.05f, Role.Head),
            B(-0.66f, 0.98f, 2.215f, 0.3f, 0.14f, 0.05f, Role.Head),
            B(0.0f, 0.52f, 2.24f, 1.8f, 0.16f, 0.14f, Role.Dark),
            B(0.0f, 0.4f, 2.1f, 1.0f, 0.05f, 0.4f, Role.Chrome),
            B(0.8f, 1.0f, -2.215f, 0.18f, 0.34f, 0.05f, Role.Tail),
            B(-0.8f, 1.0f, -2.215f, 0.18f, 0.34f, 0.05f, Role.Tail),
            B(0.0f, 0.58f, -2.24f, 1.84f, 0.16f, 0.12f, Role.Dark),
            B(0.7f, 1.84f, -0.85f, 0.05f, 0.06f, 2.4f, Role.Dark),
            B(-0.7f, 1.84f, -0.85f, 0.05f, 0.06f, 2.4f, Role.Dark),
            B(0.0f, 1.86f, 0.0f, 1.45f, 0.04f, 0.05f, Role.Dark),
            B(0.0f, 1.86f, -1.6f, 1.45f, 0.04f, 0.05f, Role.Dark),
            B(1.02f, 1.32f, 0.85f, 0.1f, 0.14f, 0.18f, Role.Dark),
            B(-1.02f, 1.32f, 0.85f, 0.1f, 0.14f, 0.18f, Role.Dark),
            B(0.95f, 0.4f, 0.0f, 0.12f, 0.05f, 1.6f, Role.Dark),
            B(-0.95f, 0.4f, 0.0f, 0.12f, 0.05f, 1.6f, Role.Dark),
        ],
        Stripes = null,
        Seams = [0.33f, -0.78f],
        Pillars = [-0.75f, -1.55f],
        Pillar = Role.Dark,
        Spokes = 6,
        Rim = Role.Dark,
        Caliper = false,
        Lip = (Role.Dark, 0.09f),
        Spare = (new Vector3(0.0f, 1.25f, -2.33f), 0.38f),
    };


    public static readonly CarSpec[] Specs =
    [
        new CarSpec
        {
            Name = "Lynx S", Class = "Sportive légère",
            Description = "Légère et précise, elle vire à plat et freine tard.",
            Base = new CarParams
            {
                Mass = 1080f, Inertia = 1500f, CgFront = 1.22f, CgRear = 1.28f, CgHeight = 0.40f,
                MuFront = 1.10f, MuRear = 1.20f, Power = 126_000f, MaxDrive = 8_000f, ReverseDrive = 3_500f,
                BrakeForce = 10_400f, BrakeFront = 0.70f, TransferGrip = 0.5f, Drag = 0.44f, Rolling = 13f,
                DriveFront = 0f, MaxSteer = 0.58f, SteerFalloff = 0.014f, SteerRate = 3.8f, MaxLock = 0.85f,
                CounterSteerAssist = 0.75f, Offroad = 0f, EngineBrake = 500f,
            },
            WheelRadius = 0.32f, WheelWidth = 0.26f, HalfTrack = 0.80f, Roll = 0.0045f, DefaultPaint = 0, Model = LynxModel,
        },
        new CarSpec
        {
            Name = "Bison V8", Class = "Muscle car",
            Description = "Un V8 énorme : il pousse fort en ligne droite et l'arrière décroche vite.",
            Base = new CarParams
            {
                Mass = 1450f, Inertia = 2400f, CgFront = 1.30f, CgRear = 1.40f, CgHeight = 0.50f,
                MuFront = 1.09f, MuRear = 1.14f, Power = 225_000f, MaxDrive = 10_500f, ReverseDrive = 4_000f,
                BrakeForce = 12_500f, BrakeFront = 0.70f, TransferGrip = 0.5f, Drag = 0.50f, Rolling = 15f,
                DriveFront = 0f, MaxSteer = 0.55f, SteerFalloff = 0.016f, SteerRate = 3.2f, MaxLock = 0.85f,
                CounterSteerAssist = 0.75f, Offroad = 0.1f, EngineBrake = 600f,
            },
            WheelRadius = 0.36f, WheelWidth = 0.30f, HalfTrack = 0.85f, Roll = 0.0065f, DefaultPaint = 1, Model = BisonModel,
        },
        new CarSpec
        {
            Name = "Ridge 4x4", Class = "Tout-terrain",
            Description = "Quatre roues motrices et pneus à crampons : à l'aise sur la terre et le sable.",
            Base = new CarParams
            {
                Mass = 1650f, Inertia = 2600f, CgFront = 1.35f, CgRear = 1.35f, CgHeight = 0.75f,
                MuFront = 0.96f, MuRear = 1.02f, Power = 165_000f, MaxDrive = 11_000f, ReverseDrive = 4_500f,
                BrakeForce = 12_000f, BrakeFront = 0.70f, TransferGrip = 0.5f, Drag = 0.62f, Rolling = 18f,
                DriveFront = 0.45f, MaxSteer = 0.60f, SteerFalloff = 0.016f, SteerRate = 3.2f, MaxLock = 0.85f,
                CounterSteerAssist = 0.75f, Offroad = 0.85f, EngineBrake = 600f,
            },
            WheelRadius = 0.46f, WheelWidth = 0.34f, HalfTrack = 0.86f, Roll = 0.0085f, DefaultPaint = 3, Model = RidgeModel,
        },
    ];

    /// <summary>Physics parameters of a car with its upgrades (neutral preparation) and the player's settings.</summary>
    public static CarParams BuildParams(CarSpec spec, int[] levels, Handling handling) => BuildTuned(spec, levels, 0, handling);

    /// <summary>Physics parameters with a chassis preparation (Tunes). Each part has a
    /// price besides the money: weight, top speed, or ease on loose ground.</summary>
    public static CarParams BuildTuned(CarSpec spec, int[] levels, int tune, Handling handling)
    {
        var p = spec.Base.Clone();
        float L(int i) => levels[i];
        // engine: top speed, but a heavier car
        p.Power *= 1f + 0.12f * L(0);
        p.Mass += 20f * L(0);
        // turbo / transmission: acceleration (low-speed pull and mid-range power), a little weight
        p.MaxDrive *= 1f + 0.12f * L(1);
        p.Power *= 1f + 0.04f * L(1);
        p.Mass += 10f * L(1);
        // tyres: grip on paved roads; softer compounds roll harder and clog on dirt
        p.MuFront *= 1f + 0.05f * L(2);
        p.MuRear *= 1f + 0.05f * L(2);
        p.Rolling *= 1f + 0.06f * L(2);
        p.Offroad -= 0.04f * L(2);
        // brakes
        p.BrakeForce *= 1f + 0.15f * L(3);
        p.Mass += 6f * L(3);
        // suspension: less weight transfer, a little more grip in corners, more yaw
        // stability; stiffer, so less at ease on loose ground
        p.CgHeight *= 1f - 0.12f * L(4);
        p.MuFront *= 1f + 0.015f * L(4);
        p.MuRear *= 1f + 0.02f * L(4);
        p.Inertia *= 1f + 0.04f * L(4);
        p.Offroad -= 0.03f * L(4);
        // chassis preparation
        switch (tune)
        {
            case 1:
                p.MuFront *= 1.03f;
                p.MuRear *= 1.03f;
                p.CgHeight *= 0.95f;
                p.Offroad *= 0.5f;
                break;
            case 2:
                p.Offroad += 0.35f;
                p.MuFront *= 0.96f;
                p.MuRear *= 0.96f;
                p.CgHeight *= 1.08f;
                p.Rolling *= 1.05f;
                break;
        }
        p.Offroad = Math.Clamp(p.Offroad, 0f, 1f);
        // settings: progressive steering (sensitivity 1 = sharp at speed) and assist
        p.SteerFalloff *= 1.6f - 1.2f * handling.SteerSensitivity;
        p.CounterSteerAssist = handling.Assist;
        return p;
    }

    /// <summary>Runs the car on a virtual test track (a few thousand physics steps).</summary>
    public static Stats Measure(CarParams p)
    {
        const float dt = 1f / 240f;
        var full = new Input { Throttle = 1f };
        var car = new Car(Vector2.Zero, 0f, p.Clone());
        float t = 0f, zeroTo100 = 99f;
        while (t < 60f)
        {
            car.Step(full, Surface.Asphalt, dt);
            t += dt;
            if (zeroTo100 > 90f && car.Speed * 3.6f >= 100f) zeroTo100 = t;
        }
        float top = car.Speed * 3.6f;
        car = new Car(Vector2.Zero, 0f, p.Clone()) { Vel = new Vector2(0f, 100f / 3.6f) };
        var brake = new Input { Brake = 1f };
        float dist = 0f;
        for (int i = 0; i < (int)(10f / dt); i++)
        {
            Vector2 before = car.Pos;
            car.Step(brake, Surface.Asphalt, dt);
            if (car.LocalVelocity().vx <= 0.5f) break;
            dist += Vector2.Distance(car.Pos, before);
        }
        // grip: the tyres' peak lateral force over the weight (static loads)
        float wheelbase = p.CgFront + p.CgRear;
        float mu = (p.MuFront * p.CgRear + p.MuRear * p.CgFront) / wheelbase;
        return new Stats(top, zeroTo100, dist, mu);
    }

    public static (byte r, byte g, byte b) Paint(int index) => Paints[((index % Paints.Length) + Paints.Length) % Paints.Length];

    /// <summary>Wheel positions in car space: FL, FR, RL, RR.</summary>
    public static Vector3[] WheelLayout(CarSpec s)
    {
        float f = s.Base.CgFront, r = s.Base.CgRear, t = s.HalfTrack, y = s.WheelRadius;
        return [new(t, y, f), new(-t, y, f), new(t, y, -r), new(-t, y, -r)];
    }
}

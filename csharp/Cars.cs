// The three cars, their upgrades, their 3D models (as data) and their stats.
// Port twin: ../rust/src/cars.rs (keep the tables identical).

using System.Numerics;

namespace TorqueCircuit;

/// <summary>Which colour a model part takes.</summary>
public enum Role { Paint, Dark, Glass, Chrome, Stripe, Head, Tail }

/// <summary>One box of a car model, in car space (x = left, y = up, z = forward).</summary>
public readonly record struct ModelBox(Vector3 Center, Vector3 Size, Role Role);

public sealed class CarSpec
{
    public required string Name, Class, Description;
    public required CarParams Base;
    public float WheelRadius, WheelWidth, HalfTrack;
    /// <summary>body roll per m/s² of lateral acceleration (rad)</summary>
    public float Roll;
    public int DefaultPaint;
    public required ModelBox[] Model;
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
    public static readonly string[] PartEffects =
    [
        "+ vitesse de pointe",
        "+ accélération",
        "+ adhérence",
        "- distance de freinage",
        "+ stabilité en virage",
    ];
    /// <summary>Price of levels 1, 2 and 3 of each part.</summary>
    public static readonly int[][] PartPrices =
    [
        // priced by what level 3 saves per lap (balance report in SelfTest.cs):
        // tyres about 2.4 s, suspension 0.9 s, engine 0.6 s, turbo 0.4 s, brakes 0.3 s
        [500, 1200, 2600],
        [400, 1000, 2200],
        [700, 1600, 3400],
        [300, 700, 1600],
        [500, 1200, 2600],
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

    static readonly ModelBox[] LynxModel =
    [
        B(0f, 0.48f, 0.05f, 1.80f, 0.36f, 4.20f, Role.Paint),
        B(0f, 0.70f, 1.45f, 1.70f, 0.08f, 1.30f, Role.Paint),
        B(0f, 0.86f, -0.35f, 1.48f, 0.40f, 1.80f, Role.Glass),
        B(0f, 1.07f, -0.45f, 1.40f, 0.05f, 1.30f, Role.Paint),
        B(0.35f, 0.745f, 1.30f, 0.22f, 0.02f, 1.60f, Role.Stripe),
        B(-0.35f, 0.745f, 1.30f, 0.22f, 0.02f, 1.60f, Role.Stripe),
        B(0f, 0.36f, 2.12f, 1.84f, 0.20f, 0.14f, Role.Dark),
        B(0f, 0.40f, -2.12f, 1.84f, 0.24f, 0.14f, Role.Dark),
        B(0f, 0.88f, -2.00f, 1.70f, 0.05f, 0.36f, Role.Dark),
        B(0.5f, 0.75f, -1.95f, 0.06f, 0.22f, 0.10f, Role.Dark),
        B(-0.5f, 0.75f, -1.95f, 0.06f, 0.22f, 0.10f, Role.Dark),
        B(0.62f, 0.55f, 2.13f, 0.38f, 0.10f, 0.05f, Role.Head),
        B(-0.62f, 0.55f, 2.13f, 0.38f, 0.10f, 0.05f, Role.Head),
        B(0.60f, 0.55f, -2.13f, 0.46f, 0.10f, 0.05f, Role.Tail),
        B(-0.60f, 0.55f, -2.13f, 0.46f, 0.10f, 0.05f, Role.Tail),
        B(0.92f, 0.33f, 0f, 0.05f, 0.12f, 2.40f, Role.Dark),
        B(-0.92f, 0.33f, 0f, 0.05f, 0.12f, 2.40f, Role.Dark),
    ];

    static readonly ModelBox[] BisonModel =
    [
        B(0f, 0.62f, 0f, 1.96f, 0.50f, 4.80f, Role.Paint),
        B(0f, 0.93f, 1.35f, 0.60f, 0.14f, 1.00f, Role.Dark),
        B(0f, 1.10f, -0.55f, 1.70f, 0.46f, 1.90f, Role.Glass),
        B(0f, 1.35f, -0.60f, 1.64f, 0.06f, 1.50f, Role.Paint),
        B(0.28f, 0.875f, 0.30f, 0.26f, 0.02f, 4.60f, Role.Stripe),
        B(-0.28f, 0.875f, 0.30f, 0.26f, 0.02f, 4.60f, Role.Stripe),
        B(0f, 0.48f, 2.42f, 2.00f, 0.20f, 0.12f, Role.Chrome),
        B(0f, 0.48f, -2.42f, 2.00f, 0.20f, 0.12f, Role.Chrome),
        B(0f, 0.72f, 2.40f, 1.30f, 0.22f, 0.06f, Role.Dark),
        B(0.66f, 0.72f, 2.41f, 0.26f, 0.20f, 0.05f, Role.Head),
        B(-0.66f, 0.72f, 2.41f, 0.26f, 0.20f, 0.05f, Role.Head),
        B(0f, 0.70f, -2.41f, 1.80f, 0.14f, 0.05f, Role.Tail),
        B(0.50f, 0.30f, -2.30f, 0.12f, 0.12f, 0.30f, Role.Chrome),
        B(-0.50f, 0.30f, -2.30f, 0.12f, 0.12f, 0.30f, Role.Chrome),
    ];

    static readonly ModelBox[] RidgeModel =
    [
        B(0f, 0.98f, 0f, 1.96f, 0.72f, 4.30f, Role.Paint),
        B(0f, 1.62f, -0.35f, 1.82f, 0.62f, 2.50f, Role.Glass),
        B(0f, 1.96f, -0.35f, 1.86f, 0.08f, 2.50f, Role.Paint),
        B(0f, 2.06f, -0.35f, 1.60f, 0.10f, 2.00f, Role.Dark),
        B(0f, 0.78f, 2.22f, 1.70f, 0.40f, 0.16f, Role.Dark),
        B(0f, 1.00f, 2.30f, 1.20f, 0.08f, 0.08f, Role.Chrome),
        B(0f, 0.70f, 2.30f, 1.20f, 0.08f, 0.08f, Role.Chrome),
        B(0.98f, 0.72f, 1.35f, 0.12f, 0.12f, 1.00f, Role.Dark),
        B(-0.98f, 0.72f, 1.35f, 0.12f, 0.12f, 1.00f, Role.Dark),
        B(0.98f, 0.72f, -1.35f, 0.12f, 0.12f, 1.00f, Role.Dark),
        B(-0.98f, 0.72f, -1.35f, 0.12f, 0.12f, 1.00f, Role.Dark),
        B(0.65f, 1.15f, 2.16f, 0.34f, 0.18f, 0.05f, Role.Head),
        B(-0.65f, 1.15f, 2.16f, 0.34f, 0.18f, 0.05f, Role.Head),
        B(0.80f, 1.05f, -2.16f, 0.20f, 0.30f, 0.05f, Role.Tail),
        B(-0.80f, 1.05f, -2.16f, 0.20f, 0.30f, 0.05f, Role.Tail),
        B(0f, 1.20f, -2.28f, 0.70f, 0.70f, 0.18f, Role.Dark),
        B(0.99f, 1.10f, 0f, 0.04f, 0.10f, 3.80f, Role.Stripe),
        B(-0.99f, 1.10f, 0f, 0.04f, 0.10f, 3.80f, Role.Stripe),
    ];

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
                CounterSteerAssist = 0.75f, Offroad = 0f,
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
                CounterSteerAssist = 0.75f, Offroad = 0.1f,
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
                CounterSteerAssist = 0.75f, Offroad = 0.85f,
            },
            WheelRadius = 0.46f, WheelWidth = 0.34f, HalfTrack = 0.86f, Roll = 0.0085f, DefaultPaint = 3, Model = RidgeModel,
        },
    ];

    /// <summary>Physics parameters of a car with its upgrades (levels 0..3 per part) and the player's settings.</summary>
    public static CarParams BuildParams(CarSpec spec, int[] levels, Handling handling)
    {
        var p = spec.Base.Clone();
        float L(int i) => levels[i];
        // engine: top speed
        p.Power *= 1f + 0.12f * L(0);
        // turbo / transmission: acceleration (low-speed pull and mid-range power)
        p.MaxDrive *= 1f + 0.12f * L(1);
        p.Power *= 1f + 0.04f * L(1);
        // tyres: grip
        p.MuFront *= 1f + 0.05f * L(2);
        p.MuRear *= 1f + 0.05f * L(2);
        // brakes
        p.BrakeForce *= 1f + 0.15f * L(3);
        // suspension: less weight transfer, a little more grip in corners, more yaw stability
        p.CgHeight *= 1f - 0.12f * L(4);
        p.MuFront *= 1f + 0.015f * L(4);
        p.MuRear *= 1f + 0.02f * L(4);
        p.Inertia *= 1f + 0.04f * L(4);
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

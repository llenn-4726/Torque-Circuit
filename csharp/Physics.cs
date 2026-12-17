// Car physics: a 2D "bicycle" model with two axles, a simplified Pacejka
// tyre curve, weight transfer and a friction circle on each axle.
// Port twin: ../rust/src/physics.rs (keep both in step).
//
// Conventions:
// - world plane is (x, z); Pos.X = world x, Pos.Y = world z
// - heading h: forward = (sin h, cos h)
// - local frame: x = forward, y = "left" = (cos h, -sin h)
// - positive yaw rate turns the nose toward local +y
// - player steer input: +1 = right on screen, which means a negative wheel angle

using System.Numerics;

namespace TorqueCircuit;

public sealed class CarParams
{
    public float Mass, Inertia;
    /// <summary>distance from the centre of mass to the front / rear axle (m)</summary>
    public float CgFront, CgRear, CgHeight;
    public float MuFront, MuRear;
    /// <summary>engine power (W) and the largest drive force (N)</summary>
    public float Power, MaxDrive, ReverseDrive, BrakeForce;
    /// <summary>share of the braking done by the front axle</summary>
    public float BrakeFront;
    /// <summary>0..1, how much the weight transfer changes the axle grip</summary>
    public float TransferGrip;
    public float Drag, Rolling;
    /// <summary>share of the drive sent to the front wheels (0 = rear drive)</summary>
    public float DriveFront;
    public float MaxSteer;
    /// <summary>progressive steering: max angle = MaxSteer / (1 + speed * SteerFalloff)</summary>
    public float SteerFalloff, SteerRate, MaxLock;
    /// <summary>0..1, how much the front wheels follow the direction of travel</summary>
    public float CounterSteerAssist;
    /// <summary>0..1, share of the grip lost on loose ground that the tyres keep</summary>
    public float Offroad;
    /// <summary>N, engine braking on the driven wheels when the throttle is released</summary>
    public float EngineBrake;

    public CarParams Clone() => (CarParams)MemberwiseClone();

    /// <summary>The car of Drift Yard, used by the self-test to check this generalised model.</summary>
    public static CarParams DriftYard() => new()
    {
        Mass = 1250f, Inertia = 1850f, CgFront = 1.25f, CgRear = 1.30f, CgHeight = 0.45f,
        MuFront = 1.08f, MuRear = 0.96f, Power = 150_000f, MaxDrive = 8_500f, ReverseDrive = 3_500f,
        BrakeForce = 11_000f, BrakeFront = 0.62f, TransferGrip = 1f, Drag = 0.5f, Rolling = 14f,
        DriveFront = 0f, MaxSteer = 0.60f, SteerFalloff = 0.012f, SteerRate = 3.5f, MaxLock = 0.85f,
        CounterSteerAssist = 0.75f, Offroad = 0f, EngineBrake = 0f,
    };
}

public struct Input
{
    public float Throttle, Brake;
    /// <summary>+1 = right, -1 = left</summary>
    public float Steer;
    public bool Handbrake;
}

public readonly record struct Surface(float Grip, float Rolling, float Loose)
{
    public static readonly Surface Asphalt = new(1f, 1f, 0f);
    public static readonly Surface Grass = new(0.62f, 16f, 1f);
}

public static class V2
{
    public static float PerpDot(Vector2 a, Vector2 b) => a.X * b.Y - a.Y * b.X;
    public static Vector2 NormalizeOrZero(Vector2 v) => v.LengthSquared() > 1e-12f ? Vector2.Normalize(v) : Vector2.Zero;
    public static bool Finite(Vector2 v) => float.IsFinite(v.X) && float.IsFinite(v.Y);
}

public sealed class Car
{
    const float G = 9.81f;

    public CarParams P;
    public Vector2 Pos, Vel;
    public float Heading, YawRate;
    /// <summary>current front wheel angle (rad, + = left)</summary>
    public float Steer;
    public float Throttle, Brake;
    /// <summary>local accelerations (m/s²), used for weight transfer and body roll</summary>
    public float AccelLong, AccelLat;
    /// <summary>lateral sliding speed of the rear axle (m/s), drives smoke and skid marks</summary>
    public float RearSlide;
    /// <summary>0..1+, how much the driven wheels spin or lock</summary>
    public float Wheelspin;
    public bool Handbrake;
    /// <summary>anti-lock brakes: without them a wheel braked past its grip locks and slides</summary>
    public bool Abs = true;
    /// <summary>a braked axle is locked this step (skid marks, screech)</summary>
    public bool Locked;
    /// <summary>slope of the ground under the car (dh/dx, dh/dz), set by the race: gravity pulls down it</summary>
    public Vector2 Slope;

    public Car(Vector2 pos, float heading, CarParams p)
    {
        Pos = pos;
        Heading = heading;
        P = p;
    }

    public Vector2 Forward => new(MathF.Sin(Heading), MathF.Cos(Heading));
    public Vector2 Left => new(MathF.Cos(Heading), -MathF.Sin(Heading));
    public float Speed => Vel.Length();

    public (float vx, float vy) LocalVelocity() => (Vector2.Dot(Vel, Forward), Vector2.Dot(Vel, Left));

    /// <summary>Angle between where the car points and where it goes (rad, signed).</summary>
    public float SlipAngle()
    {
        var (vx, vy) = LocalVelocity();
        return Speed < 1f ? 0f : MathF.Atan2(vy, vx);
    }

    /// <summary>Simplified Pacejka "magic formula": on a paved road it peaks near 10° then
    /// falls off to ~80 %; on loose ground (loose 1) it rises more softly, peaks
    /// near 12° and keeps ~95 % past the peak, so a slide holds and can be steered.</summary>
    static float TyreCurve(float slipAngle, float loose)
    {
        float paved = MathF.Sin(1.45f * MathF.Atan(10f * slipAngle));
        if (loose <= 0f) return paved;
        float gravel = MathF.Sin(1.4f * MathF.Atan(9.5f * slipAngle));
        return paved + (gravel - paved) * loose;
    }

    /// <summary>A locked wheel: it slides, pushing against its own sliding direction (lat, lon).</summary>
    static (float, float) LockedWheel(float lonV, float latV, float max, float loose)
    {
        // a locked tyre grips less than a rolling one; on gravel it digs in a little
        float k = max * (0.85f + 0.1f * loose) / MathF.Max(MathF.Sqrt(lonV * lonV + latV * latV), 0.1f);
        return (-latV * k, -lonV * k);
    }

    /// <summary>Scales (a, b) so that its length does not exceed max.</summary>
    static (float, float) FrictionCircle(float a, float b, float max)
    {
        float len = MathF.Sqrt(a * a + b * b);
        if (len > max)
        {
            float k = max / len;
            return (a * k, b * k);
        }
        return (a, b);
    }

    public void Step(in Input input, Surface surface, float dt)
    {
        var p = P;
        Vector2 fwd = Forward, left = Left;
        var (vx, vy) = LocalVelocity();
        float speed = Speed;
        float wheelbase = p.CgFront + p.CgRear;

        // off-road tyres keep part of the grip that loose ground takes away
        float grip = surface.Grip + (1f - surface.Grip) * surface.Loose * p.Offroad;
        float rolling = surface.Rolling * MathF.Max(1f - 0.6f * surface.Loose * p.Offroad, 0.1f);

        // --- inputs, smoothed so that a keyboard behaves like an analog pedal
        float Ramp(float cur, float target, float up, float down) => cur + Math.Clamp(target - cur, -down * dt, up * dt);
        Throttle = Ramp(Throttle, input.Throttle, 4f, 8f);
        Brake = Ramp(Brake, input.Brake, 6f, 10f);
        Handbrake = input.Handbrake;

        // --- progressive steering with counter-steer assist
        float steerIn = Math.Clamp(input.Steer, -1f, 1f);
        float maxSteer = p.MaxSteer / (1f + speed * p.SteerFalloff);
        float target = -steerIn * maxSteer;
        if (vx > 3f)
        {
            float frontTravel = MathF.Atan2(vy + YawRate * p.CgFront, vx);
            target += frontTravel * p.CounterSteerAssist * (1f - 0.6f * MathF.Abs(steerIn));
        }
        target = Math.Clamp(target, -p.MaxLock, p.MaxLock);
        Steer += Math.Clamp(target - Steer, -p.SteerRate * dt, p.SteerRate * dt);

        // --- normal loads with longitudinal weight transfer
        float transfer = p.CgHeight / wheelbase * p.Mass * AccelLong * p.TransferGrip;
        float minLoad = p.Mass * G * 0.15f;
        float loadFront = MathF.Max(p.Mass * G * p.CgRear / wheelbase - transfer, minLoad);
        float loadRear = MathF.Max(p.Mass * G * p.CgFront / wheelbase + transfer, minLoad);

        // --- drive / brake requests
        float drive = 0f, brakeForce = 0f;
        if (Throttle > 0f) drive += Throttle * MathF.Min(p.MaxDrive, p.Power / MathF.Max(vx, 1f));
        if (Brake > 0f)
        {
            if (vx > 0.5f) brakeForce = Brake * p.BrakeForce;
            else drive -= Brake * p.ReverseDrive;
        }
        // engine braking: lifting off slows the driven wheels (and moves the weight forward)
        if (Throttle < 0.05f && vx > 1f && p.EngineBrake > 0f)
            drive -= p.EngineBrake * MathF.Min(vx / 20f, 1f) * (1f - Throttle * 20f);
        float driveFront = drive * p.DriveFront;
        float driveRear = drive - driveFront;

        // --- front axle
        float sinD = MathF.Sin(Steer), cosD = MathF.Cos(Steer);
        float vfY = vy + YawRate * p.CgFront;
        float frontLonV = cosD * vx + sinD * vfY;
        float frontLatV = -sinD * vx + cosD * vfY;
        float alphaFront = MathF.Atan2(frontLatV, MathF.Max(MathF.Abs(frontLonV), 3f));
        float frontMax = p.MuFront * grip * loadFront;
        float frontLonReq = driveFront - MathF.Tanh(frontLonV * 2f) * brakeForce * p.BrakeFront;
        float frontLatReq = -frontMax * TyreCurve(alphaFront, surface.Loose);
        // braked past its grip without ABS: the front locks and stops steering
        bool frontLocked = !Abs && brakeForce > 0f && MathF.Abs(frontLonReq) > frontMax && MathF.Abs(frontLonV) > 1f;
        var (fLat, fLon) = frontLocked ? LockedWheel(frontLonV, frontLatV, frontMax, surface.Loose) : FrictionCircle(frontLatReq, frontLonReq, frontMax);

        // --- rear axle; when the demand is too high, both components shrink together
        float vrY = vy - YawRate * p.CgRear;
        float alphaRear = MathF.Atan2(vrY, MathF.Max(MathF.Abs(vx), 3f));
        float rearMax = p.MuRear * grip * loadRear;
        float rearLonReq = driveRear - MathF.Tanh(vx * 2f) * brakeForce * (1f - p.BrakeFront);
        if (Handbrake) rearLonReq -= MathF.Tanh(vx * 2f) * rearMax * 0.65f;
        float rearLatReq = -rearMax * TyreCurve(alphaRear, surface.Loose);
        bool rearLocked = !Abs && brakeForce > 0f && MathF.Abs(rearLonReq) > rearMax && MathF.Abs(vx) > 1f;
        Locked = frontLocked || rearLocked;
        Wheelspin = MathF.Max(MathF.Abs(rearLonReq) - rearMax, 0f) / rearMax
            + MathF.Max(MathF.Abs(frontLonReq) - frontMax, 0f) / frontMax
            + (Handbrake && speed > 2f ? 0.6f : 0f);
        var (rLon, rLat) = FrictionCircle(rearLonReq, rearLatReq, rearMax);
        // locked rear wheels: the tail has nothing left to hold it
        if (rearLocked) (rLat, rLon) = LockedWheel(vx, vrY, rearMax, surface.Loose);
        if (Handbrake && !rearLocked) rLat = Math.Clamp(rLat, -rearMax * 0.45f, rearMax * 0.45f);
        RearSlide = MathF.Abs(vrY);

        // --- sum forces in the car frame
        float fx = cosD * fLon - sinD * fLat + rLon;
        float fy = sinD * fLon + cosD * fLat + rLat;
        float torque = p.CgFront * (sinD * fLon + cosD * fLat) - p.CgRear * rLat;

        Vector2 resist = -Vel * (Vel.Length() * p.Drag + p.Rolling * rolling);
        Vector2 force = fwd * fx + left * fy + resist;
        // on a slope gravity pulls the car down it, unless it stands parked
        bool parked = Throttle < 0.01f && Brake < 0.01f && Vel.Length() < 0.3f;
        if (Slope != Vector2.Zero && !parked) force -= Slope * (9.81f * p.Mass);

        AccelLong = fx / p.Mass;
        AccelLat = fy / p.Mass;

        Vel += force / p.Mass * dt;
        YawRate += torque / p.Inertia * dt;

        // park the car instead of letting it creep
        if (Throttle < 0.01f && Brake < 0.01f && Vel.Length() < 0.3f)
        {
            Vel *= 0.8f;
            YawRate *= 0.8f;
        }

        Pos += Vel * dt;
        Heading += YawRate * dt;
    }

    /// <summary>World positions (x, z) of the rear wheels, for smoke and skid marks.</summary>
    public (Vector2, Vector2) RearWheels(float halfTrack)
    {
        Vector2 r = Pos - Forward * P.CgRear;
        return (r + Left * halfTrack, r - Left * halfTrack);
    }
}

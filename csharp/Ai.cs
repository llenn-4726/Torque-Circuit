// AI driver: looks ahead along the track, works out how fast it can take
// each coming corner, brakes in time, and steers toward a point on its lane.
// Port twin: ../rust/src/ai.rs (keep both in step).

using System.Numerics;

namespace TorqueCircuit;

/// <summary>How an AI driver races.</summary>
/// <param name="Corner">share of the corner speed it dares (× CornerMargin)</param>
/// <param name="Brake">how hard it plans to brake (× BrakePlan): later braking above 1</param>
/// <param name="Reach">a car this close ahead (m) makes it try to pass</param>
/// <param name="Gap">side gap it wants to a car it passes (m)</param>
/// <param name="Defend">covers the inside when a car comes up behind</param>
public readonly record struct Style(float Corner, float Brake, float Reach, float Gap, bool Defend);

public sealed class AiDriver(float skill, float lane)
{
    /// <summary>The personalities: (name, style). 0 is the default driver.</summary>
    public static readonly (string name, Style style)[] Styles =
    [
        ("équilibré", new Style(1f, 1f, 14f, 2.6f, false)),
        ("prudent", new Style(0.97f, 0.9f, 9f, 3.2f, false)),
        ("défensif", new Style(1f, 1f, 12f, 2.6f, true)),
        ("agressif", new Style(1.02f, 1.1f, 22f, 2f, false)),
    ];

    /// <summary>Share of the grip used to plan braking for the next corner.</summary>
    internal const float BrakePlan = 0.45f;
    /// <summary>Share of the grip used in the corner itself.</summary>
    internal const float CornerMargin = 0.85f;
    internal const float LooseDoubt = 0.10f;

    /// <summary>0..1, share of the grip the driver dares to use</summary>
    public float Skill = skill;
    /// <summary>preferred distance from the centre line (m, + = left)</summary>
    public float Lane = lane;
    /// <summary>current lane, eases toward Lane or an overtaking lane</summary>
    public float Offset = lane;
    /// <summary>index in Styles</summary>
    public int StyleIndex;

    public AiDriver WithStyle(int style)
    {
        StyleIndex = Math.Clamp(style, 0, Styles.Length - 1);
        return this;
    }

    public static float WrapAngle(float a)
    {
        a = (a + MathF.PI) % MathF.Tau;
        if (a < 0f) a += MathF.Tau;
        return a - MathF.PI;
    }

    public static float RoundAway(float x) => MathF.Round(x, MidpointRounding.AwayFromZero);

    /// <summary>Grip the AI plans with on this road surface, trusting loose ground a little less.</summary>
    public static float RoadGrip(CarParams p, Surface road)
    {
        float mu = (p.MuFront + p.MuRear) * 0.5f;
        return mu * (road.Grip + (1f - road.Grip) * road.Loose * p.Offroad) * (1f - LooseDoubt * road.Loose);
    }

    /// <summary>Highest speed allowed now, given the corners within 90 segments ahead.
    /// `brakeG`: what the brakes alone can do (g), so better brakes let the driver brake later.</summary>
    static float SafeSpeed(Track track, int from, float grip, float brakeG, float skill, in Style style)
    {
        int n = track.Len;
        float seg = track.Length / n;
        float best = 80f;
        // planned braking stays well below the grip: the brake law lags a little
        float decel = BrakePlan * style.Brake * MathF.Min(grip, brakeG) * 9.81f * skill;
        for (int k = 1; k < 90; k++)
        {
            int i = (from + k) % n;
            // radius from the change of direction over 2 segments
            Vector2 d1 = track.Dir[(i + n - 1) % n], d2 = track.Dir[(i + 1) % n];
            float angle = MathF.Max(MathF.Abs(MathF.Atan2(V2.PerpDot(d1, d2), Vector2.Dot(d1, d2))), 1e-3f);
            float radius = 2f * seg / angle;
            float vCorner = MathF.Sqrt(grip * 9.81f * radius * skill * CornerMargin * style.Corner);
            float dist = k * seg;
            best = MathF.Min(best, MathF.Sqrt(vCorner * vCorner + 2f * decel * dist));
        }
        return Math.Clamp(best, 10f, 80f);
    }

    /// <summary>others: positions of the other cars, to overtake them.</summary>
    public Input Drive(Track track, Car car, in TrackPos tp, float grip, IReadOnlyList<Vector2> others, float dt)
    {
        int n = track.Len;
        float speed = car.Speed;
        Vector2 fwd = car.Forward;

        var style = Styles[Math.Clamp(StyleIndex, 0, Styles.Length - 1)].style;

        // overtaking: if a car is just ahead in our lane, move to the other side;
        // a defender covers the side of a car coming up behind
        float targetOffset = Lane;
        bool passing = false, beside = false;
        float room = track.Width * 0.5f - 2f;
        foreach (var pos in others)
        {
            Vector2 rel = pos - car.Pos;
            float ahead = Vector2.Dot(rel, fwd);
            if (ahead > 1f && ahead < style.Reach)
            {
                var other = track.LocateNear(pos, tp.Index);
                if (MathF.Abs(other.Offset - Offset) < style.Gap)
                {
                    targetOffset = other.Offset > 0f ? -room * 0.6f : room * 0.6f;
                    passing = true;
                }
            }
            else if (style.Defend && !passing && ahead < -1f && ahead > -12f)
            {
                var other = track.LocateNear(pos, tp.Index);
                targetOffset = Math.Clamp(other.Offset, -room * 0.5f, room * 0.5f);
            }
            if (MathF.Abs(ahead) < 4f && rel.Length() < 4.5f) beside = true;
        }
        float maxOff = MathF.Max(track.Width * 0.5f - 1.8f, 0f);
        Offset += Math.Clamp(Math.Clamp(targetOffset, -maxOff, maxOff) - Offset, -2f * dt, 2f * dt);

        // aim point ahead on the lane, further at speed (in metres, not segments)
        float seg = track.Length / n;
        int look = (int)MathF.Max(RoundAway((15.5f + speed * 0.93f) / seg), 2f);
        // shorten the aim in tight corners on narrow roads, so the straight line
        // to the aim point never leaves the road: the driver would cut the corner
        float margin = MathF.Max(track.Width * 0.5f - 1.5f, 0.5f);
        Vector2 target = track.Lateral(tp.Index + look, Offset);
        while (look > 2)
        {
            Vector2 chord = target - car.Pos;
            float len2 = MathF.Max(chord.LengthSquared(), 1e-3f);
            bool cuts = false;
            for (int j = 1; j < look && !cuts; j++)
            {
                Vector2 c = track.Center[(tp.Index + j) % n];
                float t = Math.Clamp(Vector2.Dot(c - car.Pos, chord) / len2, 0f, 1f);
                cuts = Vector2.Distance(car.Pos + chord * t, c) > margin;
            }
            if (!cuts) break;
            look--;
            target = track.Lateral(tp.Index + look, Offset);
        }
        Vector2 to = target - car.Pos;
        // > 0 when the target is on the car's left
        float err = WrapAngle(MathF.Atan2(to.X, to.Y) - car.Heading);
        float brakeG = car.P.BrakeForce / (car.P.Mass * 9.81f);
        float targetSpeed = SafeSpeed(track, tp.Index, grip, brakeG, Skill, style);
        float slip = MathF.Abs(car.SlipAngle());
        // traction control: cut the power as soon as the car starts to slide
        float traction = Math.Clamp((0.18f - slip) / 0.14f, 0f, 1f);
        float throttle = Math.Clamp((targetSpeed - speed) * 0.35f, 0f, 1f) * traction;
        // a careful driver lifts when wheel to wheel
        if (beside && StyleIndex == 1) throttle *= 0.85f;
        // firm brake as soon as the car is over the target speed, softer while turning hard
        float brake = Math.Clamp((speed - targetSpeed - 0.5f) * 0.6f, 0f, 1f) * Math.Clamp(1f - MathF.Min(MathF.Abs(err), 1f), 0.4f, 1f);
        // way off the line (spun, pushed): slow down and point back
        bool lost = MathF.Abs(err) > 1.4f;
        return new Input
        {
            Throttle = lost ? 0.35f : throttle,
            Brake = lost && speed > 8f ? 0.6f : brake,
            Steer = Math.Clamp(-err * 2.2f, -1f, 1f),
            Handbrake = false,
        };
    }

    /// <summary>One flying lap by an AI driver from just behind the line; returns (lap
    /// time, time off the road, lap done). The garage uses it to estimate a lap.</summary>
    public static (float time, float off, bool done) LapTime(Track track, Surface road, Surface offRoad, CarParams p, float skill, float lane)
    {
        // the game runs the AI once per frame and the physics 4 times
        const float dt = 1f / 240f;
        int n = track.Len;
        float grip = RoadGrip(p, road);
        var car = new Car(track.Lateral(n - 6, lane), track.HeadingAt(n - 6), p.Clone());
        var ai = new AiDriver(skill, lane);
        var tp = track.Locate(car.Pos);
        int progress = 0, last = tp.Index;
        float time = 0f, off = 0f;
        float limit = 240f * MathF.Max(track.Length / 1000f, 1f);
        while (progress < n && time < limit)
        {
            var input = ai.Drive(track, car, tp, grip, [], dt * 4f);
            var surface = track.OnTrack(tp) ? road : offRoad;
            car.Slope = track.Slope(car.Pos, tp);
            for (int k = 0; k < 4; k++) car.Step(input, surface, dt);
            time += dt * 4f;
            tp = track.LocateNear(car.Pos, tp.Index);
            if (!track.OnTrack(tp)) off += dt * 4f;
            int step = (tp.Index + n - last) % n;
            if (step < n / 2) progress += step;
            last = tp.Index;
        }
        return (time, off, progress >= n);
    }
}

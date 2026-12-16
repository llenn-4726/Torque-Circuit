// The track: a closed centre line built from the map's shape, with helpers
// to find where a car is, and the scenery placed around it.
// Port twin: ../rust/src/track.rs.

using System.Numerics;

namespace TorqueCircuit;

public struct TrackPos
{
    public int Index;
    /// <summary>0..1 along the segment</summary>
    public float T;
    /// <summary>signed distance from the centre line (m, + = left)</summary>
    public float Offset;
    /// <summary>unsigned distance from the centre line (m)</summary>
    public float Dist;
}

public sealed class Track
{
    public const int Segments = 360;
    public const int Checkpoints = 8;

    public readonly Vector2[] Center, Normal, Dir;
    public readonly float Width, Length;

    public Track(Shape shape, float width)
    {
        int n = Segments;
        Center = new Vector2[n];
        for (int i = 0; i < n; i++)
        {
            float t = i / (float)n * MathF.Tau;
            float r = shape.Base;
            foreach (var (a, f, p) in shape.Harmonics) r += a * MathF.Sin(f * t + p);
            Center[i] = new Vector2(r * MathF.Cos(t) * shape.StretchX, r * MathF.Sin(t));
        }
        Dir = new Vector2[n];
        Normal = new Vector2[n];
        for (int i = 0; i < n; i++)
        {
            var d = Vector2.Normalize(Center[(i + 1) % n] - Center[(i + n - 1) % n]);
            Dir[i] = d;
            // left of direction d=(sin h, cos h) is (cos h, -sin h) = (d.y, -d.x)
            Normal[i] = new Vector2(d.Y, -d.X);
        }
        float len = 0f;
        for (int i = 0; i < n; i++) len += Vector2.Distance(Center[i], Center[(i + 1) % n]);
        Width = width;
        Length = len;
    }

    public int Len => Center.Length;

    static int Wrap(int i, int n) => ((i % n) + n) % n;

    public Vector2 LeftEdge(int i, float extra) { i = Wrap(i, Len); return Center[i] + Normal[i] * (Width * 0.5f + extra); }
    public Vector2 RightEdge(int i, float extra) { i = Wrap(i, Len); return Center[i] - Normal[i] * (Width * 0.5f + extra); }

    /// <summary>Point at offset metres left of the centre line at index i.</summary>
    public Vector2 Lateral(int i, float offset) { i = Wrap(i, Len); return Center[i] + Normal[i] * offset; }

    public float HeadingAt(int i) { var d = Dir[Wrap(i, Len)]; return MathF.Atan2(d.X, d.Y); }

    public int CheckpointIndex(int cp) => cp * Len / Checkpoints;

    TrackPos Project(Vector2 p, int i)
    {
        int n = Len;
        Vector2 a = Center[i];
        Vector2 ab = Center[(i + 1) % n] - a;
        float t = Math.Clamp(Vector2.Dot(p - a, ab) / ab.LengthSquared(), 0f, 1f);
        Vector2 q = a + ab * t;
        Vector2 nrm = Vector2.Normalize(new Vector2(ab.Y, -ab.X));
        return new TrackPos { Index = i, T = t, Offset = Vector2.Dot(p - q, nrm), Dist = Vector2.Distance(p, q) };
    }

    /// <summary>Nearest point on the centre polyline.</summary>
    public TrackPos Locate(Vector2 p)
    {
        var best = new TrackPos { Dist = float.MaxValue };
        for (int i = 0; i < Len; i++)
        {
            var tp = Project(p, i);
            if (tp.Dist < best.Dist) best = tp;
        }
        return best;
    }

    /// <summary>Same as Locate, but only searches near a previous index (cheap, for every frame).</summary>
    public TrackPos LocateNear(Vector2 p, int hint)
    {
        int n = Len;
        var best = new TrackPos { Dist = float.MaxValue };
        for (int k = 0; k < 41; k++)
        {
            var tp = Project(p, (hint + n + k - 20) % n);
            if (tp.Dist < best.Dist) best = tp;
        }
        // lost (teleport, respawn): fall back to the full search
        return best.Dist > Width * 2f ? Locate(p) : best;
    }

    public bool OnTrack(in TrackPos tp) => tp.Dist <= Width * 0.5f + 0.6f;

    /// <summary>Distance from p to the closest centre point (cheap, approximate).</summary>
    public float MinCenterDistance(Vector2 p)
    {
        float best = float.MaxValue;
        foreach (var c in Center) best = MathF.Min(best, Vector2.Distance(c, p));
        return best;
    }

    /// <summary>Signed turn at index i: &lt; 0 when the track turns toward its left edge.</summary>
    public float TurnAt(int i)
    {
        int n = Len;
        return V2.PerpDot(Dir[(i + n - 1) % n], Dir[(i + 1) % n]);
    }
}

/// <summary>Tiny deterministic RNG so that both ports place scenery the same way.</summary>
public sealed class Rng(uint state)
{
    uint s = state;

    public float Next()
    {
        // xorshift32
        uint x = s;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        s = x;
        return (x >> 8) / (float)(1u << 24);
    }

    public float Range(float lo, float hi) => lo + (hi - lo) * Next();
}

public enum PropKind { Pine, Tree, Lamp, Cone, Rock, Cactus, Peak, Mesa, Grandstand }

public readonly record struct Prop(PropKind Kind, Vector2 Pos, float Scale, float Yaw, float Tint, float Radius);

public static class Scenery3
{
    /// <summary>Places the scenery of a map. density scales the number of small props (graphics quality).</summary>
    public static List<Prop> Generate(MapSpec map, Track track, float density)
    {
        var rng = new Rng(0x00C0_FFEE);
        var props = new List<Prop>();
        int n = track.Len;
        float clear = track.Width * 0.5f + 12f;

        void Scatter(int count, (PropKind k, float w)[] kinds, float area)
        {
            int target = (int)(count * density);
            int placed = 0, tries = 0;
            while (placed < target && tries < target * 20)
            {
                tries++;
                var pos = new Vector2(rng.Range(-area * 1.25f, area * 1.25f), rng.Range(-area, area));
                if (track.MinCenterDistance(pos) < clear) continue;
                float pick = rng.Next();
                float acc = 0f;
                var kind = kinds[0].k;
                foreach (var (k, w) in kinds)
                {
                    acc += w;
                    if (pick <= acc) { kind = k; break; }
                }
                float scale = rng.Range(0.8f, 1.3f);
                float radius = kind switch { PropKind.Rock => 1.2f * scale, PropKind.Cactus => 0.5f, _ => 0.45f };
                float yaw = rng.Range(0f, MathF.Tau);
                float tint = rng.Range(0.85f, 1.15f);
                props.Add(new Prop(kind, pos, scale, yaw, tint, radius));
                placed++;
            }
        }

        switch (map.Scenery)
        {
            case Scenery.NightCity:
            {
                Scatter(220, [(PropKind.Tree, 0.5f), (PropKind.Pine, 0.5f)], 400f);
                // lamps along the edges, alternating sides
                float side = 1f;
                for (int i = 0; i < n; i += 9)
                {
                    var p = side > 0f ? track.LeftEdge(i, 3f) : track.RightEdge(i, 3f);
                    float yaw = track.HeadingAt(i) + (side > 0f ? -MathF.PI / 2f : MathF.PI / 2f);
                    props.Add(new Prop(PropKind.Lamp, p, 1f, yaw, 1f, 0.35f));
                    side = -side;
                }
                // grandstand facing the start straight
                props.Add(new Prop(PropKind.Grandstand, track.RightEdge(6, 9f), 1f, track.HeadingAt(6), 1f, 0f));
                break;
            }
            case Scenery.Mountain:
                Scatter(380, [(PropKind.Pine, 0.8f), (PropKind.Rock, 0.2f)], 380f);
                for (int k = 0; k < 14; k++)
                {
                    float a = k / 14f * MathF.Tau + rng.Range(-0.15f, 0.15f);
                    float r = rng.Range(650f, 900f);
                    var pos = new Vector2(MathF.Cos(a) * r * 1.2f, MathF.Sin(a) * r);
                    float scale = rng.Range(0.8f, 1.5f), yaw = rng.Range(0f, MathF.Tau), tint = rng.Range(0.9f, 1.1f);
                    props.Add(new Prop(PropKind.Peak, pos, scale, yaw, tint, 0f));
                }
                break;
            case Scenery.Desert:
                Scatter(160, [(PropKind.Cactus, 0.6f), (PropKind.Rock, 0.4f)], 420f);
                for (int k = 0; k < 10; k++)
                {
                    float a = k / 10f * MathF.Tau + rng.Range(-0.2f, 0.2f);
                    float r = rng.Range(600f, 850f);
                    var pos = new Vector2(MathF.Cos(a) * r * 1.3f, MathF.Sin(a) * r);
                    float scale = rng.Range(0.8f, 1.4f), yaw = rng.Range(0f, MathF.Tau), tint = rng.Range(0.9f, 1.1f);
                    props.Add(new Prop(PropKind.Mesa, pos, scale, yaw, tint, 0f));
                }
                break;
        }

        // cones on the inside of the tight corners
        if (!map.Barriers)
        {
            for (int i = 0; i < n;)
            {
                float turn = track.TurnAt(i);
                if (MathF.Abs(turn) > 0.07f)
                {
                    var p = turn < 0f ? track.LeftEdge(i, 2f) : track.RightEdge(i, 2f);
                    props.Add(new Prop(PropKind.Cone, p, 1f, 0f, 1f, 0f));
                    i += 5;
                }
                else i++;
            }
        }
        return props;
    }
}

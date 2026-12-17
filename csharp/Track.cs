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

/// <summary>A variant of a circuit: driven the other way, narrower or wider, with its
/// alternative section (a chicane where the map defines one).</summary>
public struct Layout : IEquatable<Layout>
{
    /// <summary>Road width factor of a narrow (-1), normal and wide (+1) layout.</summary>
    public static readonly float[] WidthFactors = [0.85f, 1f, 1.2f];

    public bool Reverse { get; set; }
    /// <summary>-1 narrow, 0 normal, +1 wide</summary>
    public int Width { get; set; }
    public bool Alt { get; set; }

    public Layout(bool reverse, int width, bool alt) { Reverse = reverse; Width = width; Alt = alt; }

    /// <summary>Short code for record keys: "" for the standard layout, else letters.</summary>
    public readonly string Code()
    {
        string c = Reverse ? "r" : "";
        if (Width < 0) c += "n"; else if (Width > 0) c += "w";
        if (Alt) c += "a";
        return c;
    }

    public static Layout FromCode(string code) =>
        new(code.Contains('r'), code.Contains('n') ? -1 : code.Contains('w') ? 1 : 0, code.Contains('a'));

    public readonly float WidthFactor => WidthFactors[Math.Clamp(Width, -1, 1) + 1];

    /// <summary>"Inversé · étroit · variante", or "Tracé normal".</summary>
    public readonly string Label()
    {
        var parts = new List<string>();
        if (Reverse) parts.Add("inversé");
        if (Width < 0) parts.Add("étroit"); else if (Width > 0) parts.Add("large");
        if (Alt) parts.Add("variante");
        if (parts.Count == 0) return "Tracé normal";
        string t = string.Join(" · ", parts);
        return char.ToUpperInvariant(t[0]) + t[1..];
    }

    public void Sanitize() => Width = Math.Clamp(Width, -1, 1);

    /// <summary>Key of a circuit and its layout, for records and leaderboards: "1", "1ra"...</summary>
    public static string TrackKey(int map, Layout layout) => $"{map}{layout.Code()}";

    public readonly bool Equals(Layout o) => Reverse == o.Reverse && Width == o.Width && Alt == o.Alt;
    public override readonly bool Equals(object? o) => o is Layout l && Equals(l);
    public override readonly int GetHashCode() => HashCode.Combine(Reverse, Width, Alt);
    public static bool operator ==(Layout a, Layout b) => a.Equals(b);
    public static bool operator !=(Layout a, Layout b) => !a.Equals(b);
}

public sealed class Track
{
    public const int Checkpoints = 8;

    public readonly Vector2[] Center, Normal, Dir;
    public readonly float Width, Length;
    /// <summary>height of the road at each centre point (m)</summary>
    public readonly float[] Height;
    /// <summary>the hills around (see ReliefField)</summary>
    public readonly float Relief, ReliefScale;

    /// <summary>0 below e0, 1 above e1, smooth between.</summary>
    public static float Smoothstep(float e0, float e1, float x)
    {
        float t = Math.Clamp((x - e0) / (e1 - e0), 0f, 1f);
        return t * t * (3f - 2f * t);
    }

    /// <summary>Rolling hills: height (m) of the open ground at (x, z), up to about
    /// relief, the hills about scale metres apart. 0 on a flat map.</summary>
    public static float ReliefField(float x, float z, float relief, float scale)
    {
        if (relief == 0f) return 0f;
        float u = x / scale, v = z / scale;
        return relief * (0.5f * MathF.Sin(u + 0.7f) * MathF.Cos(v * 0.8f + 1.3f) + 0.3f * MathF.Sin((u * 0.6f + v) * 1.7f + 2.1f) + 0.2f * MathF.Sin((u - v * 0.7f) * 2.9f + 0.4f));
    }

    /// <summary>The standard layout of a shape.</summary>
    public Track(Shape shape, float width) : this(shape, width, null, false) { }

    /// <summary>A map in one of its layouts.</summary>
    public static Track ForMap(MapSpec map, Layout layout) =>
        new(map.Shape, map.Width * layout.WidthFactor, layout.Alt ? map.Alt : null, layout.Reverse);

    /// <summary>alt: (from, to, amplitude, half waves): a wavy section between the
    /// angles from and to (radians), faded in and out.</summary>
    Track(Shape shape, float width, (float t0, float t1, float amp, float waves)? alt, bool reverse)
    {
        int n = shape.Segments;
        Center = new Vector2[n];
        for (int i = 0; i < n; i++)
        {
            float t = i / (float)n * MathF.Tau;
            float r = shape.Base;
            foreach (var (a, f, p) in shape.Harmonics) r += a * MathF.Sin(f * t + p);
            if (alt is { } a2 && t > a2.t0 && t < a2.t1)
            {
                var (t0, t1, amp, waves) = a2;
                float u = (t - t0) / (t1 - t0);
                float sn = MathF.Sin(MathF.PI * u);
                r += amp * (sn * sn) * MathF.Sin(waves * MathF.PI * u);
            }
            Center[i] = new Vector2(r * MathF.Cos(t) * shape.StretchX, r * MathF.Sin(t));
        }
        if (reverse)
        {
            // the other way round; index 0 (the start line) stays where it is
            var old = Center;
            Center = new Vector2[n];
            for (int i = 0; i < n; i++) Center[i] = old[(n - i) % n];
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
        // the road follows the hills, smoothed over about 60 m so that it climbs
        // and dips without steps
        Relief = shape.Relief;
        ReliefScale = shape.ReliefScale;
        Height = new float[n];
        for (int i = 0; i < n; i++) Height[i] = ReliefField(Center[i].X, Center[i].Y, Relief, ReliefScale);
        if (Relief != 0f)
        {
            int r = Math.Max((int)MathF.Round(30f / (len / n), MidpointRounding.AwayFromZero), 1);
            for (int pass = 0; pass < 3; pass++)
            {
                var prev = (float[])Height.Clone();
                for (int i = 0; i < n; i++)
                {
                    float sum = 0f;
                    for (int k = 0; k <= 2 * r; k++) sum += prev[(i + n + k - r) % n];
                    Height[i] = sum / (2 * r + 1);
                }
            }
        }
    }

    /// <summary>Height of the road at a located point.</summary>
    public float RoadHeight(in TrackPos tp)
    {
        int n = Len, i = Wrap(tp.Index, n);
        return Height[i] + (Height[(i + 1) % n] - Height[i]) * tp.T;
    }

    /// <summary>Height of the ground at p (tp: p located on the track): the road's
    /// height on it, a shallow ditch beside it, the rolling hills further away.</summary>
    public float GroundHeight(Vector2 p, in TrackPos tp)
    {
        float road = RoadHeight(tp);
        float off = tp.Dist - Width * 0.5f;
        if (Relief == 0f || off <= 0f) return road;
        float low = road - 0.25f * Smoothstep(0f, 6f, off);
        return low + (ReliefField(p.X, p.Y, Relief, ReliefScale) - low) * Smoothstep(2f, 40f, off);
    }

    /// <summary>Slope of the ground at p as (dh/dx, dh/dz): gravity pulls a car down it.</summary>
    public Vector2 Slope(Vector2 p, in TrackPos tp)
    {
        if (Relief == 0f) return Vector2.Zero;
        int n = Len, i = Wrap(tp.Index, n), j = (i + 1) % n;
        var road = Dir[i] * ((Height[j] - Height[i]) / MathF.Max(Vector2.Distance(Center[i], Center[j]), 0.01f));
        float w = Smoothstep(2f, 40f, tp.Dist - Width * 0.5f);
        if (w <= 0f) return road;
        float F(float x, float z) => ReliefField(x, z, Relief, ReliefScale);
        var field = new Vector2(F(p.X + 0.5f, p.Y) - F(p.X - 0.5f, p.Y), F(p.X, p.Y + 0.5f) - F(p.X, p.Y - 0.5f));
        return road + (field - road) * w;
    }

    /// <summary>Height of the ground under a car and how it tilts the car:
    /// (y, pitch, roll), pitch > 0 nose down, roll > 0 left side up.</summary>
    public (float y, float pitch, float roll) Tilt(Vector2 p, float heading, in TrackPos tp)
    {
        var g = Slope(p, tp);
        var f = new Vector2(MathF.Sin(heading), MathF.Cos(heading));
        var l = new Vector2(MathF.Cos(heading), -MathF.Sin(heading));
        return (GroundHeight(p, tp), -MathF.Atan(Vector2.Dot(g, f)), MathF.Atan(Vector2.Dot(g, l)));
    }

    /// <summary>Climb of the road at index i (m per m, &lt; 0 downhill).</summary>
    public float Grade(int i)
    {
        int n = Len;
        i = Wrap(i, n);
        int j = (i + 1) % n;
        return (Height[j] - Height[i]) / MathF.Max(Vector2.Distance(Center[i], Center[j]), 0.01f);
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

    /// <summary>The turn averaged over 2 * half + 1 segments around i: how much of a corner i is in.</summary>
    public float BendAt(int i, int half)
    {
        int n = Len;
        float sum = 0f;
        for (int k = 0; k <= 2 * half; k++) sum += TurnAt((i + n + k - half) % n);
        return sum / (2 * half + 1);
    }

    /// <summary>Radius (m) of the tightest corner, from the smoothed bend.</summary>
    public float TightestRadius()
    {
        float seg = Length / Len, best = float.MaxValue;
        for (int i = 0; i < Len; i++) best = MathF.Min(best, 2f * seg / MathF.Max(MathF.Abs(BendAt(i, 3)), 1e-4f));
        return best;
    }

    /// <summary>Offset of the racing line (m, + = left) at each index: toward the inside of the corners.</summary>
    public float[] RacingLine()
    {
        float half = Width * 0.5f;
        var line = new float[Len];
        for (int i = 0; i < Len; i++) line[i] = Math.Clamp(-BendAt(i, 10) * 70f, -(half - 2.4f), half - 2.4f);
        return line;
    }

    /// <summary>The corners: (apex index, turn there), where the bend goes past threshold.</summary>
    public List<(int apex, float turn)> Corners(float threshold)
    {
        int n = Len;
        var bend = new float[n];
        for (int i = 0; i < n; i++) bend[i] = BendAt(i, 3);
        // start on a straight so that no corner is cut in two
        int start = 0;
        for (int i = 0; i < n; i++)
            if (MathF.Abs(bend[i]) <= threshold) { start = i; break; }
        var outList = new List<(int, float)>();
        (int, float)? best = null;
        for (int k = 0; k < n; k++)
        {
            int i = (start + k) % n;
            if (MathF.Abs(bend[i]) > threshold)
            {
                if (best is not var (_, b) || MathF.Abs(bend[i]) > MathF.Abs(b)) best = (i, bend[i]);
            }
            else if (best is { } done)
            {
                outList.Add(done);
                best = null;
            }
        }
        if (best is { } last) outList.Add(last);
        return outList;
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

/// <summary>Building: a tower of the city skyline (scale: height / 40 m); TyreStack: old tyres on
/// the outside of a corner; Billboard: an advertising board facing the track; BrakeBoard: a
/// braking marker (scale: 3, 2 or 1 bars for 150, 100, 50 m); Fence: wooden, along the road
/// (scale: its length); Pole: a telegraph pole, the wires run Scale metres along Yaw.</summary>
public enum PropKind { Pine, Tree, Lamp, Cone, Rock, Cactus, Peak, Mesa, Grandstand, Building, TyreStack, Billboard, BrakeBoard, Fence, Bush, Chalet, Dune, Pole, WaterTower }

public static class PropKinds
{
    /// <summary>Big pieces of the horizon: drawn at any distance.</summary>
    public static bool Far(this PropKind k) => k is PropKind.Peak or PropKind.Mesa or PropKind.Building or PropKind.Dune;
}

/// <summary>A piece of scenery; Radius: collision radius (0 = no collision); Y: height of its foot (the ground under it).</summary>
public readonly record struct Prop(PropKind Kind, Vector2 Pos, float Scale, float Yaw, float Tint, float Radius, float Y = 0f);

/// <summary>A long stage (over 2 km): its scenery is spread over the whole area. K: length in km
/// (more props); Extent: half size of the area (m, x is 1.25 times wider); Ring: mountains this much further out.</summary>
readonly record struct Long(float K, float Extent, float Ring)
{
    public static Long? Of(Track track)
    {
        if (track.Length < 2000f) return null;
        float ext = 0f;
        foreach (var c in track.Center) ext = MathF.Max(MathF.Max(ext, MathF.Abs(c.X) / 1.25f), MathF.Abs(c.Y));
        ext += 150f;
        return new Long(track.Length / 1000f, ext, (ext + 350f) / 650f);
    }
}

public static class Scenery3
{
    /// <summary>Places the scenery of a map. density scales the number of small props (graphics quality).</summary>
    public static List<Prop> Generate(MapSpec map, Track track, float density)
    {
        var rng = new Rng(0x00C0_FFEE);
        var props = new List<Prop>();
        int n = track.Len;
        float clear = track.Width * 0.5f + 12f;
        // a long stage: scenery over its whole area, but only near the road
        var longStage = Long.Of(track);

        void Scatter(int count, (PropKind k, float w)[] kinds, float area)
        {
            if (longStage is { } l)
            {
                count = (int)(count * l.K);
                area = l.Extent;
            }
            int target = (int)(count * density);
            int placed = 0, tries = 0;
            while (placed < target && tries < target * 20)
            {
                tries++;
                var pos = new Vector2(rng.Range(-area * 1.25f, area * 1.25f), rng.Range(-area, area));
                float dist = track.MinCenterDistance(pos);
                if (dist < clear || (longStage is not null && dist > 190f)) continue;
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
                    float r = rng.Range(650f, 900f) * (longStage?.Ring ?? 1f);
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

        Decor(map, track, density, props);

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
        // on hills: each prop stands on the ground, trees and houses a little sunk in
        if (track.Relief != 0f)
        {
            for (int k = 0; k < props.Count; k++)
            {
                var p = props[k];
                var tp = track.Locate(p.Pos);
                float sink = p.Kind is PropKind.Pine or PropKind.Tree or PropKind.Rock or PropKind.Chalet ? 0.4f : 0f;
                props[k] = p with { Y = track.GroundHeight(p.Pos, tp) - sink };
            }
        }
        return props;
    }

    /// <summary>Braking markers on the mountain road stand behind the guard rails.</summary>
    const float RailBehind = 2.5f;

    /// <summary>The extra scenery of each map, with its own random numbers (so the older
    /// props keep their places): skyline, tyre stacks, boards, fences, bushes,
    /// chalets, dunes, telegraph poles.</summary>
    static void Decor(MapSpec map, Track track, float density, List<Prop> props)
    {
        var rng = new Rng(0xDEC0_2026);
        int n = track.Len;
        float seg = track.Length / n;
        float half = track.Width * 0.5f;
        var longStage = Long.Of(track);
        int Count(int c) => (int)(c * density * (longStage?.K ?? 1f));
        // a point beside the road: d metres past the edge, on the given side
        Vector2 Beside(int i, bool left, float d) => left ? track.LeftEdge(i, d) : track.RightEdge(i, d);
        var corners = track.Corners(0.08f);
        // braking markers before the sharpest corners, on the outside
        void Markers(float gap)
        {
            foreach (var (apex, turn) in corners)
            {
                if (MathF.Abs(turn) <= 0.1f) continue;
                foreach (var (bars, d) in new[] { (3f, 150f), (2f, 100f), (1f, 50f) })
                {
                    int i = (apex + n - (int)AiDriver.RoundAway(d / seg) % n) % n;
                    // turn < 0 bends toward the left edge: the outside is on the right
                    props.Add(new Prop(PropKind.BrakeBoard, Beside(i, turn > 0f, gap), bars, track.HeadingAt(i), 1f, 0f));
                }
            }
        }
        switch (map.Scenery)
        {
            case Scenery.NightCity:
            {
                // skyline around the circuit
                const int towers = 46;
                for (int k = 0; k < towers; k++)
                {
                    float a = k / (float)towers * MathF.Tau + rng.Range(-0.06f, 0.06f);
                    float r = rng.Range(340f, 620f);
                    var pos = new Vector2(MathF.Cos(a) * r * 1.3f, MathF.Sin(a) * r);
                    float scale = rng.Range(0.6f, 3f);
                    float yaw = rng.Range(0f, MathF.PI / 2f);
                    float tint = rng.Range(0.8f, 1.2f);
                    if (track.MinCenterDistance(pos) > 90f) props.Add(new Prop(PropKind.Building, pos, scale, yaw, tint, 0f));
                }
                // tyre stacks on the outside of the corners
                foreach (var (apex, turn) in corners)
                    foreach (int di in new[] { -5, 0, 5 })
                    {
                        int i = ((apex + di) % n + n) % n;
                        props.Add(new Prop(PropKind.TyreStack, Beside(i, turn > 0f, 7f), 1f, rng.Range(0f, MathF.Tau), rng.Range(0.85f, 1.15f), 0.9f));
                    }
                // advertising boards along the straights
                bool side = true;
                int step = (int)(30f / MathF.Max(density, 0.3f));
                for (int i = 10; i < n; i += step)
                {
                    if (MathF.Abs(track.BendAt(i, 3)) >= 0.04f) continue;
                    float yaw = track.HeadingAt(i) + (side ? -MathF.PI / 2f : MathF.PI / 2f);
                    props.Add(new Prop(PropKind.Billboard, Beside(i, side, 12f), 1f, yaw, rng.Range(0f, 1f), 0f));
                    side = !side;
                }
                Markers(4f);
                break;
            }
            case Scenery.Mountain:
            {
                // bushes near the road
                for (int k = 0, c = Count(170); k < c; k++)
                {
                    int i = (int)(rng.Next() * n) % n;
                    bool left = rng.Next() < 0.5f;
                    var pos = Beside(i, left, rng.Range(5f, 45f));
                    if (track.MinCenterDistance(pos) > half + 4f)
                        props.Add(new Prop(PropKind.Bush, pos, rng.Range(0.7f, 1.4f), rng.Range(0f, MathF.Tau), rng.Range(0.85f, 1.15f), 0f));
                }
                // wooden fences beside the gentle parts (flat roads only: they do not follow slopes)
                for (int i = track.Relief != 0f ? n : 0; i < n; i += 4)
                {
                    if (MathF.Abs(track.BendAt(i, 3)) >= 0.045f) continue;
                    int j = (i + 3) % n;
                    foreach (bool left in new[] { true, false })
                    {
                        Vector2 a = Beside(i, left, 8f), b = Beside(j, left, 8f);
                        var d = b - a;
                        if (track.MinCenterDistance(a) > half + 6f)
                            props.Add(new Prop(PropKind.Fence, a, d.Length(), MathF.Atan2(d.X, d.Y), 1f, 0f));
                    }
                }
                // chalets on the slopes
                for (int k = 0, c = longStage is { } ls ? (int)(7f * ls.K) : 7; k < c; k++)
                {
                    int i = (int)(rng.Next() * n) % n;
                    var pos = Beside(i, rng.Next() < 0.5f, rng.Range(45f, 95f));
                    if (track.MinCenterDistance(pos) > half + 35f)
                        props.Add(new Prop(PropKind.Chalet, pos, rng.Range(0.9f, 1.2f), rng.Range(0f, MathF.Tau), rng.Range(0.9f, 1.1f), 0f));
                }
                Markers(RailBehind);
                break;
            }
            case Scenery.Desert:
            {
                // dunes in the distance
                for (int k = 0; k < 26; k++)
                {
                    float a = rng.Range(0f, MathF.Tau);
                    float r = rng.Range(260f, 620f);
                    var pos = new Vector2(MathF.Cos(a) * r * 1.3f, MathF.Sin(a) * r);
                    if (track.MinCenterDistance(pos) > 120f)
                        props.Add(new Prop(PropKind.Dune, pos, rng.Range(0.7f, 1.6f), rng.Range(0f, MathF.PI), rng.Range(0.9f, 1.1f), 0f));
                }
                // a telegraph line beside the road
                var poles = new List<Vector2>();
                for (int i = 0; i < n; i += 10)
                {
                    var p = track.RightEdge(i, 16f);
                    poles.Add(track.MinCenterDistance(p) > half + 12f ? p : new Vector2(float.NaN, float.NaN));
                }
                for (int k = 0; k < poles.Count; k++)
                {
                    Vector2 p = poles[k], q = poles[(k + 1) % poles.Count];
                    if (float.IsNaN(p.X)) continue;
                    var d = q - p;
                    var (span, yaw) = float.IsNaN(q.X) || d.Length() > 70f ? (0f, 0f) : (d.Length(), MathF.Atan2(d.X, d.Y));
                    props.Add(new Prop(PropKind.Pole, p, span, yaw, rng.Range(0.9f, 1.1f), 0.25f));
                }
                // dry bushes
                for (int k = 0, c = Count(140); k < c; k++)
                {
                    int i = (int)(rng.Next() * n) % n;
                    var pos = Beside(i, rng.Next() < 0.5f, rng.Range(6f, 70f));
                    if (track.MinCenterDistance(pos) > half + 5f)
                        props.Add(new Prop(PropKind.Bush, pos, rng.Range(0.5f, 1f), rng.Range(0f, MathF.Tau), rng.Range(0.85f, 1.15f), 0f));
                }
                // a water tower near the start
                props.Add(new Prop(PropKind.WaterTower, track.RightEdge(24, 34f), 1f, track.HeadingAt(24), 1f, 0f));
                break;
            }
        }
    }
}

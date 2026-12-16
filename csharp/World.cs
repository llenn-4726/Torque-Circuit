// The 3D world of a map: ground, road, kerbs, guard rails, scenery (baked
// once into static meshes), the start gantry, and the car models.
// Port twin: ../rust/src/world.rs.

using System.Numerics;
using Raylib_cs;
using static TorqueCircuit.Gfx;

namespace TorqueCircuit;

/// <summary>Where and how to draw one car.</summary>
public struct CarPose
{
    public Vector2 Pos;
    public float Heading, Steer, Roll, Pitch, WheelSpin;
    public bool Braking;
}

public sealed class World : IDisposable
{
    /// <summary>Guard rails stand this far outside the road edge.</summary>
    public const float RailGap = 0.8f;

    public readonly MapSpec Map;
    public readonly int MapIndex;
    public readonly Track Track;
    public readonly Light Light;
    public readonly List<Prop> Props;
    List<Mesh> staticMeshes = [];
    /// <summary>world bounds of the track, for the minimap</summary>
    public Vector2 Min, Max;
    readonly List<Vector3> lamps = [];
    readonly List<(Vector3 p, float s)> stars = [];
    readonly bool gpu;

    /// <summary>quality 0..2 scales the amount of small scenery; gpu = false for the self-test.</summary>
    public World(int mapIndex, int quality, bool gpu = true)
    {
        MapIndex = mapIndex;
        Map = Maps.All[mapIndex];
        Track = new Track(Map.Shape, Map.Width);
        Light = Light.FromMap(Map.Light);
        float density = new[] { 0.45f, 0.75f, 1f }[Math.Clamp(quality, 0, 2)];
        Props = Scenery3.Generate(Map, Track, density);
        Min = new Vector2(float.MaxValue);
        Max = new Vector2(float.MinValue);
        foreach (var p in Track.Center)
        {
            Min = Vector2.Min(Min, p);
            Max = Vector2.Max(Max, p);
        }
        this.gpu = gpu;
        if (gpu) BuildStatic();
    }

    public void Dispose()
    {
        if (gpu) UnloadMeshes(staticMeshes);
    }

    void BuildStatic()
    {
        var map = Map;
        var t = Track;
        int n = t.Len;
        var oldLight = Gfx.Light;
        Gfx.Light = Light;
        BeginCapture();
        var rng = new Rng(0x5EED_1234);

        // ground: big tiles in two tones
        const float tile = 60f;
        for (int ix = -20; ix < 20; ix++)
            for (int iz = -17; iz < 17; iz++)
            {
                float x0 = ix * tile, z0 = iz * tile, y = -0.05f;
                var c = (ix + iz) % 2 == 0 ? map.Ground0 : map.Ground1;
                LitQuad(new(x0, y, z0), new(x0 + tile, y, z0), new(x0 + tile, y, z0 + tile), new(x0, y, z0 + tile), Rgb(c));
            }

        // road, with a slight random tint per segment
        for (int i = 0; i < n; i++)
        {
            int j = (i + 1) % n;
            float k = rng.Range(-0.06f, 0.06f);
            var c = Scale(Rgb(map.RoadColor), 1f + k);
            LitQuad(To3(t.RightEdge(i, 0f), 0f), To3(t.RightEdge(j, 0f), 0f), To3(t.LeftEdge(j, 0f), 0f), To3(t.LeftEdge(i, 0f), 0f), c);
        }

        // edges: kerbs (circuit, canyon berms) or painted lines (mountain road)
        for (int i = 0; i < n; i++)
        {
            int j = (i + 1) % n;
            if (map.Barriers)
            {
                var white = Rgb(235, 235, 235);
                foreach (float side in new[] { 1f, -1f })
                {
                    Vector2 E(int idx, float d) => t.Lateral(idx, side * (t.Width * 0.5f - d));
                    LitQuad(To3(E(i, 0.3f), 0.01f), To3(E(j, 0.3f), 0.01f), To3(E(j, 0.5f), 0.01f), To3(E(i, 0.5f), 0.01f), white);
                }
                // dashed centre line
                if (i % 4 < 2)
                    LitQuad(To3(t.Lateral(i, -0.1f), 0.01f), To3(t.Lateral(j, -0.1f), 0.01f), To3(t.Lateral(j, 0.1f), 0.01f), To3(t.Lateral(i, 0.1f), 0.01f), Rgb(240, 210, 60));
            }
            else
            {
                var c = i % 2 == 0 ? map.Kerb0 : map.Kerb1;
                float w = map.Scenery == Scenery.Desert ? 2.2f : 1.3f;
                foreach (bool left in new[] { true, false })
                {
                    Vector2 E(int idx, float d) => left ? t.LeftEdge(idx, d) : t.RightEdge(idx, d);
                    LitQuad(To3(E(i, 0f), 0.012f), To3(E(j, 0f), 0.012f), To3(E(j, w), 0.012f), To3(E(i, w), 0.012f), Rgb(c));
                }
            }
        }

        // chequered start line
        Vector2 c0 = t.Center[0], n0 = t.Normal[0], d0 = t.Dir[0];
        int cols = (int)AiDriver.RoundAway(t.Width);
        float cw = t.Width / cols;
        for (int row = 0; row < 2; row++)
            for (int col = 0; col < cols; col++)
            {
                var p = c0 + n0 * (-t.Width * 0.5f + col * cw) + d0 * (row * 0.9f - 0.9f);
                var c = (row + col) % 2 == 0 ? Color.White : Rgba(0.08f, 0.08f, 0.08f, 1f);
                LitQuad(To3(p, 0.02f), To3(p + n0 * cw, 0.02f), To3(p + n0 * cw + d0 * 0.9f, 0.02f), To3(p + d0 * 0.9f, 0.02f), c);
            }
        // grid boxes behind the line
        for (int slot = 0; slot < 6; slot++)
        {
            var (idx, lane) = GridSlot(t, slot);
            var p = t.Lateral(idx, lane);
            var d = t.Dir[idx];
            var nm = t.Normal[idx];
            var line = Rgba(0.9f, 0.9f, 0.9f, 1f);
            LitQuad(To3(p + d * 2.6f - nm * 1.3f, 0.015f), To3(p + d * 2.6f + nm * 1.3f, 0.015f), To3(p + d * 2.3f + nm * 1.3f, 0.015f), To3(p + d * 2.3f - nm * 1.3f, 0.015f), line);
        }

        // guard rails: posts every 2 segments, a double rail between
        if (map.Barriers)
        {
            var steel = Rgb(175, 180, 188);
            foreach (float side in new[] { 1f, -1f })
            {
                float off = side * (t.Width * 0.5f + RailGap);
                for (int i = 0; i < n; i++)
                {
                    int j = (i + 1) % n;
                    Vector2 a = t.Lateral(i, off), c = t.Lateral(j, off);
                    foreach (var (y0, y1) in new[] { (0.45f, 0.62f), (0.68f, 0.8f) })
                    {
                        LitQuad(To3(a, y0), To3(c, y0), To3(c, y1), To3(a, y1), steel);
                        LitQuad(To3(c, y0), To3(a, y0), To3(a, y1), To3(c, y1), steel);
                    }
                    if (i % 2 == 0)
                        Cube(Tr(To3(t.Lateral(i, off + side * 0.12f), 0f)), new(0f, 0.42f, 0f), new(0.14f, 0.84f, 0.14f), Rgb(90, 92, 98));
                }
            }
        }

        // light pools under the lamps (night)
        foreach (var p in Props)
        {
            if (p.Kind != PropKind.Lamp) continue;
            var dir = new Vector2(MathF.Sin(p.Yaw), MathF.Cos(p.Yaw));
            var head = p.Pos + dir * 2.2f;
            lamps.Add(To3(head, 8.1f));
            if (map.Night) Disc(To3(head, 0.03f), 11f, 18, Rgba(1f, 0.85f, 0.55f, 0.32f), Rgba(1f, 0.85f, 0.55f, 0f));
        }

        // scenery
        foreach (var p in Props) DrawProp(p, map);

        // stars
        if (map.Night)
            for (int k = 0; k < 500; k++)
            {
                float a = rng.Range(0f, MathF.Tau), el = rng.Range(0.08f, 1.3f);
                const float r = 1800f;
                stars.Add((new Vector3(MathF.Sin(a) * MathF.Cos(el) * r, MathF.Sin(el) * r, MathF.Cos(a) * MathF.Cos(el) * r), rng.Range(2f, 6f)));
            }

        staticMeshes = EndCapture();
        Gfx.Light = oldLight;
    }

    /// <summary>Sky: a gradient dome around the camera, drawn first in the 3D pass
    /// (a 2D gradient would fill the depth buffer and hide the world). Clear with Horizon() first.</summary>
    public void DrawSky(Vector3 cam)
    {
        var top = Rgb(Map.Sky);
        var horizon = Horizon();
        (float r, float y, Color c)[] rings = [(2400f, -300f, horizon), (2400f, 250f, horizon), (1900f, 1100f, top), (0f, 1700f, top)];
        const int sides = 24;
        Begin();
        for (int r = 0; r < rings.Length - 1; r++)
        {
            var (r0, y0, c0) = rings[r];
            var (r1, y1, c1) = rings[r + 1];
            for (int i = 0; i < sides; i++)
            {
                float a0 = i / (float)sides * MathF.Tau, a1 = (i + 1) / (float)sides * MathF.Tau;
                Vector3 P(float rad, float y, float a) => new(cam.X + MathF.Sin(a) * rad, cam.Y + y, cam.Z + MathF.Cos(a) * rad);
                TriColors(P(r0, y0, a0), P(r0, y0, a1), P(r1, y1, a1), c0, c0, c1);
                if (r1 > 0f) TriColors(P(r0, y0, a0), P(r1, y1, a1), P(r1, y1, a0), c0, c1, c1);
            }
        }
        End();
        Rlgl.DrawRenderBatchActive();
    }

    /// <summary>Sky colour at the horizon (also the clear colour).</summary>
    public Color Horizon()
    {
        var top = Rgb(Map.Sky);
        float k = Map.Night ? 0.15f : 0.45f;
        return new Color((byte)(top.R + (255 - top.R) * k), (byte)(top.G + (255 - top.G) * k), (byte)(top.B + (255 - top.B) * k), (byte)255);
    }

    /// <summary>Everything that does not move. Call inside the 3D mode.</summary>
    public void DrawStatic(Billboards glows, Vector3 cam)
    {
        DrawMeshes(staticMeshes);
        if (!Map.Night) return;
        foreach (var (p, s) in stars) glows.Push(p + new Vector3(cam.X, 0f, cam.Z), s, Rgba(1f, 1f, 1f, 0.8f));
        foreach (var l in lamps)
            if (Vector3.DistanceSquared(l, cam) < 500f * 500f) glows.Push(l, 3.2f, Rgba(1f, 0.9f, 0.65f, 0.9f));
    }

    /// <summary>Start gantry with five red lights; litCount 0..5, green after the start.</summary>
    public void DrawGantry(int litCount, bool green)
    {
        var t = Track;
        var m = Chain(Tr(To3(t.Center[0], 0f)), RotY(t.HeadingAt(0)));
        float half = t.Width * 0.5f + 2f;
        var frame = Rgb(55, 56, 62);
        foreach (float side in new[] { -1f, 1f }) Cube(m, new(side * half, 3.6f, 0f), new(0.6f, 7.2f, 0.6f), frame);
        Cube(m, new(0f, 6.8f, 0f), new(half * 2f + 0.6f, 1.2f, 0.6f), Rgba(0.12f, 0.12f, 0.14f, 1f));
        for (int k = 0; k < 5; k++)
        {
            float x = (k - 2f) * 1.1f;
            var c = green ? Rgba(0.2f, 1f, 0.3f, 1f) : k < litCount ? Rgba(1f, 0.12f, 0.08f, 1f) : Rgba(0.2f, 0.05f, 0.05f, 1f);
            Cube(m, new(x, 6.8f, -0.32f), new(0.7f, 0.7f, 0.05f), c, true);
        }
        // checkpoint banners: thin posts at every sector
        for (int cp = 1; cp < Track.Checkpoints; cp++)
        {
            int i = t.CheckpointIndex(cp);
            var mm = Chain(Tr(To3(t.Center[i], 0f)), RotY(t.HeadingAt(i)));
            var c = Map.Night ? Rgba(0.3f, 0.6f, 1f, 1f) : Rgb(230, 230, 235);
            foreach (float side in new[] { -1f, 1f }) Cube(mm, new(side * half, 2.5f, 0f), new(0.3f, 5f, 0.3f), c, Map.Night);
        }
    }

    /// <summary>Grid slot (0 = pole): track index and lateral offset.</summary>
    public static (int idx, float lane) GridSlot(Track track, int slot)
    {
        int n = track.Len;
        float seg = track.Length / n;
        int row = slot / 2;
        int back = (int)AiDriver.RoundAway((8f + row * 8f + slot % 2 * 4f) / seg);
        float lane = slot % 2 == 0 ? track.Width * 0.22f : -track.Width * 0.22f;
        return ((n - back) % n, lane);
    }

    static void DrawProp(Prop p, MapSpec map)
    {
        var m = Chain(Tr(To3(p.Pos, 0f)), RotY(p.Yaw));
        float s = p.Scale, t = p.Tint;
        var wood = Rgba(0.38f * t, 0.26f * t, 0.16f * t, 1f);
        switch (p.Kind)
        {
            case PropKind.Pine:
            {
                float h = 9f * s;
                Cylinder(m, Vector3.Zero, 0.3f, 0.22f, h * 0.35f, 5, wood, false);
                bool snowy = map.Scenery == Scenery.Mountain;
                for (int k = 0; k < 3; k++)
                {
                    var green = snowy ? Rgba(0.10f * t, (0.30f + k * 0.04f) * t, 0.20f * t, 1f) : Rgba(0.08f * t, (0.26f + k * 0.04f) * t, 0.14f * t, 1f);
                    Cylinder(m, new(0f, h * (0.2f + k * 0.22f), 0f), 2.4f * s * (1f - k * 0.25f), 0f, h * 0.42f, 7, green, true);
                }
                break;
            }
            case PropKind.Tree:
            {
                float h = 8f * s;
                Cylinder(m, Vector3.Zero, 0.32f, 0.25f, h * 0.45f, 5, wood, false);
                var green = Rgba(0.16f * t, 0.36f * t, 0.16f * t, 1f);
                Cube(m, new(0f, h * 0.62f, 0f), new(4.4f * s, h * 0.42f, 4.4f * s), green);
                Cube(m, new(0f, h * 0.88f, 0f), new(2.8f * s, h * 0.2f, 2.8f * s), green);
                break;
            }
            case PropKind.Lamp:
            {
                var pole = Rgb(70, 72, 80);
                Cylinder(m, Vector3.Zero, 0.14f, 0.1f, 8.2f, 6, pole, false);
                Cube(m, new(0f, 8.2f, 1.1f), new(0.14f, 0.14f, 2.3f), pole);
                var head = map.Night ? Rgba(1f, 0.92f, 0.7f, 1f) : Rgb(200, 200, 190);
                Cube(m, new(0f, 8.05f, 2.2f), new(0.5f, 0.18f, 0.8f), head, map.Night);
                break;
            }
            case PropKind.Cone:
            {
                var orange = Rgba(1f, 0.45f, 0.05f, 1f);
                Cube(m, new(0f, 0.03f, 0f), new(0.5f, 0.06f, 0.5f), orange);
                Cylinder(m, new(0f, 0.06f, 0f), 0.2f, 0.04f, 0.65f, 7, orange, false);
                Cylinder(m, new(0f, 0.3f, 0f), 0.14f, 0.11f, 0.12f, 7, Color.White, false);
                break;
            }
            case PropKind.Rock:
            {
                var c = map.Scenery == Scenery.Desert ? Rgba(0.62f * t, 0.38f * t, 0.26f * t, 1f) : Rgba(0.48f * t, 0.47f * t, 0.46f * t, 1f);
                Cylinder(m, Vector3.Zero, 1.3f * s, 0.6f * s, 1.3f * s, 5, c, true);
                break;
            }
            case PropKind.Cactus:
            {
                var green = Rgba(0.25f * t, 0.50f * t, 0.25f * t, 1f);
                float h = 3.6f * s;
                Cylinder(m, Vector3.Zero, 0.32f, 0.28f, h, 7, green, true);
                Cube(m, new(0.6f, h * 0.45f, 0f), new(0.9f, 0.36f, 0.36f), green);
                Cube(m, new(0.95f, h * 0.6f, 0f), new(0.32f, h * 0.35f, 0.32f), green);
                Cube(m, new(-0.5f, h * 0.6f, 0f), new(0.7f, 0.32f, 0.32f), green);
                Cube(m, new(-0.8f, h * 0.72f, 0f), new(0.3f, h * 0.28f, 0.3f), green);
                break;
            }
            case PropKind.Peak:
            {
                var rock = Rgba(0.42f * t, 0.44f * t, 0.5f * t, 1f);
                float r = 210f * s, h = 260f * s;
                Cylinder(m, new(0f, -1f, 0f), r, 0f, h, 9, rock, false);
                Cylinder(m, new(0f, h * 0.68f - 1f, 0f), r * 0.33f, 0f, h * 0.33f, 9, Rgb(240, 244, 250), false);
                break;
            }
            case PropKind.Mesa:
            {
                var red = Rgba(0.70f * t, 0.36f * t, 0.22f * t, 1f);
                float r = 110f * s, h = 85f * s;
                Cylinder(m, new(0f, -1f, 0f), r, r * 0.82f, h * 0.6f, 8, red, false);
                var band = Rgba(0.82f * t, 0.5f * t, 0.32f * t, 1f);
                Cylinder(m, new(0f, h * 0.6f - 1f, 0f), r * 0.82f, r * 0.72f, h * 0.4f, 8, band, true);
                break;
            }
            case PropKind.Grandstand:
            {
                // local +z runs along the track, the road is on local +x
                var concrete = Rgb(150, 150, 158);
                var crowd = new Rng(0xFA25);
                for (int row = 0; row < 6; row++)
                {
                    float x = -1f - row * 1.6f, y = 0.6f + row * 1f;
                    Cube(m, new(x, y * 0.5f, 0f), new(1.6f, y, 40f), concrete);
                    for (int k = 0; k < 26; k++)
                    {
                        float z = -19f + k * 1.5f + crowd.Range(-0.3f, 0.3f);
                        float cr = crowd.Range(0.2f, 1f), cg = crowd.Range(0.2f, 1f), cb = crowd.Range(0.2f, 1f);
                        Cube(m, new(x, y + 0.35f, z), new(0.5f, 0.7f, 0.5f), Rgba(cr, cg, cb, 1f));
                    }
                }
                Cube(m, new(-5f, 9.5f, 0f), new(11f, 0.4f, 42f), Rgb(200, 40, 40));
                foreach (float z in new[] { -20f, 0f, 20f }) Cube(m, new(-10f, 5f, z), new(0.4f, 10f, 0.4f), concrete);
                break;
            }
        }
    }

    static (Color c, bool glow) RoleColor(Role role, Color body, bool braking, bool night)
    {
        switch (role)
        {
            case Role.Paint: return (body, false);
            case Role.Dark: return (Rgba(0.09f, 0.09f, 0.11f, 1f), false);
            case Role.Glass: return (Rgba(0.12f, 0.17f, 0.24f, 1f), false);
            case Role.Chrome: return (Rgba(0.80f, 0.82f, 0.86f, 1f), false);
            case Role.Stripe:
            {
                // a lighter or darker shade of the paint, so it always shows
                float lum = (body.R * 0.3f + body.G * 0.55f + body.B * 0.15f) / 255f;
                return (lum > 0.55f ? Rgba(0.1f, 0.1f, 0.12f, 1f) : Rgba(0.95f, 0.95f, 0.95f, 1f), false);
            }
            case Role.Head: return (night ? Rgba(1f, 0.97f, 0.85f, 1f) : Rgba(0.95f, 0.93f, 0.85f, 1f), night);
            default:
                if (braking) return (Rgba(1f, 0.1f, 0.1f, 1f), true);
                return night ? (Rgba(0.75f, 0.05f, 0.05f, 1f), true) : (Rgba(0.5f, 0.06f, 0.06f, 1f), false);
        }
    }

    /// <summary>Draws a car model with its paint, wheels, shadow and (at night) headlights. Call between Begin/End.</summary>
    public static void DrawCar(Billboards? glows, CarSpec spec, int paintIndex, in CarPose pose, bool night)
    {
        var baseM = Chain(Tr(To3(pose.Pos, 0f)), RotY(pose.Heading));
        var f = new Vector2(MathF.Sin(pose.Heading), MathF.Cos(pose.Heading));
        var l = new Vector2(MathF.Cos(pose.Heading), -MathF.Sin(pose.Heading));
        float halfLen = spec.Model[0].Size.Z * 0.5f + 0.1f;
        float halfW = spec.Model[0].Size.X * 0.5f + 0.12f;

        // contact shadow
        var p = pose.Pos;
        Quad(To3(p + f * halfLen + l * halfW, 0.04f), To3(p + f * halfLen - l * halfW, 0.04f), To3(p - f * halfLen - l * halfW, 0.04f), To3(p - f * halfLen + l * halfW, 0.04f), Rgba(0f, 0f, 0f, 0.38f));

        // headlight beams on the road
        if (night)
            foreach (float side in new[] { -1f, 1f })
            {
                var o = p + f * halfLen + l * side * 0.6f;
                var a = o + f * 26f + l * side * 3f + l * 5.5f;
                var c = o + f * 26f + l * side * 3f - l * 5.5f;
                TriColors(To3(o, 0.035f), To3(a, 0.035f), To3(c, 0.035f), Rgba(1f, 0.95f, 0.8f, 0.30f), Rgba(1f, 0.95f, 0.8f, 0f), Rgba(1f, 0.95f, 0.8f, 0f));
            }

        // wheels (they do not roll with the body)
        var tyre = Rgba(0.07f, 0.07f, 0.08f, 1f);
        var rim = Rgba(0.78f, 0.8f, 0.84f, 1f);
        float r = spec.WheelRadius;
        var wheels = Cars.WheelLayout(spec);
        for (int i = 0; i < 4; i++)
        {
            var w = wheels[i];
            float steer = i < 2 ? pose.Steer : 0f;
            var m = Chain(baseM, Tr(w), RotY(steer), Matrix4x4.CreateRotationX(pose.WheelSpin), Matrix4x4.CreateRotationZ(MathF.PI / 2f));
            float ww = spec.WheelWidth;
            Cylinder(m, new(0f, -ww * 0.5f, 0f), r, r, ww, 10, tyre, true);
            // Rz(90°) maps local +y to model -x: the outer face of a left wheel is at -y
            float outer = w.X > 0f ? -ww * 0.5f - 0.01f : ww * 0.5f + 0.01f;
            Cube(m, new(0f, outer, 0f), new(r * 1.25f, 0.02f, 0.09f), rim);
            Cube(m, new(0f, outer, 0f), new(0.09f, 0.02f, r * 1.25f), rim);
        }

        // body, rolled and pitched around a pivot at axle height
        float pivot = r + 0.15f;
        var body = Chain(baseM, Tr(new(0f, pivot, 0f)), Matrix4x4.CreateRotationZ(pose.Roll), Matrix4x4.CreateRotationX(pose.Pitch), Tr(new(0f, -pivot, 0f)));
        var (pr, pg, pb) = Cars.Paint(paintIndex);
        var bodyColor = new Color(pr, pg, pb, (byte)255);
        foreach (var mb in spec.Model)
        {
            var (c, glow) = RoleColor(mb.Role, bodyColor, pose.Braking, night);
            Cube(body, mb.Center, mb.Size, c, glow);
        }

        if (glows is null) return;
        foreach (var mb in spec.Model)
        {
            var center = Vector3.Transform(mb.Center, body);
            if (mb.Role == Role.Head && night) glows.Push(center + To3(f, 0f) * 0.2f, 2.2f, Rgba(1f, 0.96f, 0.85f, 0.85f));
            else if (mb.Role == Role.Tail && (night || pose.Braking)) glows.Push(center - To3(f, 0f) * 0.2f, pose.Braking ? 1.6f : 0.9f, Rgba(1f, 0.1f, 0.08f, 0.8f));
        }
    }

    public static Color MapAccent(MapSpec map) => map.Scenery switch
    {
        Scenery.NightCity => Rgba(0.35f, 0.6f, 1f, 1f),
        Scenery.Mountain => Rgba(0.4f, 0.85f, 0.5f, 1f),
        _ => Rgba(1f, 0.6f, 0.3f, 1f),
    };

    public static Color DustColor(MapSpec map, bool offRoad)
    {
        var (c, a) = offRoad ? map.OffDust : map.Smoke;
        return WithAlpha(Rgb(c), a);
    }
}

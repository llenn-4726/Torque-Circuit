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
    /// <summary>height of the ground under the car, and how the ground tilts it
    /// (pitch &gt; 0 nose down, roll &gt; 0 left side up)</summary>
    public float Y, GroundPitch, GroundRoll;
}

/// <summary>Something baked and culled as a whole: a sphere around it, its meshes.</summary>
readonly record struct Chunk(Vector3 Center, float Radius, List<Mesh> Meshes);

public sealed class World : IDisposable
{
    /// <summary>Guard rails stand this far outside the road edge.</summary>
    public const float RailGap = 0.8f;

    public readonly MapSpec Map;
    public readonly int MapIndex;
    public readonly Track Track;
    public readonly Light Light;
    public readonly List<Prop> Props;
    /// <summary>the start line, the grid, the lamp pools: always drawn</summary>
    List<Mesh> staticMeshes = [];
    /// <summary>ground and road (with its edges and rails) in chunks</summary>
    readonly List<Chunk> chunks = [];
    /// <summary>mountains, mesas, the skyline, dunes: always drawn (in the fog)</summary>
    List<Mesh> farMeshes = [];
    /// <summary>the rest of the scenery by cell</summary>
    readonly List<Chunk> cells = [];
    /// <summary>chunks and cells drawn in the last frame, and how many there are (for the i/s line)</summary>
    public (int shown, int all) Drawn;
    /// <summary>The ground is baked in chunks of this many grid cells a side, the road in
    /// chunks of this many segments: each is drawn only when the camera may see it.</summary>
    public const int GroundChunk = 16, RoadChunk = 40;
    /// <summary>Extra half angle (radians) around the view, so nothing pops in at the edges.</summary>
    public const float ViewMargin = 0.12f;

    /// <summary>Whether a sphere (centre, radius) may be on screen: closer than reach
    /// and inside the camera's horizontal view (half angle halfFov around look).</summary>
    public static bool InView(Vector3 cam, Vector3 look, float halfFov, Vector3 center, float radius, float reach)
    {
        var d = center - cam;
        if (d.Length() - radius > reach) return false;
        var to = new Vector2(d.X, d.Z);
        float flat = to.Length();
        if (flat <= radius) return true;
        var fwd = new Vector2(look.X, look.Z);
        if (fwd == Vector2.Zero) return true;
        fwd = Vector2.Normalize(fwd);
        float angle = MathF.Acos(Math.Clamp(Vector2.Dot(fwd, to) / flat, -1f, 1f));
        return angle - MathF.Asin(radius / flat) <= halfFov;
    }
    /// <summary>how far the world shows (fog end, metres)</summary>
    public float View = ViewDistances[2];
    /// <summary>0..1, clouds and rain: a greyer sky and thicker fog</summary>
    public float Overcast;
    /// <summary>Scenery is baked in square cells of this size (metres), each skipped out of view.</summary>
    const float CellSize = 150f;
    /// <summary>Fog end (metres) for each "Distance d'affichage" setting.</summary>
    public static readonly float[] ViewDistances = [320f, 560f, 950f];
    /// <summary>world bounds of the track, for the minimap</summary>
    public Vector2 Min, Max;
    readonly List<Vector3> lamps = [];
    readonly List<(Vector3 p, float s)> stars = [];
    readonly bool gpu;

    /// <summary>quality 0..2 scales the amount of small scenery; gpu = false for the self-test.</summary>
    public World(int mapIndex, Layout layout, int quality, bool gpu = true)
    {
        MapIndex = mapIndex;
        Map = Maps.All[mapIndex];
        Track = Track.ForMap(Map, layout);
        Light = Light.FromMap(Map.Light).Hemisphere(Map.Sky, Map.Ground0);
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
        if (!gpu) return;
        UnloadMeshes(staticMeshes);
        UnloadMeshes(farMeshes);
        foreach (var c in chunks) UnloadMeshes(c.Meshes);
        chunks.Clear();
        foreach (var c in cells) UnloadMeshes(c.Meshes);
        cells.Clear();
    }

    void BuildStatic()
    {
        var map = Map;
        var t = Track;
        int n = t.Len;
        var oldLight = Gfx.Light;
        Gfx.Light = Light;
        var rng = new Rng(0x5EED_1234);
        bool relief = t.Relief != 0f;
        float half = t.Width * 0.5f;

        // ground: a grid with two tones mixed by smooth noise, and a finer grain,
        // over the hills; baked in square chunks of GroundChunk cells
        float cell = relief ? 12.5f : 20f;
        int gx = (int)(1200f / cell), gz = (int)MathF.Ceiling(1020f / cell);
        Color g0 = Rgb(map.Ground0), g1 = Rgb(map.Ground1);
        var light = Light;
        Color Tone(float x, float z)
        {
            float k = ValueNoise(x / 90f, z / 90f) * 0.7f + ValueNoise(x / 23f + 50f, z / 23f) * 0.3f;
            float grain = 0.92f + ValueNoise(x / 6f + 9f, z / 6f) * 0.16f;
            return Rgba((g0.R + (g1.R - g0.R) * k) / 255f * grain, (g0.G + (g1.G - g0.G) * k) / 255f * grain, (g0.B + (g1.B - g0.B) * k) / 255f * grain, 1f);
        }
        int side = 2 * gx + 1;
        var heights = new float[side * (2 * gz + 1)];
        if (relief)
            for (int iz = 0; iz <= 2 * gz; iz++)
                for (int ix = 0; ix <= 2 * gx; ix++)
                {
                    var p = new Vector2((ix - gx) * cell, (iz - gz) * cell);
                    heights[iz * side + ix] = t.GroundHeight(p, t.Locate(p));
                }
        float H(int ix, int iz) => heights[(Math.Clamp(iz, -gz, gz) + gz) * side + Math.Clamp(ix, -gx, gx) + gx];
        (Vector3 p, Color c) Vertex(int ix, int iz)
        {
            float x = ix * cell, z = iz * cell;
            var normal = Vector3.Normalize(new Vector3(H(ix - 1, iz) - H(ix + 1, iz), 2f * cell, H(ix, iz - 1) - H(ix, iz + 1)));
            return (new Vector3(x, H(ix, iz) - 0.05f, z), light.Shade(Tone(x, z), normal));
        }
        for (int cz = -gz; cz < gz; cz += GroundChunk)
        {
            for (int cx = -gx; cx < gx;)
            {
                BeginCapture();
                int ex = Math.Min(cx + GroundChunk, gx), ez = Math.Min(cz + GroundChunk, gz);
                float lo = float.MaxValue, hi = float.MinValue;
                for (int ix = cx; ix < ex; ix++)
                    for (int iz = cz; iz < ez; iz++)
                    {
                        var (a, ca) = Vertex(ix, iz);
                        var (b, cb) = Vertex(ix + 1, iz);
                        var (c, cc) = Vertex(ix + 1, iz + 1);
                        var (d, cd) = Vertex(ix, iz + 1);
                        foreach (var v in new[] { a, b, c, d })
                        {
                            lo = MathF.Min(lo, v.Y);
                            hi = MathF.Max(hi, v.Y);
                        }
                        QuadColors(a, b, c, d, ca, cb, cc, cd);
                    }
                float x0 = cx * cell, z0 = cz * cell, x1 = ex * cell, z1 = ez * cell;
                var center = new Vector3((x0 + x1) * 0.5f, (lo + hi) * 0.5f, (z0 + z1) * 0.5f);
                float radius = new Vector3(x1 - x0, hi - lo, z1 - z0).Length() * 0.5f;
                chunks.Add(new Chunk(center, radius, EndCapture()));
                cx = ex;
            }
        }

        // road: lighter dusty edges, a darker band of rubber on the racing
        // line (toward the inside of the corners), a random tint per segment;
        // with its edges and rails, baked in chunks of RoadChunk segments
        var racing = t.RacingLine();
        var roadBase = Rgb(map.RoadColor);
        var tints = new float[n];
        for (int i = 0; i < n; i++) tints[i] = rng.Range(-0.06f, 0.06f);
        Color ShadeAt(int i, float d)
        {
            float edge = Math.Clamp((MathF.Abs(d) - (half - 0.8f)) / 0.8f, 0f, 1f) * 0.08f;
            float rubber = MathF.Max(1f - MathF.Abs(d - racing[i]) / 1.4f, 0f) * 0.14f;
            return light.Shade(Scale(roadBase, 1f + tints[i] + edge - rubber), Vector3.UnitY);
        }
        // a point d metres left of the centre at index i, y above the road
        Vector3 At(int i, float d, float y)
        {
            var p = t.Lateral(i, d);
            return new Vector3(p.X, t.Height[i % n] + y, p.Y);
        }
        Vector3 Up(Vector2 p, int i, float y) => new(p.X, t.Height[i % n] + y, p.Y);
        bool loose = map.Road.Loose > 0.5f;
        for (int start = 0; start < n;)
        {
            int end = Math.Min(start + RoadChunk, n);
            BeginCapture();
            for (int i = start; i < end; i++)
            {
                int j = (i + 1) % n;
                float[] Cuts(int idx) => [-half, -half + 0.8f, racing[idx] - 1.4f, racing[idx], racing[idx] + 1.4f, half - 0.8f, half];
                float[] ci = Cuts(i), cj = Cuts(j);
                for (int k = 0; k < 6; k++)
                    QuadColors(At(i, ci[k], 0f), At(j, cj[k], 0f), At(j, cj[k + 1], 0f), At(i, ci[k + 1], 0f),
                        ShadeAt(i, ci[k]), ShadeAt(j, cj[k]), ShadeAt(j, cj[k + 1]), ShadeAt(i, ci[k + 1]));
                // a repair patch now and then
                if (rng.Next() < 0.05f)
                {
                    float d = rng.Range(-half + 1f, half - 3.5f);
                    float k = rng.Next() < 0.5f ? 0.86f : 1.07f;
                    var c = light.Shade(Scale(roadBase, k), Vector3.UnitY);
                    Quad(At(i, d, 0.004f), At(j, d, 0.004f), At(j, d + 2.5f, 0.004f), At(i, d + 2.5f, 0.004f), c);
                }
                // on hills: verges from the road edge down into the ditch
                if (relief)
                    foreach (float sd in new[] { 1f, -1f })
                    {
                        (Vector3 p, Color c) Ground(int idx, float d)
                        {
                            var p = t.Lateral(idx, sd * d);
                            var tp = new TrackPos { Index = idx, T = 0f, Offset = sd * d, Dist = d };
                            return (new Vector3(p.X, t.GroundHeight(p, tp) - 0.02f, p.Y), light.Shade(Tone(p.X, p.Y), Vector3.UnitY));
                        }
                        var (a, ca) = Ground(i, half);
                        var (b, cb) = Ground(j, half);
                        var (c, cc) = Ground(j, half + 7f);
                        var (d, cd) = Ground(i, half + 7f);
                        QuadColors(a, b, c, d, ca, cb, cc, cd);
                    }

                // edges: kerbs (circuit: in the corners, a white line elsewhere;
                // dirt: berms all along) or painted lines (mountain road)
                if (map.Barriers)
                {
                    var white = Rgb(235, 235, 235);
                    foreach (float sd in new[] { 1f, -1f })
                    {
                        Vector3 E(int idx, float d) => At(idx, sd * (half - d), 0.01f);
                        LitQuad(E(i, 0.3f), E(j, 0.3f), E(j, 0.5f), E(i, 0.5f), white);
                    }
                    // dashed centre line
                    if (i % 4 < 2) LitQuad(At(i, -0.1f, 0.01f), At(j, -0.1f, 0.01f), At(j, 0.1f, 0.01f), At(i, 0.1f, 0.01f), Rgb(240, 210, 60));
                }
                else if (loose || MathF.Abs(t.BendAt(i, 3)) > 0.07f)
                {
                    var c = i % 2 == 0 ? map.Kerb0 : map.Kerb1;
                    float w = loose ? 2.2f : 1.3f;
                    foreach (bool left in new[] { true, false })
                    {
                        Vector3 E(int idx, float d) => Up(left ? t.LeftEdge(idx, d) : t.RightEdge(idx, d), idx, 0.012f);
                        LitQuad(E(i, 0f), E(j, 0f), E(j, w), E(i, w), Rgb(c));
                    }
                }
                else
                {
                    var white = Rgb(228, 228, 228);
                    foreach (bool left in new[] { true, false })
                    {
                        Vector3 E(int idx, float d) => Up(left ? t.LeftEdge(idx, d) : t.RightEdge(idx, d), idx, 0.01f);
                        LitQuad(E(i, -0.35f), E(j, -0.35f), E(j, -0.15f), E(i, -0.15f), white);
                    }
                }

                // guard rails: posts every 2 segments, a double rail between
                if (map.Barriers)
                {
                    var steel = Rgb(175, 180, 188);
                    foreach (float sd in new[] { 1f, -1f })
                    {
                        float off = sd * (half + RailGap);
                        foreach (var (y0, y1) in new[] { (0.45f, 0.62f), (0.68f, 0.8f) })
                        {
                            Vector3 a0 = At(i, off, y0), b0 = At(j, off, y0), a1 = At(i, off, y1), b1 = At(j, off, y1);
                            LitQuad(a0, b0, b1, a1, steel);
                            LitQuad(b0, a0, a1, b1, steel);
                        }
                        if (i % 2 == 0) Cube(Tr(At(i, off + sd * 0.12f, 0f)), new(0f, 0.42f, 0f), new(0.14f, 0.84f, 0.14f), Rgb(90, 92, 98));
                    }
                }
            }
            Vector3 lo3 = new(float.MaxValue), hi3 = new(float.MinValue);
            for (int i = start; i <= end; i++)
                foreach (float d in new[] { -half - 8f, half + 8f })
                {
                    var p = At(i, d, 0f);
                    lo3 = Vector3.Min(lo3, p);
                    hi3 = Vector3.Max(hi3, p + Vector3.UnitY);
                }
            chunks.Add(new Chunk((lo3 + hi3) * 0.5f, (hi3 - lo3).Length() * 0.5f, EndCapture()));
            start = end;
        }

        BeginCapture();
        // chequered start line
        Vector2 c0 = t.Center[0], n0 = t.Normal[0], d0 = t.Dir[0];
        int cols = (int)AiDriver.RoundAway(t.Width);
        float cw = t.Width / cols;
        for (int row = 0; row < 2; row++)
            for (int col = 0; col < cols; col++)
            {
                var p = c0 + n0 * (-t.Width * 0.5f + col * cw) + d0 * (row * 0.9f - 0.9f);
                var c = (row + col) % 2 == 0 ? Color.White : Rgba(0.08f, 0.08f, 0.08f, 1f);
                LitQuad(Up(p, 0, 0.02f), Up(p + n0 * cw, 0, 0.02f), Up(p + n0 * cw + d0 * 0.9f, 0, 0.02f), Up(p + d0 * 0.9f, 0, 0.02f), c);
            }
        // grid boxes behind the line
        for (int slot = 0; slot < 6; slot++)
        {
            var (idx, lane) = GridSlot(t, slot);
            var p = t.Lateral(idx, lane);
            var d = t.Dir[idx];
            var nm = t.Normal[idx];
            var line = Rgba(0.9f, 0.9f, 0.9f, 1f);
            LitQuad(Up(p + d * 2.6f - nm * 1.3f, idx, 0.015f), Up(p + d * 2.6f + nm * 1.3f, idx, 0.015f), Up(p + d * 2.3f + nm * 1.3f, idx, 0.015f), Up(p + d * 2.3f - nm * 1.3f, idx, 0.015f), line);
        }

        // light pools under the lamps (night)
        foreach (var p in Props)
        {
            if (p.Kind != PropKind.Lamp) continue;
            var dir = new Vector2(MathF.Sin(p.Yaw), MathF.Cos(p.Yaw));
            var head = p.Pos + dir * 2.2f;
            lamps.Add(To3(head, p.Y + 8.1f));
            if (map.Night) Disc(To3(head, p.Y + 0.03f), 11f, 18, Rgba(1f, 0.85f, 0.55f, 0.32f), Rgba(1f, 0.85f, 0.55f, 0f));
        }

        // stars
        if (map.Night)
            for (int k = 0; k < 500; k++)
            {
                float a = rng.Range(0f, MathF.Tau), el = rng.Range(0.08f, 1.3f);
                const float r = 1800f;
                stars.Add((new Vector3(MathF.Sin(a) * MathF.Cos(el) * r, MathF.Sin(el) * r, MathF.Cos(a) * MathF.Cos(el) * r), rng.Range(2f, 6f)));
            }

        staticMeshes = EndCapture();

        // scenery: the horizon pieces apart, the rest by cell
        BeginCapture();
        var byCell = new SortedDictionary<(int, int), List<int>>();
        for (int k = 0; k < Props.Count; k++)
        {
            var p = Props[k];
            if (p.Kind.Far()) DrawProp(p, map);
            else
            {
                var key = ((int)MathF.Floor(p.Pos.X / CellSize), (int)MathF.Floor(p.Pos.Y / CellSize));
                if (!byCell.TryGetValue(key, out var list)) byCell[key] = list = [];
                list.Add(k);
            }
        }
        farMeshes = EndCapture();
        foreach (var ((cx, cz), list) in byCell)
        {
            BeginCapture();
            float lo = float.MaxValue, hi = float.MinValue;
            foreach (int k in list)
            {
                var p = Props[k];
                lo = MathF.Min(lo, p.Y);
                hi = MathF.Max(hi, p.Y + 30f);
                DrawProp(p, map);
            }
            var center = new Vector3((cx + 0.5f) * CellSize, (lo + hi) * 0.5f, (cz + 0.5f) * CellSize);
            cells.Add(new Chunk(center, new Vector3(CellSize, hi - lo, CellSize).Length() * 0.5f + 10f, EndCapture()));
        }
        Gfx.Light = oldLight;
    }

    public Fog Fog()
    {
        float view = View * (1f - 0.45f * Overcast);
        float max = Map.Night ? 0.92f : 0.8f;
        return new(Horizon(), view * 0.3f, view, max + (0.97f - max) * Overcast);
    }

    /// <summary>Back to unfogged drawing (glows, particles, HUD).</summary>
    public void EndFog() => FogOff();

    /// <summary>Hash of a lattice point, 0..1 (the same bits in both ports).</summary>
    static float Hash01(int ix, int iz)
    {
        uint h = unchecked((uint)ix * 0x8DA6_B343u ^ (uint)iz * 0xD816_3841u);
        h ^= h >> 13;
        h = unchecked(h * 0x8EBC_6AF1u);
        h ^= h >> 16;
        return (h >> 8) / 16_777_216f;
    }

    /// <summary>Smooth value noise, 0..1, one bump per unit.</summary>
    public static float ValueNoise(float x, float z)
    {
        float fx = MathF.Floor(x), fz = MathF.Floor(z);
        int ix = (int)fx, iz = (int)fz;
        float tx = x - fx, tz = z - fz;
        float sx = tx * tx * (3f - 2f * tx), sz = tz * tz * (3f - 2f * tz);
        float top = Hash01(ix, iz) + (Hash01(ix + 1, iz) - Hash01(ix, iz)) * sx;
        float bottom = Hash01(ix, iz + 1) + (Hash01(ix + 1, iz + 1) - Hash01(ix, iz + 1)) * sx;
        return top + (bottom - top) * sz;
    }

    /// <summary>Sky: a gradient dome around the camera, drawn first in the 3D pass
    /// (a 2D gradient would fill the depth buffer and hide the world). Clear with Horizon() first.</summary>
    public void DrawSky(Vector3 cam)
    {
        var top = SkyTop();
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

    /// <summary>The top of the sky, greyer under clouds.</summary>
    Color SkyTop()
    {
        var top = Rgb(Map.Sky);
        var (gr, gg, gb) = Map.Night ? (0.08f, 0.09f, 0.11f) : (0.45f, 0.47f, 0.5f);
        float k = Overcast * 0.75f;
        byte Mix(byte c, float g) => (byte)Math.Clamp((c / 255f + (g - c / 255f) * k) * 255f, 0f, 255f);
        return new Color(Mix(top.R, gr), Mix(top.G, gg), Mix(top.B, gb), (byte)255);
    }

    /// <summary>Sky colour at the horizon (also the clear colour).</summary>
    public Color Horizon()
    {
        var top = SkyTop();
        float k = Map.Night ? 0.15f : 0.45f;
        return new Color((byte)(top.R + (255 - top.R) * k), (byte)(top.G + (255 - top.G) * k), (byte)(top.B + (255 - top.B) * k), (byte)255);
    }

    /// <summary>Everything that does not move, in the fog (left on for the cars). Call inside the 3D mode.</summary>
    public void DrawStatic(Billboards glows, Camera3D camera)
    {
        var cam = camera.Position;
        FogOn(Fog(), cam);
        DrawMeshes(staticMeshes);
        DrawMeshes(farMeshes);
        float aspect = Raylib.GetScreenWidth() / (float)Math.Max(Raylib.GetScreenHeight(), 1);
        float halfFov = MathF.Atan(MathF.Tan(camera.FovY * MathF.PI / 180f * 0.5f) * aspect) + ViewMargin;
        var look = camera.Target - cam;
        float reach = View * 1.25f;
        int shown = 0;
        foreach (var c in chunks.Concat(cells))
        {
            if (!InView(cam, look, halfFov, c.Center, c.Radius, reach)) continue;
            shown++;
            DrawMeshes(c.Meshes);
        }
        Drawn = (shown, chunks.Count + cells.Count);
        if (!Map.Night) return;
        foreach (var (p, s) in stars) glows.Push(p + new Vector3(cam.X, 0f, cam.Z), s, Rgba(1f, 1f, 1f, 0.8f));
        foreach (var l in lamps)
            if (Vector3.DistanceSquared(l, cam) < 500f * 500f) glows.Push(l, 3.2f, Rgba(1f, 0.9f, 0.65f, 0.9f));
    }

    /// <summary>Start gantry with five red lights; litCount 0..5, green after the start.</summary>
    public void DrawGantry(int litCount, bool green)
    {
        var t = Track;
        var m = Chain(Tr(To3(t.Center[0], t.Height[0])), RotY(t.HeadingAt(0)));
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
            var mm = Chain(Tr(To3(t.Center[i], t.Height[i])), RotY(t.HeadingAt(i)));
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
        var m = Chain(Tr(To3(p.Pos, p.Y)), RotY(p.Yaw));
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
            case PropKind.Building:
            {
                // footprint from the yaw, windows from the position: the same in both ports
                float h = 40f * s;
                float w = 16f + p.Yaw * 37f % 18f;
                float d = 16f + p.Yaw * 53f % 16f;
                Cube(m, new(0f, h * 0.5f, 0f), new(w, h, d), Rgba(0.13f * t, 0.14f * t, 0.18f * t, 1f));
                Cube(m, new(0f, h + 0.6f, 0f), new(w * 0.6f, 1.2f, d * 0.6f), Rgba(0.09f, 0.09f, 0.11f, 1f));
                var rng = new Rng(unchecked((uint)((int)(p.Pos.X * 13f) ^ (int)(p.Pos.Y * 7f))) | 1u);
                var warm = Rgba(1f, 0.82f, 0.5f, 1f);
                var cool = Rgba(0.6f, 0.8f, 1f, 1f);
                int floors = (int)((h - 4f) / 3.6f);
                // the four faces
                foreach (var (nx, nz) in new[] { (1f, 0f), (-1f, 0f), (0f, 1f), (0f, -1f) })
                {
                    var (span, outward) = nx != 0f ? (d, w * 0.5f + 0.05f) : (w, d * 0.5f + 0.05f);
                    int cols = (int)(span / 3.2f);
                    for (int f = 0; f < floors; f++)
                        for (int c = 0; c < cols; c++)
                        {
                            if (rng.Next() > 0.36f) continue;
                            var col = rng.Next() < 0.75f ? warm : cool;
                            float u = -span * 0.5f + (c + 0.5f) * span / cols;
                            float y = 3f + f * 3.6f;
                            Vector3 At(float du, float dy) => Vector3.Transform(nx != 0f ? new Vector3(nx * outward, y + dy, u + du) : new Vector3(u + du, y + dy, nz * outward), m);
                            Quad(At(-0.8f, 0f), At(0.8f, 0f), At(0.8f, 1.5f), At(-0.8f, 1.5f), col);
                        }
                }
                if (h > 80f) Cube(m, new(0f, h + 1.6f, 0f), new(0.8f, 0.8f, 0.8f), Rgba(1f, 0.15f, 0.1f, 1f), true);
                break;
            }
            case PropKind.TyreStack:
                for (int k = 0; k < 4; k++)
                    Cylinder(m, new(0f, k * 0.24f, 0f), 0.42f, 0.42f, 0.24f, 9, k == 3 ? Rgba(0.85f, 0.85f, 0.85f, 1f) : Rgba(0.08f, 0.08f, 0.09f, 1f), true);
                break;
            case PropKind.Billboard:
            {
                var pole = Rgb(60, 62, 68);
                foreach (float x in new[] { -2.6f, 2.6f }) Cube(m, new(x, 1.6f, 0f), new(0.18f, 3.2f, 0.18f), pole);
                // colour of the board from the tint (0..1)
                (int r, int g, int b)[] hue = [(230, 60, 50), (40, 120, 230), (250, 190, 40), (60, 190, 110), (200, 70, 200)];
                var (hr, hg, hb) = hue[Math.Min((int)(t * 5f), 4)];
                var face = Rgb(hr, hg, hb);
                Cube(m, new(0f, 3.6f, 0f), new(6.4f, 2.4f, 0.2f), Rgba(0.12f, 0.12f, 0.14f, 1f));
                foreach (float z in new[] { -0.11f, 0.11f })
                {
                    Cube(m, new(0f, 3.6f, z), new(6f, 2f, 0.02f), face, map.Night);
                    Cube(m, new(-1.2f, 3.6f, z * 1.1f), new(2.6f, 0.5f, 0.02f), Color.White, map.Night);
                }
                break;
            }
            case PropKind.BrakeBoard:
            {
                Cube(m, new(0f, 0.9f, 0f), new(0.12f, 1.8f, 0.12f), Rgb(90, 92, 98));
                Cube(m, new(0f, 2.1f, 0f), new(1.1f, 0.9f, 0.08f), Rgb(240, 240, 240));
                int bars = (int)s;
                for (int k = 0; k < bars; k++)
                {
                    float x = (k - (bars - 1f) * 0.5f) * 0.3f;
                    Cube(m, new(x, 2.1f, 0f), new(0.14f, 0.7f, 0.1f), Rgba(0.08f, 0.08f, 0.1f, 1f));
                }
                break;
            }
            case PropKind.Fence:
            {
                // along local +z, Scale metres
                var woodL = Rgba(0.45f * t, 0.32f * t, 0.2f * t, 1f);
                int posts = Math.Max((int)MathF.Ceiling(s / 2.5f), 1);
                for (int k = 0; k <= posts; k++) Cube(m, new(0f, 0.6f, k * s / posts), new(0.12f, 1.2f, 0.12f), wood);
                foreach (float y in new[] { 0.5f, 0.95f }) Cube(m, new(0f, y, s * 0.5f), new(0.06f, 0.1f, s), woodL);
                break;
            }
            case PropKind.Bush:
            {
                var green = map.Scenery == Scenery.Desert ? Rgba(0.45f * t, 0.40f * t, 0.24f * t, 1f) : Rgba(0.12f * t, 0.30f * t, 0.12f * t, 1f);
                Cylinder(m, Vector3.Zero, 1.1f * s, 0.3f * s, 0.9f * s, 6, green, true);
                Cylinder(m, new(0.7f * s, 0f, 0.3f * s), 0.7f * s, 0.2f * s, 0.6f * s, 6, green, true);
                break;
            }
            case PropKind.Chalet:
            {
                float w = 6f * s, d = 8f * s, h = 3.2f * s;
                var log = Rgba(0.42f * t, 0.28f * t, 0.17f * t, 1f);
                Cube(m, new(0f, h * 0.5f, 0f), new(w, h, d), log);
                // the roof: two slopes and the gables
                var roof = Rgba(0.35f * t, 0.12f * t, 0.1f * t, 1f);
                float ridge = h + w * 0.45f;
                const float o = 0.5f;
                var mm = m;
                Vector3 Tp(Vector3 v) => Vector3.Transform(v, mm);
                foreach (float side in new[] { -1f, 1f })
                {
                    LitQuad(Tp(new(side * (w * 0.5f + o), h - 0.2f, -d * 0.5f - o)), Tp(new(0f, ridge, -d * 0.5f - o)), Tp(new(0f, ridge, d * 0.5f + o)), Tp(new(side * (w * 0.5f + o), h - 0.2f, d * 0.5f + o)), roof);
                    var gable = Gfx.Light.Shade(log, Vector3.Normalize(Vector3.TransformNormal(new Vector3(0f, 0f, side), m)));
                    Tri(Tp(new(-w * 0.5f, h, side * d * 0.5f)), Tp(new(w * 0.5f, h, side * d * 0.5f)), Tp(new(0f, ridge - 0.3f, side * d * 0.5f)), gable);
                }
                Cube(m, new(w * 0.25f, ridge, d * 0.2f), new(0.6f, 1.6f, 0.6f), Rgb(110, 105, 100));
                Cube(m, new(0f, 1.1f, d * 0.5f + 0.02f), new(1f, 2f, 0.05f), Rgba(0.2f, 0.13f, 0.08f, 1f));
                break;
            }
            case PropKind.Dune:
                Cylinder(Chain(m, Matrix4x4.CreateScale(1f, 1f, 0.55f)), new(0f, -0.5f, 0f), 45f * s, 10f * s, 9f * s, 10, Rgba(0.86f * t, 0.66f * t, 0.44f * t, 1f), true);
                break;
            case PropKind.Pole:
            {
                var woodP = Rgba(0.33f * t, 0.24f * t, 0.16f * t, 1f);
                Cylinder(Tr(To3(p.Pos, p.Y)), Vector3.Zero, 0.14f, 0.11f, 8f, 6, woodP, false);
                Cube(m, new(0f, 7.6f, 0f), new(1.6f, 0.12f, 0.12f), woodP);
                if (s > 0f)
                {
                    // two sagging wires to the next pole
                    var wire = Rgba(0.08f, 0.08f, 0.08f, 1f);
                    foreach (float x in new[] { -0.7f, 0.7f })
                    {
                        var pts = new Vector3[7];
                        for (int k = 0; k <= 6; k++)
                        {
                            float u = k / 6f;
                            pts[k] = Vector3.Transform(new Vector3(x, 7.7f - 4f * u * (1f - u) * 0.9f, u * s), m);
                        }
                        for (int k = 0; k < 6; k++) Quad(pts[k], pts[k + 1], pts[k + 1] + Vector3.UnitY * 0.05f, pts[k] + Vector3.UnitY * 0.05f, wire);
                    }
                }
                break;
            }
            case PropKind.WaterTower:
            {
                var steel = Rgb(150, 140, 125);
                foreach (var (x, z) in new[] { (-2f, -2f), (2f, -2f), (-2f, 2f), (2f, 2f) }) Cube(m, new(x, 5f, z), new(0.25f, 10f, 0.25f), steel);
                Cylinder(m, new(0f, 10f, 0f), 3.2f, 3.2f, 4.5f, 12, Rgb(175, 165, 150), true);
                Cylinder(m, new(0f, 14.5f, 0f), 3.4f, 0.3f, 1.6f, 12, Rgb(120, 70, 50), false);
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

    /// <summary>Colours of a lofted shape: sides below and above the shoulder, the top
    /// where it is flat or steep (a windscreen), the end caps and the underside;
    /// stripes on the flat parts of the top (offsets from the middle, colour).</summary>
    readonly record struct LoftStyle(Color Lower, Color Upper, Color Flat, Color Steep, Color? Cap, Color? Under, ((float inner, float outer) at, Color c)? Stripes);

    /// <summary>Normal of a quad from its diagonals, turned to the side of hint.</summary>
    static Vector3 FaceNormal(Vector3 p0, Vector3 p1, Vector3 p2, Vector3 p3, Vector3 hint)
    {
        var n = Vector3.Cross(p2 - p0, p3 - p1);
        if (n.LengthSquared() < 1e-12f) return hint;
        n = Vector3.Normalize(n);
        return Vector3.Dot(n, hint) < 0f ? -n : n;
    }

    /// <summary>Smooth along the length unless the surface folds there.</summary>
    static Vector3 Blend(Vector3 a, Vector3 b)
    {
        if (Vector3.Dot(a, b) <= 0.85f) return b;
        var s = a + b;
        return s.LengthSquared() > 0f ? Vector3.Normalize(s) : b;
    }

    /// <summary>A surface lofted through cross-sections (front to back), mirrored left and
    /// right: smooth along the car, creased at the sill, the shoulder and the top edge.</summary>
    static void Loft(in Matrix4x4 m, Station[] st, in LoftStyle style)
    {
        int n = st.Length;
        if (n < 2) return;
        var mm = m;
        Vector3 P(int k, int j, float side) => new(side * st[k].Wat(j), st[k].Yat(j), st[k].Z);
        Color Lit(Color c, Vector3 nrm)
        {
            var t = Vector3.TransformNormal(nrm, mm);
            return Gfx.Light.Shade(c, t.LengthSquared() > 0f ? Vector3.Normalize(t) : t);
        }
        Vector3 Tp(Vector3 v) => Vector3.Transform(v, mm);
        // face normals on the left side (x > 0), per segment: lower, upper, top, under
        Vector3[] hints = [Vector3.UnitX, new(1f, 1f, 0f), Vector3.UnitY, -Vector3.UnitY];
        var normals = new Vector3[n - 1, 4];
        for (int k = 0; k < n - 1; k++)
        {
            normals[k, 0] = FaceNormal(P(k, 0, 1f), P(k + 1, 0, 1f), P(k + 1, 1, 1f), P(k, 1, 1f), hints[0]);
            normals[k, 1] = FaceNormal(P(k, 1, 1f), P(k + 1, 1, 1f), P(k + 1, 2, 1f), P(k, 2, 1f), hints[1]);
            normals[k, 2] = FaceNormal(P(k, 2, 1f), P(k, 2, -1f), P(k + 1, 2, -1f), P(k + 1, 2, 1f), hints[2]);
            normals[k, 3] = FaceNormal(P(k, 0, 1f), P(k, 0, -1f), P(k + 1, 0, -1f), P(k + 1, 0, 1f), hints[3]);
        }
        static Vector3 Mirror(Vector3 v) => new(-v.X, v.Y, v.Z);
        for (int k = 0; k < n - 1; k++)
        {
            // corner normals: blended with the segment before (front corners) and after (back corners)
            Vector3 Front(int t) => k > 0 ? Blend(normals[k - 1, t], normals[k, t]) : normals[k, t];
            Vector3 Back(int t) => k + 2 < n ? Blend(normals[k + 1, t], normals[k, t]) : normals[k, t];
            foreach (float side in new[] { 1f, -1f })
            {
                Vector3 Fix(Vector3 v) => side > 0f ? v : Mirror(v);
                for (int t = 0; t < 2; t++)
                {
                    var c = t == 0 ? style.Lower : style.Upper;
                    int j0 = t;
                    var (nf, nb) = (Fix(Front(t)), Fix(Back(t)));
                    QuadColors(Tp(P(k, j0, side)), Tp(P(k + 1, j0, side)), Tp(P(k + 1, j0 + 1, side)), Tp(P(k, j0 + 1, side)),
                        Lit(c, nf), Lit(c, nb), Lit(c, nb), Lit(c, nf));
                }
            }
            // the top, in strips across when it carries stripes
            bool steep = MathF.Abs(st[k + 1].Y.Z - st[k].Y.Z) > (st[k].Z - st[k + 1].Z) * 0.35f;
            var top = steep ? style.Steep : style.Flat;
            var (tf, tb) = (Front(2), Back(2));
            if (style.Stripes is var ((s0, s1), sc) && !steep)
            {
                float?[] edges = [null, s1, s0, -s0, -s1, null];
                Color[] colours = [top, sc, top, sc, top];
                var (a, z) = (st[k], st[k + 1]);
                for (int i = 0; i < 5; i++)
                {
                    float xa0 = edges[i] ?? a.W.Z, xb0 = edges[i + 1] ?? -a.W.Z;
                    float xa1 = edges[i] ?? z.W.Z, xb1 = edges[i + 1] ?? -z.W.Z;
                    var cc = colours[i];
                    QuadColors(Tp(new(xa0, a.Y.Z, a.Z)), Tp(new(xb0, a.Y.Z, a.Z)), Tp(new(xb1, z.Y.Z, z.Z)), Tp(new(xa1, z.Y.Z, z.Z)),
                        Lit(cc, tf), Lit(cc, tf), Lit(cc, tb), Lit(cc, tb));
                }
            }
            else
                QuadColors(Tp(P(k, 2, 1f)), Tp(P(k, 2, -1f)), Tp(P(k + 1, 2, -1f)), Tp(P(k + 1, 2, 1f)), Lit(top, tf), Lit(top, tf), Lit(top, tb), Lit(top, tb));
            if (style.Under is Color u)
                Quad(Tp(P(k, 0, 1f)), Tp(P(k, 0, -1f)), Tp(P(k + 1, 0, -1f)), Tp(P(k + 1, 0, 1f)), Lit(u, -Vector3.UnitY));
        }
        // the ends
        if (style.Cap is not Color cap) return;
        foreach (var (k, dir) in new[] { (0, 1f), (n - 1, -1f) })
        {
            if (st[k].Y.Z - st[k].Y.X < 0.02f) continue;
            Vector3[] ring = [P(k, 2, 1f), P(k, 1, 1f), P(k, 0, 1f), P(k, 0, -1f), P(k, 1, -1f), P(k, 2, -1f)];
            var mid = (ring[0] + ring[1] + ring[2] + ring[3] + ring[4] + ring[5]) / 6f;
            var col = Lit(cap, new Vector3(0f, 0f, dir));
            for (int i = 0; i < 6; i++) Tri(Tp(mid), Tp(ring[i]), Tp(ring[(i + 1) % 6]), col);
        }
    }

    /// <summary>A thin band on a lofted side at its z (a door cut, a pillar), between two of its points.</summary>
    static void SideBand(in Matrix4x4 m, Station s, int j0, int j1, float half, float outward, Color c)
    {
        foreach (float side in new[] { 1f, -1f })
        {
            Vector3 At(int j, float dz, in Matrix4x4 mm) => Vector3.Transform(new Vector3(side * (s.Wat(j) + outward), s.Yat(j), s.Z + dz), mm);
            Quad(At(j0, -half, m), At(j0, half, m), At(j1, half, m), At(j1, -half, m), c);
        }
    }

    /// <summary>The dark wheel well on the body side, and the lip around it.</summary>
    static void DrawArch(in Matrix4x4 m, CarModel model, Vector3 wheel, float r, Color lip)
    {
        var s = model.BodyAt(wheel.Z);
        float side = MathF.Sign(wheel.X);
        float x = side * (MathF.Max(s.W.X, s.W.Y) + 0.01f);
        float big = r + 0.07f;
        float start = MathF.Asin(Math.Clamp((s.Y.X - wheel.Y) / big, -1f, 1f));
        const int steps = 12;
        var mm = m;
        Vector3 At(float xx, float rad, float a) => Vector3.Transform(new Vector3(xx, wheel.Y + rad * MathF.Sin(a), wheel.Z + rad * MathF.Cos(a)), mm);
        var center = Vector3.Transform(new Vector3(x, wheel.Y, wheel.Z), m);
        var well = Rgba(0.025f, 0.025f, 0.03f, 1f);
        float lw = model.Lip.width, lipX = x + side * 0.004f;
        var lipLit = Gfx.Light.Shade(lip, Vector3.Normalize(Vector3.TransformNormal(new Vector3(side, 0.25f, 0f), m)));
        for (int i = 0; i < steps; i++)
        {
            float a0 = start + (MathF.PI - 2f * start) * i / steps;
            float a1 = start + (MathF.PI - 2f * start) * (i + 1) / steps;
            Tri(center, At(x, big, a0), At(x, big, a1), well);
            Quad(At(lipX, big, a0), At(lipX, big, a1), At(lipX, big + lw, a1), At(lipX, big + lw, a0), lipLit);
        }
        Tri(center, At(x, big, MathF.PI - start), At(x, big, start), well);
    }

    /// <summary>One wheel: tyre, a dark rim well, spokes, hub, and the brake calliper (it
    /// does not turn: hub has the steering but not the spin). Local y is the
    /// axle; outer is the sign of y on the outer face.</summary>
    static void DrawWheel(in Matrix4x4 m, in Matrix4x4 hub, float r, float ww, float outer, int spokes, Color rim, bool caliper)
    {
        var tyre = Rgba(0.07f, 0.07f, 0.08f, 1f);
        Cylinder(m, new(0f, -ww * 0.5f, 0f), r, r, ww, 14, tyre, true);
        // a slab from d0 to d1 outside the tyre face
        float face = outer * ww * 0.5f;
        float Slab(float d0, float d1) => MathF.Min(face + outer * d0, face + outer * d1);
        float rr = r * 0.68f;
        Cylinder(m, new(0f, Slab(0f, 0.006f), 0f), rr, rr, 0.006f, 12, Rgba(0.05f, 0.05f, 0.06f, 1f), true);
        Cylinder(m, new(0f, Slab(-0.01f, 0.012f), 0f), rr + 0.015f, rr + 0.015f, 0.022f, 14, rim, false);
        if (caliper) Cube(hub, new(rr * 0.55f, face + outer * 0.003f, -rr * 0.42f), new(0.11f, 0.012f, 0.15f), Rgba(0.75f, 0.1f, 0.08f, 1f));
        for (int k = 0; k < spokes; k++)
        {
            float a = k / (float)spokes * MathF.Tau;
            var ms = Chain(m, RotY(a));
            Cube(ms, new(0f, face + outer * 0.012f, rr * 0.5f), new(0.06f, 0.014f, rr * 0.92f), rim);
        }
        Cylinder(m, new(0f, Slab(0f, 0.03f), 0f), 0.06f, 0.05f, 0.03f, 8, rim, true);
    }

    /// <summary>Draws a car model with its paint, wheels, shadow and (at night) headlights. Call between Begin/End.</summary>
    public static void DrawCar(Billboards? glows, CarSpec spec, int paintIndex, in CarPose pose, bool night)
    {
        var model = spec.Model;
        // the car stands on the ground and leans with it; local x is left, z forward
        var baseM = Chain(Tr(To3(pose.Pos, pose.Y)), RotY(pose.Heading), Matrix4x4.CreateRotationX(pose.GroundPitch), Matrix4x4.CreateRotationZ(pose.GroundRoll));
        var f = new Vector2(MathF.Sin(pose.Heading), MathF.Cos(pose.Heading));
        float halfLen = model.HalfLength() + 0.1f;
        float halfW = model.HalfWidth() + 0.14f;
        var bm = baseM;
        Vector3 Local(float x, float y, float z) => Vector3.Transform(new Vector3(x, y, z), bm);

        // contact shadow
        Quad(Local(halfW, 0.04f, halfLen), Local(-halfW, 0.04f, halfLen), Local(-halfW, 0.04f, -halfLen), Local(halfW, 0.04f, -halfLen), Rgba(0f, 0f, 0f, 0.38f));

        // headlight beams on the road
        if (night)
            foreach (float side in new[] { -1f, 1f })
            {
                float x = side * 3.6f;
                TriColors(Local(side * 0.6f, 0.035f, halfLen), Local(x + 5.5f, 0.035f, halfLen + 26f), Local(x - 5.5f, 0.035f, halfLen + 26f), Rgba(1f, 0.95f, 0.8f, 0.30f), Rgba(1f, 0.95f, 0.8f, 0f), Rgba(1f, 0.95f, 0.8f, 0f));
            }

        var (pr, pg, pb) = Cars.Paint(paintIndex);
        var bodyColor = new Color(pr, pg, pb, (byte)255);
        bool braking = pose.Braking;
        Color Colour(Role role) => RoleColor(role, bodyColor, braking, night).c;
        var rim = Colour(model.Rim);

        // wheels (they do not roll with the body)
        float r = spec.WheelRadius;
        var wheels = Cars.WheelLayout(spec);
        for (int i = 0; i < 4; i++)
        {
            var w = wheels[i];
            float steer = i < 2 ? pose.Steer : 0f;
            var hub = Chain(baseM, Tr(w), RotY(steer), Matrix4x4.CreateRotationZ(MathF.PI / 2f));
            var m = Chain(baseM, Tr(w), RotY(steer), Matrix4x4.CreateRotationX(pose.WheelSpin), Matrix4x4.CreateRotationZ(MathF.PI / 2f));
            // Rz(90°) maps local +y to model -x: the outer face of a left wheel is at -y
            float outer = w.X > 0f ? -1f : 1f;
            DrawWheel(m, hub, r, spec.WheelWidth, outer, model.Spokes, rim, model.Caliper);
        }

        // body, rolled and pitched around a pivot at axle height
        float pivot = r + 0.15f;
        var body = Chain(baseM, Tr(new(0f, pivot, 0f)), Matrix4x4.CreateRotationZ(pose.Roll), Matrix4x4.CreateRotationX(pose.Pitch), Tr(new(0f, -pivot, 0f)));
        var paint = Colour(Role.Paint);
        var glass = Colour(Role.Glass);
        var dark = Colour(Role.Dark);
        foreach (var w in wheels) DrawArch(body, model, w, r, Colour(model.Lip.role));
        ((float, float), Color)? stripes = model.Stripes is { } sp ? (sp, Colour(Role.Stripe)) : null;
        Loft(body, model.Body, new LoftStyle(paint, paint, paint, paint, paint, dark, stripes));
        Loft(body, model.Cabin, new LoftStyle(glass, paint, paint, glass, glass, null, stripes));
        var seam = Rgba(0.04f, 0.04f, 0.05f, 1f);
        foreach (float z in model.Seams) SideBand(body, model.BodyAt(z), 0, 1, 0.006f, 0.004f, seam);
        var pillar = Gfx.Light.Shade(Colour(model.Pillar), Vector3.Normalize(Vector3.TransformNormal(Vector3.UnitY, body)));
        foreach (float z in model.Pillars) SideBand(body, model.CabinAt(z), 0, 1, 0.05f, 0.006f, pillar);
        foreach (var mb in model.Details)
        {
            var (c, glow) = RoleColor(mb.Role, bodyColor, braking, night);
            Cube(body, mb.Center, mb.Size, c, glow);
        }
        if (model.Spare is var (sc, sr))
        {
            // Rx(90°) maps local +y to model +z: the outer face looks back, at -y
            var m = Chain(body, Tr(sc), Matrix4x4.CreateRotationX(MathF.PI / 2f));
            DrawWheel(m, m, sr, 0.24f, -1f, model.Spokes, rim, false);
        }

        if (glows is null) return;
        foreach (var mb in model.Details)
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

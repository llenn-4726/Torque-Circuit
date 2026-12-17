// Drawing helpers: flat directional lighting, boxes and cylinders sent to
// rlgl (or recorded into static meshes), the UI font and text, billboards
// and the alpha fix-up pass. Port twin: ../rust/src/gfx.rs.

using System.Globalization;
using System.Numerics;
using System.Reflection;
using Raylib_cs;
using static Raylib_cs.Raylib;

namespace TorqueCircuit;

/// <summary>Flat lighting: one directional "sun" (or moon) plus an ambient light
/// that comes from the sky above and from the ground below (hemisphere).</summary>
public readonly record struct Light(float Ambient, float Sun, Vector3 Dir, Vector3 Color)
{
    /// <summary>ambient tint of faces looking up, and of faces looking down</summary>
    public Vector3 SkyTint { get; init; } = Vector3.One;
    public Vector3 GroundTint { get; init; } = Vector3.One;

    /// <summary>A colour's hue at full strength, a third of the way from white.</summary>
    static Vector3 Tint(Rgb c)
    {
        var v = new Vector3(c.R, c.G, c.B);
        v /= MathF.Max(MathF.Max(MathF.Max(v.X, v.Y), v.Z), 1f);
        return Vector3.One + (v - Vector3.One) * 0.35f;
    }

    /// <summary>Ambient light tinted by the sky above and the ground below.</summary>
    public Light Hemisphere(Rgb sky, Rgb ground) => this with { SkyTint = Tint(sky), GroundTint = Tint(ground) * 0.85f };

    public static Light FromMap(Lighting l) =>
        new(l.Ambient, l.Sun, Vector3.Normalize(new Vector3(l.SunDir[0], l.SunDir[1], l.SunDir[2])), new Vector3(l.SunColor[0], l.SunColor[1], l.SunColor[2]));

    /// <summary>Light used by the menus (garage turntable).</summary>
    public static Light Studio => new(0.55f, 0.5f, Vector3.Normalize(new Vector3(0.4f, 0.8f, 0.45f)), Vector3.One);

    public Color Shade(Color c, Vector3 n)
    {
        float d = Sun * MathF.Max(Vector3.Dot(n, Dir), 0f);
        var amb = (GroundTint + (SkyTint - GroundTint) * (n.Y * 0.5f + 0.5f)) * Ambient;
        return new Color(
            (byte)MathF.Min(c.R * (amb.X + d * Color.X), 255f),
            (byte)MathF.Min(c.G * (amb.Y + d * Color.Y), 255f),
            (byte)MathF.Min(c.B * (amb.Z + d * Color.Z), 255f),
            c.A);
    }
}

/// <summary>Distance fog: from Start to End metres, up to Max (far mountains stay as hazy outlines).</summary>
public readonly record struct Fog(Color Color, float Start, float End, float Max);

public static class Gfx
{
    public static Light Light = Light.Studio;

    // capture mode: triangles go to these lists instead of rlgl
    static List<Vector3>? capV;
    static List<Color>? capC;

    public static Color Rgb(Rgb c) => new(c.R, c.G, c.B, (byte)255);
    public static Color Rgb(int r, int g, int b) => new((byte)r, (byte)g, (byte)b, (byte)255);
    public static Color Rgba(float r, float g, float b, float a) => new(
        (byte)Math.Clamp(r * 255f, 0f, 255f), (byte)Math.Clamp(g * 255f, 0f, 255f),
        (byte)Math.Clamp(b * 255f, 0f, 255f), (byte)Math.Clamp(a * 255f, 0f, 255f));
    public static Color WithAlpha(Color c, float a) => new(c.R, c.G, c.B, (byte)Math.Clamp(a * 255f, 0f, 255f));
    public static Color Scale(Color c, float k) => new((byte)Math.Clamp(c.R * k, 0f, 255f), (byte)Math.Clamp(c.G * k, 0f, 255f), (byte)Math.Clamp(c.B * k, 0f, 255f), c.A);
    public static Vector3 To3(Vector2 p, float y) => new(p.X, y, p.Y);

    /// <summary>
    /// Composes transforms in the same order as glam (`a * b * c` applies c first).
    /// System.Numerics multiplies row vectors, so the product is reversed here.
    /// </summary>
    public static Matrix4x4 Chain(params Matrix4x4[] ms)
    {
        var r = ms[^1];
        for (int i = ms.Length - 2; i >= 0; i--) r *= ms[i];
        return r;
    }

    public static Matrix4x4 Tr(Vector3 v) => Matrix4x4.CreateTranslation(v);
    public static Matrix4x4 RotY(float a) => Matrix4x4.CreateRotationY(a);

    // ------------------------------------------------------------ triangles

    public static void Begin() { if (capV is null) Rlgl.Begin((int)DrawMode.Triangles); }
    public static void End() { if (capV is null) Rlgl.End(); }

    /// <summary>Alpha multiplier for what is drawn (ghost cars).</summary>
    public static float Fade = 1f;

    static void Emit(Vector3 p, Color c)
    {
        if (Fade < 1f) c = new Color(c.R, c.G, c.B, (byte)(c.A * Fade));
        if (capV is not null)
        {
            capV.Add(p);
            capC!.Add(c);
        }
        else
        {
            Rlgl.Color4ub(c.R, c.G, c.B, c.A);
            Rlgl.Vertex3f(p.X, p.Y, p.Z);
        }
    }

    public static void TriColors(Vector3 a, Vector3 b, Vector3 c, Color ca, Color cb, Color cc)
    {
        if (capV is null) Rlgl.CheckRenderBatchLimit(3);
        Emit(a, ca); Emit(b, cb); Emit(c, cc);
    }

    public static void Tri(Vector3 a, Vector3 b, Vector3 c, Color col) => TriColors(a, b, c, col, col, col);

    /// <summary>Quad with a colour already lit (or meant to glow).</summary>
    public static void Quad(Vector3 a, Vector3 b, Vector3 c, Vector3 d, Color col)
    {
        if (capV is null) Rlgl.CheckRenderBatchLimit(6);
        Emit(a, col); Emit(b, col); Emit(c, col);
        Emit(a, col); Emit(c, col); Emit(d, col);
    }

    /// <summary>Quad with one colour per corner (smooth shading).</summary>
    public static void QuadColors(Vector3 a, Vector3 b, Vector3 c, Vector3 d, Color ca, Color cb, Color cc, Color cd)
    {
        if (capV is null) Rlgl.CheckRenderBatchLimit(6);
        Emit(a, ca); Emit(b, cb); Emit(c, cc);
        Emit(a, ca); Emit(c, cc); Emit(d, cd);
    }

    /// <summary>Quad lit by its own normal (pointing up for ground pieces).</summary>
    public static void LitQuad(Vector3 a, Vector3 b, Vector3 c, Vector3 d, Color col)
    {
        var n = Vector3.Cross(d - a, b - a);
        n = n.LengthSquared() > 0f ? Vector3.Normalize(n) : Vector3.UnitY;
        if (n.Y < -0.5f) n = -n;
        Quad(a, b, c, d, Light.Shade(col, n));
    }

    static readonly (Vector3 n, Vector3 u, Vector3 v)[] Faces =
    [
        (Vector3.UnitY, Vector3.UnitX, Vector3.UnitZ),
        (-Vector3.UnitY, Vector3.UnitZ, Vector3.UnitX),
        (Vector3.UnitX, Vector3.UnitZ, Vector3.UnitY),
        (-Vector3.UnitX, Vector3.UnitY, Vector3.UnitZ),
        (Vector3.UnitZ, Vector3.UnitY, Vector3.UnitX),
        (-Vector3.UnitZ, Vector3.UnitX, Vector3.UnitY),
    ];

    /// <summary>Box centred on center in the local space of m, lit per face; glow skips the lighting.</summary>
    public static void Cube(in Matrix4x4 m, Vector3 center, Vector3 size, Color c, bool glow = false)
    {
        Vector3 h = size * 0.5f;
        foreach (var (n, u0, v0) in Faces)
        {
            Vector3 fc = center + n * h;
            Vector3 u = u0 * h, v = v0 * h;
            Color col = glow ? c : Light.Shade(c, Vector3.Normalize(Vector3.TransformNormal(n, m)));
            Quad(Vector3.Transform(fc - u - v, m), Vector3.Transform(fc + u - v, m), Vector3.Transform(fc + u + v, m), Vector3.Transform(fc - u + v, m), col);
        }
    }

    /// <summary>Cylinder (a cone when rTop is 0) along the local Y axis, from basePos up.</summary>
    public static void Cylinder(in Matrix4x4 m, Vector3 basePos, float rBottom, float rTop, float height, int sides, Color c, bool caps)
    {
        Vector3 top = basePos + Vector3.UnitY * height;
        Color up = Light.Shade(c, Vector3.Normalize(Vector3.TransformNormal(Vector3.UnitY, m)));
        Color down = Light.Shade(c, Vector3.Normalize(Vector3.TransformNormal(-Vector3.UnitY, m)));
        for (int i = 0; i < sides; i++)
        {
            float a0 = i / (float)sides * MathF.Tau, a1 = (i + 1) / (float)sides * MathF.Tau;
            float s0 = MathF.Sin(a0), c0 = MathF.Cos(a0), s1 = MathF.Sin(a1), c1 = MathF.Cos(a1);
            Vector3 p0 = basePos + new Vector3(s0 * rBottom, 0f, c0 * rBottom);
            Vector3 p1 = basePos + new Vector3(s1 * rBottom, 0f, c1 * rBottom);
            Vector3 p2 = top + new Vector3(s1 * rTop, 0f, c1 * rTop);
            Vector3 p3 = top + new Vector3(s0 * rTop, 0f, c0 * rTop);
            float am = (a0 + a1) * 0.5f;
            Vector3 n = Vector3.Normalize(new Vector3(MathF.Sin(am), (rBottom - rTop) / MathF.Max(height, 1e-3f), MathF.Cos(am)));
            Color col = Light.Shade(c, Vector3.Normalize(Vector3.TransformNormal(n, m)));
            Quad(Vector3.Transform(p0, m), Vector3.Transform(p1, m), Vector3.Transform(p2, m), Vector3.Transform(p3, m), col);
            if (caps)
            {
                if (rTop > 0f) Tri(Vector3.Transform(top, m), Vector3.Transform(p3, m), Vector3.Transform(p2, m), up);
                if (rBottom > 0f) Tri(Vector3.Transform(basePos, m), Vector3.Transform(p1, m), Vector3.Transform(p0, m), down);
            }
        }
    }

    /// <summary>Flat disc on the ground (light pools, turntable).</summary>
    public static void Disc(Vector3 center, float radius, int segments, Color inner, Color outer)
    {
        for (int i = 0; i < segments; i++)
        {
            float a0 = i / (float)segments * MathF.Tau, a1 = (i + 1) / (float)segments * MathF.Tau;
            var p0 = center + new Vector3(MathF.Sin(a0) * radius, 0f, MathF.Cos(a0) * radius);
            var p1 = center + new Vector3(MathF.Sin(a1) * radius, 0f, MathF.Cos(a1) * radius);
            TriColors(center, p0, p1, inner, outer, outer);
        }
    }

    // ------------------------------------------------------------ static meshes

    public static void BeginCapture()
    {
        capV = new List<Vector3>(200_000);
        capC = new List<Color>(200_000);
    }

    /// <summary>Ends a capture and uploads the triangles as GPU meshes.</summary>
    public static unsafe List<Mesh> EndCapture()
    {
        var meshes = new List<Mesh>();
        var vs = capV!;
        var cs = capC!;
        capV = null;
        capC = null;
        const int chunk = 60_000; // a multiple of 3
        for (int start = 0; start < vs.Count; start += chunk)
        {
            int count = Math.Min(chunk, vs.Count - start);
            var mesh = new Mesh(count, count / 3);
            mesh.AllocVertices();
            mesh.AllocColors();
            var v = mesh.VerticesAs<Vector3>();
            var c = mesh.ColorsAs<Color>();
            for (int i = 0; i < count; i++)
            {
                v[i] = vs[start + i];
                c[i] = cs[start + i];
            }
            UploadMesh(ref mesh, false);
            meshes.Add(mesh);
        }
        return meshes;
    }

    static Material? material;

    public static void DrawMeshes(List<Mesh> meshes)
    {
        material ??= LoadMaterialDefault();
        var mat = fogging && fogMaterial is { } fm ? fm : material.Value;
        foreach (var m in meshes) DrawMesh(m, mat, Matrix4x4.Identity);
    }

    // ------------------------------------------------------------ fog

    const string FogVertex = """
        #version 330
        in vec3 vertexPosition;
        in vec2 vertexTexCoord;
        in vec4 vertexColor;
        uniform mat4 mvp;
        uniform vec3 fogCam;
        out vec2 fragTexCoord;
        out vec4 fragColor;
        out float dist;
        void main() {
            fragTexCoord = vertexTexCoord;
            fragColor = vertexColor;
            // world-space vertices: the meshes and the batch are not transformed
            dist = length(vertexPosition - fogCam);
            gl_Position = mvp * vec4(vertexPosition, 1.0);
        }
        """;

    const string FogFragment = """
        #version 330
        in vec2 fragTexCoord;
        in vec4 fragColor;
        in float dist;
        uniform sampler2D texture0;
        uniform vec4 colDiffuse;
        uniform vec4 fogColor;
        uniform vec3 fogRange;
        out vec4 finalColor;
        void main() {
            vec4 c = texture(texture0, fragTexCoord) * colDiffuse * fragColor;
            float f = clamp((dist - fogRange.x) / max(fogRange.y - fogRange.x, 1.0), 0.0, 1.0) * fogRange.z;
            finalColor = vec4(mix(c.rgb, fogColor.rgb, f), c.a);
        }
        """;

    static Shader? fogShader;
    static Material? fogMaterial;
    static bool fogging;

    /// <summary>Draws what follows with distance fog (until FogOff): the world fades into
    /// the horizon colour from start to end metres, up to max.</summary>
    public static void FogOn(Fog fog, Vector3 cam)
    {
        if (fogShader is null)
        {
            var sh = LoadShaderFromMemory(FogVertex, FogFragment);
            fogShader = sh;
            var m = LoadMaterialDefault();
            m.Shader = sh;
            fogMaterial = m;
        }
        var shader = fogShader.Value;
        if (shader.Id == 0) return;
        SetShaderValue(shader, GetShaderLocation(shader, "fogCam"), cam, ShaderUniformDataType.Vec3);
        SetShaderValue(shader, GetShaderLocation(shader, "fogColor"), new Vector4(fog.Color.R / 255f, fog.Color.G / 255f, fog.Color.B / 255f, 1f), ShaderUniformDataType.Vec4);
        SetShaderValue(shader, GetShaderLocation(shader, "fogRange"), new Vector3(fog.Start, fog.End, fog.Max), ShaderUniformDataType.Vec3);
        Rlgl.DrawRenderBatchActive();
        BeginShaderMode(shader);
        fogging = true;
    }

    public static void FogOff()
    {
        if (!fogging) return;
        Rlgl.DrawRenderBatchActive();
        EndShaderMode();
        fogging = false;
    }

    public static void UnloadMeshes(List<Mesh> meshes)
    {
        foreach (var m in meshes) UnloadMesh(m);
        meshes.Clear();
    }

    /// <summary>Soft round sprite for smoke, dust and light glows.</summary>
    public static Texture2D SoftSprite()
    {
        const int size = 64;
        var img = GenImageColor(size, size, new Color(255, 255, 255, 0));
        for (int y = 0; y < size; y++)
            for (int x = 0; x < size; x++)
            {
                float dx = (x + 0.5f) / size * 2f - 1f, dy = (y + 0.5f) / size * 2f - 1f;
                float a = Math.Clamp(1f - MathF.Sqrt(dx * dx + dy * dy), 0f, 1f);
                ImageDrawPixel(ref img, x, y, new Color(255, 255, 255, (int)(a * a * 255f)));
            }
        var tex = LoadTextureFromImage(img);
        UnloadImage(img);
        SetTextureFilter(tex, TextureFilter.Bilinear);
        return tex;
    }

    // ------------------------------------------------------------ text

    static Font font;
    static bool fontLoaded;

    /// <summary>Loads the UI font (DejaVu Sans Bold, embedded: it has every French accent).</summary>
    public static void LoadUiFont()
    {
        using var s = Assembly.GetExecutingAssembly().GetManifestResourceStream("font.ttf");
        if (s is null) return;
        using var ms = new MemoryStream();
        s.CopyTo(ms);
        var codepoints = new List<int>();
        for (int c = 32; c < 256; c++) codepoints.Add(c);
        codepoints.AddRange([0x2014, 0x2019, 0x2026, 0x2039, 0x203A, 0x2190, 0x2191, 0x2192, 0x2193, 0x21C4, 0x2713, 0x2714, 0x25B6, 0x20AC]);
        font = LoadFontFromMemory(".ttf", ms.ToArray(), 72, codepoints.ToArray(), codepoints.Count);
        GenTextureMipmaps(ref font.Texture);
        SetTextureFilter(font.Texture, TextureFilter.Trilinear);
        fontLoaded = true;
    }

    // macroquad places text by its baseline; raylib by its top: shift up by the ascent
    const float Ascent = 0.80f;

    public static float TextWidth(string s, float size) =>
        fontLoaded ? MeasureTextEx(font, s, size, 0f).X : MeasureText(s, (int)size);

    static void Raw(string s, float x, float y, float size, Color c)
    {
        if (fontLoaded) DrawTextEx(font, s, new Vector2(x, y - size * Ascent), size, 0f, c);
        else DrawText(s, (int)x, (int)(y - size * Ascent), (int)size, c);
    }

    /// <summary>Text with a soft drop shadow, y is the baseline.</summary>
    public static void Text(string s, float x, float y, float size, Color c)
    {
        Raw(s, x + 2f, y + 2f, size, new Color(0, 0, 0, (int)(c.A * 0.5f)));
        Raw(s, x, y, size, c);
    }

    public static void TextCenter(string s, float cx, float y, float size, Color c) => Text(s, cx - TextWidth(s, size) * 0.5f, y, size, c);
    public static void TextRight(string s, float right, float y, float size, Color c) => Text(s, right - TextWidth(s, size), y, size, c);

    public static string FmtTime(float t)
    {
        int m = (int)MathF.Floor(t / 60f);
        return $"{m}:{(t - m * 60f).ToString("00.000", CultureInfo.InvariantCulture)}";
    }

    public static string FmtMoney(int n)
    {
        string s = Math.Max(n, 0).ToString(CultureInfo.InvariantCulture);
        var sb = new System.Text.StringBuilder();
        for (int i = 0; i < s.Length; i++)
        {
            if (i > 0 && (s.Length - i) % 3 == 0) sb.Append(' ');
            sb.Append(s[i]);
        }
        return sb + " $";
    }

    /// <summary>A dark translucent panel with a thin top line.</summary>
    public static void Panel(float x, float y, float w, float h, float alpha)
    {
        DrawRectangleRec(new Rectangle(x, y, w, h), Rgba(0.02f, 0.03f, 0.06f, alpha));
        DrawRectangleRec(new Rectangle(x, y, w, 2f), Rgba(1f, 1f, 1f, 0.12f * alpha / 0.6f));
    }

    public static void Rect(float x, float y, float w, float h, Color c) => DrawRectangleRec(new Rectangle(x, y, w, h), c);

    /// <summary>Forces the window's alpha channel to 1 (translucent HUD panels would show through).</summary>
    public static void OpaqueAlpha()
    {
        Rlgl.DrawRenderBatchActive();
        Rlgl.ColorMask(false, false, false, true);
        DrawRectangle(0, 0, GetScreenWidth(), GetScreenHeight(), Color.Black);
        Rlgl.DrawRenderBatchActive();
        Rlgl.ColorMask(true, true, true, true);
    }
}

/// <summary>Camera-facing squares (smoke, dust, glows), drawn back to front.</summary>
public sealed class Billboards
{
    readonly List<(Vector3 pos, float size, Color c)> items = [];

    public void Push(Vector3 pos, float size, Color c) => items.Add((pos, size, c));

    public void Draw(Camera3D cam, Texture2D tex)
    {
        if (items.Count == 0) return;
        Vector3 cp = cam.Position;
        items.Sort((a, b) => Vector3.DistanceSquared(b.pos, cp).CompareTo(Vector3.DistanceSquared(a.pos, cp)));
        foreach (var (p, s, c) in items) DrawBillboard(cam, tex, p, s, c);
        items.Clear();
    }
}

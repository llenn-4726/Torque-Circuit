// The three environments: layout, surfaces, lighting, colours and scenery.
// Port twin: ../rust/src/maps.rs (keep the tables identical).

namespace TorqueCircuit;

/// <summary>r(t) = base + Σ amp · sin(freq · t + phase); x = r cos t · stretchX, z = r sin t</summary>
public readonly record struct Shape(float Base, (float amp, float freq, float phase)[] Harmonics, float StretchX);

public enum Scenery { NightCity, Mountain, Desert }

public readonly record struct Lighting(float Ambient, float Sun, float[] SunDir, float[] SunColor);

public readonly record struct Rgb(byte R, byte G, byte B);

public sealed class MapSpec
{
    public required string Name, Subtitle, Description;
    public required Shape Shape;
    /// <summary>the alternative section: (from, to) angles on the shape (rad), amplitude (m), half waves</summary>
    public (float t0, float t1, float amp, float waves) Alt;
    public float Width;
    public Surface Road, OffRoad;
    /// <summary>guard rails along both edges instead of a run-off area</summary>
    public bool Barriers, Night;
    public Scenery Scenery;
    public required Lighting Light;
    public Rgb Sky, Ground0, Ground1, RoadColor, Kerb0, Kerb1;
    /// <summary>smoke colour (asphalt) or dust colour (dirt), with alpha</summary>
    public (Rgb c, float a) Smoke, OffDust;
}

public static class Maps
{
    public static readonly MapSpec[] All =
    [
        new MapSpec
        {
            Name = "Circuit Nocturne",
            Subtitle = "Asphalte · nuit",
            Description = "Un circuit rapide éclairé par des lampadaires. Bonne adhérence, herbe glissante.",
            Shape = new Shape(135f, [(38f, 2f, 0f), (24f, 3f, 0.5f + MathF.PI / 2f), (10f, 5f, 1.3f)], 1.25f),
            Alt = (1.2f, 2.2f, 14f, 2f),
            Width = 16f,
            Road = Surface.Asphalt,
            OffRoad = Surface.Grass,
            Barriers = false,
            Night = true,
            Scenery = Scenery.NightCity,
            Light = new Lighting(0.32f, 0.30f, [-0.3f, 0.9f, 0.2f], [0.65f, 0.75f, 1.0f]),
            Sky = new(8, 12, 30),
            Ground0 = new(34, 62, 40), Ground1 = new(31, 57, 37),
            RoadColor = new(52, 54, 62),
            Kerb0 = new(200, 40, 40), Kerb1 = new(230, 230, 230),
            Smoke = (new(210, 210, 220), 0.40f),
            OffDust = (new(90, 110, 80), 0.45f),
        },
        new MapSpec
        {
            Name = "Col des Aiguilles",
            Subtitle = "Route de montagne · rails",
            Description = "Une route étroite et sinueuse entre les sapins, bordée de rails de sécurité.",
            Shape = new Shape(150f, [(30f, 3f, 0.2f), (16f, 5f, 1.1f), (6f, 8f, 0.4f)], 1.1f),
            Alt = (3.4f, 4.4f, 8f, 2f),
            Width = 11f,
            Road = new Surface(0.97f, 1f, 0f),
            OffRoad = new Surface(0.60f, 12f, 1f),
            Barriers = true,
            Night = false,
            Scenery = Scenery.Mountain,
            Light = new Lighting(0.55f, 0.45f, [0.45f, 0.85f, 0.3f], [1f, 1f, 1f]),
            Sky = new(150, 190, 230),
            Ground0 = new(70, 110, 62), Ground1 = new(64, 102, 58),
            RoadColor = new(70, 72, 78),
            Kerb0 = new(235, 235, 235), Kerb1 = new(60, 60, 64),
            Smoke = (new(225, 225, 230), 0.42f),
            OffDust = (new(120, 110, 90), 0.45f),
        },
        new MapSpec
        {
            Name = "Canyon Rouge",
            Subtitle = "Désert · piste en terre",
            Description = "Une large piste de terre dans le désert. Ça glisse partout : le 4x4 est roi.",
            Shape = new Shape(175f, [(55f, 2f, 0.3f), (22f, 4f, 1.9f), (9f, 6f, 0.7f)], 1.35f),
            Alt = (2.5f, 3.8f, 20f, 3f),
            Width = 20f,
            Road = new Surface(0.80f, 3f, 1f),
            OffRoad = new Surface(0.55f, 20f, 1f),
            Barriers = false,
            Night = false,
            Scenery = Scenery.Desert,
            Light = new Lighting(0.58f, 0.45f, [-0.5f, 0.75f, 0.35f], [1f, 0.93f, 0.80f]),
            Sky = new(238, 196, 150),
            Ground0 = new(214, 170, 112), Ground1 = new(206, 162, 106),
            RoadColor = new(165, 112, 72),
            Kerb0 = new(140, 90, 60), Kerb1 = new(175, 125, 85),
            Smoke = (new(200, 150, 100), 0.50f),
            OffDust = (new(220, 180, 120), 0.50f),
        },
    ];
}

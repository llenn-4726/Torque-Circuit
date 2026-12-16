// Procedural sound, no audio files: engine (harmonics + noise, pitch from
// the revs), tyre screech (band-passed noise), countdown beeps, impacts and
// menu clicks. The same synth runs in the Rust port (../rust/src/audio.rs).

using Raylib_cs;
using static Raylib_cs.Raylib;

namespace TorqueCircuit;

/// <summary>One-shot sounds.</summary>
public abstract record Sfx
{
    /// <summary>countdown light (low) or GO (high)</summary>
    public sealed record Beep(bool High) : Sfx;
    public sealed record Hit(float Strength) : Sfx;
    public sealed record Click : Sfx;
    /// <summary>buying an upgrade, finishing a race</summary>
    public sealed record Cash : Sfx;
}

/// <summary>Raylib audio stream fed from the main loop: call Pump() once per frame.</summary>
public sealed class Audio : IDisposable
{
    const int Rate = 48_000;
    const int Chunk = 2048;

    readonly Synth synth = new(Rate);
    readonly short[] buffer = new short[Chunk];
    AudioStream stream;
    bool ok;

    /// <summary>Opens the default output; without a sound card the game stays silent.</summary>
    public Audio()
    {
        InitAudioDevice();
        if (!IsAudioDeviceReady()) return;
        SetAudioStreamBufferSizeDefault(Chunk);
        stream = LoadAudioStream(Rate, 16, 1);
        PlayAudioStream(stream);
        ok = true;
    }

    public void SetVolumes(float master, float engine, float effects)
    {
        synth.Master = master;
        synth.EngineVol = engine;
        synth.EffectsVol = effects;
    }

    /// <summary>Engine state of the player's car: revs 0..1, throttle 0..1, tyre slide 0..1.</summary>
    public void SetCar(bool on, float rpm, float load, float skid) => synth.Set(on, rpm, load, skid);

    public void Play(Sfx sfx)
    {
        if (ok) synth.Trigger(sfx);
    }

    /// <summary>Renders the next chunks of sound when the stream asks for them.</summary>
    public void Pump()
    {
        if (!ok) return;
        int guard = 0;
        while (IsAudioStreamProcessed(stream) && guard++ < 4)
        {
            for (int i = 0; i < Chunk; i++) buffer[i] = (short)(synth.Sample() * 32767f);
            UpdateAudioStream(stream, (ReadOnlySpan<short>)buffer, Chunk);
        }
    }

    public void Dispose()
    {
        if (!ok) return;
        ok = false;
        UnloadAudioStream(stream);
        CloseAudioDevice();
    }
}

/// <summary>The synthesizer; it has no state outside this class, so both ports sound the same.</summary>
public sealed class Synth
{
    sealed class Voice(Sfx kind)
    {
        public readonly Sfx Kind = kind;
        public float T;
    }

    readonly float rate;
    float phase, rpm, load, on, skid;
    float targetRpm, targetLoad, targetOn, targetSkid;
    public float Master = 0.8f, EngineVol = 0.7f, EffectsVol = 0.8f;
    uint noise = 0x1234_5678;
    // band-pass for the screech (biquad, direct form I)
    readonly float[] bp = new float[4];
    readonly float[] bpCoef;
    float low;
    readonly List<Voice> voices = [];

    public Synth(float rate)
    {
        this.rate = rate;
        // RBJ band-pass, 1100 Hz, Q 5
        float w0 = MathF.Tau * 1100f / rate;
        float alpha = MathF.Sin(w0) / (2f * 5f);
        float a0 = 1f + alpha;
        bpCoef = [alpha / a0, 0f, -alpha / a0, -2f * MathF.Cos(w0) / a0, (1f - alpha) / a0];
    }

    public void Set(bool engineOn, float r, float l, float s)
    {
        targetOn = engineOn ? 1f : 0f;
        targetRpm = r;
        targetLoad = l;
        targetSkid = s;
    }

    public void Trigger(Sfx s)
    {
        if (voices.Count < 16) voices.Add(new Voice(s));
    }

    float White()
    {
        // xorshift32, same sequence in both ports
        uint x = noise;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        noise = x;
        return (x >> 8) / (float)(1u << 23) - 1f;
    }

    public float Sample()
    {
        float dt = 1f / rate;
        // smooth the parameters so the sound never clicks
        float k = 1f - MathF.Exp(-dt * 12f);
        rpm += (targetRpm - rpm) * k;
        load += (targetLoad - load) * k;
        on += (targetOn - on) * k * 0.5f;
        skid += (targetSkid - skid) * k;

        // engine: firing frequency follows the revs, a few harmonics, some noise
        float f0 = 28f + rpm * 170f;
        phase = (phase + f0 * dt) % 1f;
        float p = phase * MathF.Tau;
        float n = White();
        float tone = MathF.Sin(p) * 0.55f + MathF.Sin(2f * p) * 0.3f + MathF.Sin(3f * p) * 0.18f + MathF.Sin(0.5f * p) * 0.25f;
        float rough = n * (0.10f + 0.25f * load);
        float engine = MathF.Tanh((tone + rough) * (1.2f + load * 1.3f)) * (0.22f + 0.2f * load) * on;

        // screech: band-passed noise with a slow wobble
        var c = bpCoef;
        float x = n;
        float y = c[0] * x + c[1] * bp[0] + c[2] * bp[1] - c[3] * bp[2] - c[4] * bp[3];
        bp[1] = bp[0]; bp[0] = x; bp[3] = bp[2]; bp[2] = y;
        float screech = y * 1.6f * skid * (0.8f + 0.2f * MathF.Sin(p * 0.07f));

        // one-shots
        float fx = 0f;
        low += (n - low) * 0.08f;
        foreach (var v in voices)
        {
            v.T += dt;
            float t = v.T;
            fx += v.Kind switch
            {
                Sfx.Beep b => MathF.Sin(MathF.Tau * (b.High ? 1320f : 660f) * t) * 0.3f
                              * (t < (b.High ? 0.5f : 0.22f) ? MathF.Pow(1f - t / (b.High ? 0.5f : 0.22f), 0.3f) : 0f),
                Sfx.Hit h => low * 3f * h.Strength * MathF.Exp(-t * 14f),
                Sfx.Click => MathF.Sin(MathF.Tau * 1400f * t) * 0.18f * MathF.Exp(-t * 90f),
                Sfx.Cash => MathF.Sin(MathF.Tau * (t < 0.08f ? 1046f : 1568f) * t) * 0.2f * MathF.Exp(-(t % 0.08f) * 20f) * (t < 0.4f ? 1f : 0f),
                _ => 0f,
            };
        }
        voices.RemoveAll(v => v.T >= 0.6f);

        float mix = engine * EngineVol + (screech + fx) * EffectsVol;
        return Math.Clamp(mix * Master, -1f, 1f);
    }
}

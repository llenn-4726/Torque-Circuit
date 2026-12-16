// Torque Circuit (C# / Raylib port): a racing game with three cars, three
// maps, AI opponents, a garage with upgrades, and online races over
// WebSockets. Shares its rules, tables and network protocol with the Rust
// port in ../rust, so both versions play the same and can race together.
//
//   dotnet run -c Release
//   --selftest            the checks of `cargo test` in ../rust
//   --parity              the shared rules as canonical lines (see ../PARITY.md)
//   --balance             lap times by car, map, upgrades and AI level (balance_report in ../rust)
//   --net-test host PORT | join ADDR   network check against the Rust build (see README)
//   TORQUE_SHOT=prefix    scripted tour with the AI driving, saving prefix-<label>.png

using Raylib_cs;
using TorqueCircuit;
using static Raylib_cs.Raylib;

// a Windows build has no console: the test flags print into the one that started them
if (OperatingSystem.IsWindows() && args.Length > 0) WinConsole.Attach();

if (args.Contains("--selftest"))
    return SelfTest.Run();
if (args.Contains("--balance"))
    return SelfTest.BalanceReport();
if (args.Contains("--parity"))
    return SelfTest.ParityReport();
if (args.Length >= 3 && args[0] == "--net-test")
    return NetProbe.Run(args[1], args[2]);

// window settings only: the real load (which may repair the save) comes after
var peek = Profile.Peek();
var flags = ConfigFlags.ResizableWindow | ConfigFlags.VSyncHint;
if (peek.Settings.Quality >= 1) flags |= ConfigFlags.Msaa4xHint;
SetConfigFlags(flags);
SetTraceLogLevel(TraceLogLevel.Warning);
var (winW, winH) = Settings.Resolutions[peek.Settings.Resolution];
InitWindow(winW, winH, "Torque Circuit");
// Échap is a menu key here, not "close the window"
SetExitKey(KeyboardKey.Null);
if (peek.Settings.Fullscreen) ToggleFullscreen();
Gfx.LoadUiFont();

string? shot = Environment.GetEnvironmentVariable("TORQUE_SHOT");
var (profile, warning) = Profile.Load();
using (var app = new App(profile, warning))
{
    if (shot is not null) app.Autopilot = new AiDriver(0.95f, 0f);
    int frame = 0;
    while (!WindowShouldClose())
    {
        BeginDrawing();
        app.Frame();
        Gfx.OpaqueAlpha();
        if (shot is not null && app.Script(frame) is { } label)
        {
            if (label == "end")
            {
                EndDrawing();
                break;
            }
            Rlgl.DrawRenderBatchActive();
            var img = LoadImageFromScreen();
            ExportImage(img, $"{shot}-{label}.png");
            UnloadImage(img);
        }
        EndDrawing();
        if (app.Quit) break;
        frame++;
    }
}
CloseWindow();
return 0;

static partial class WinConsole
{
    [System.Runtime.InteropServices.LibraryImport("kernel32.dll")]
    [return: System.Runtime.InteropServices.MarshalAs(System.Runtime.InteropServices.UnmanagedType.Bool)]
    private static partial bool AttachConsole(int processId);

    /// <summary>Writes to the parent console (cmd, PowerShell) when there is one.</summary>
    public static void Attach() => AttachConsole(-1);
}

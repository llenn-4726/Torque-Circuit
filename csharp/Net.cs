// Online play over WebSockets. One player hosts (player 0); the others join
// with the host's address. Each computer simulates its own car and sends its
// state 20 times a second. The host is the referee (see Referee.cs): it
// drops impossible states, rewrites the race progress with its own count,
// and is the only one to announce finish times.
//
// Messages are JSON text frames tagged by "t", the same in the Rust port
// (../rust/src/net.rs), so Rust and C# players can race together:
//   hello   {name, car, color, version}        client -> host
//   welcome {id}                               host -> client
//   reject  {reason}                           host -> client
//   lobby   {players: [{id,name,car,color}], map, laps, opts}
//   start   {players, map, laps, opts}         host -> all
//           opts: {layout: {reverse, width, alt}, weather, collisions}
//   state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide, ts}
//   finish  {id, time}                         host -> all (official; ignored from clients)
//   bye     {id}
//   ping    {ms}  /  pong {ms}                 both ways, once a second
//
// "ts" is the sender's race clock: the receiver plays remote cars a little
// in the past, between two known states (see Race.cs, SampleRemote). The
// pings measure the round trip and notice a peer that went silent.
//
// LAN search over UDP (port DiscoveryPort), JSON tagged by "t" as well:
//   find {version}                              player -> broadcast
//   game {name, port, players, map, racing, version}   host -> player

using System.Collections.Concurrent;
using System.Net;
using System.Net.Sockets;
using System.Net.WebSockets;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using System.Threading.Channels;

namespace TorqueCircuit;

public sealed record PlayerInfo(byte Id, string Name, int Car, int Color);

/// <summary>What the host chose besides the circuit and the laps. Weather: index in Race.Weathers.</summary>
public record struct NetOptions(Layout Layout, int Weather, bool Collisions)
{
    public NetOptions() : this(new Layout(), 0, true) { }

    public readonly void Write(Utf8JsonWriter w)
    {
        w.WriteStartObject("opts");
        w.WriteStartObject("layout");
        w.WriteBoolean("reverse", Layout.Reverse); w.WriteNumber("width", Layout.Width); w.WriteBoolean("alt", Layout.Alt);
        w.WriteEndObject();
        w.WriteNumber("weather", Weather); w.WriteBoolean("collisions", Collisions);
        w.WriteEndObject();
    }

    /// <summary>Like serde's defaults: a missing object or field keeps its default.</summary>
    public static NetOptions Read(JsonElement parent)
    {
        var o = new NetOptions();
        if (!parent.TryGetProperty("opts", out var e) || e.ValueKind != JsonValueKind.Object) return o;
        if (e.TryGetProperty("layout", out var l) && l.ValueKind == JsonValueKind.Object)
        {
            var lay = new Layout();
            if (l.TryGetProperty("reverse", out var r)) lay.Reverse = r.GetBoolean();
            if (l.TryGetProperty("width", out var wd)) lay.Width = wd.GetInt32();
            if (l.TryGetProperty("alt", out var a)) lay.Alt = a.GetBoolean();
            o.Layout = lay;
        }
        if (e.TryGetProperty("weather", out var we)) o.Weather = we.GetInt32();
        if (e.TryGetProperty("collisions", out var c)) o.Collisions = c.GetBoolean();
        return o;
    }

    public readonly string ToJson()
    {
        using var ms = new MemoryStream();
        using (var w = new Utf8JsonWriter(ms))
        {
            w.WriteStartObject();
            Write(w);
            w.WriteEndObject();
        }
        string text = Encoding.UTF8.GetString(ms.ToArray());
        // just the options object, as serde prints NetOptions alone
        return text["{\"opts\":".Length..^1];
    }
}

/// <summary>A network message (one JSON text frame).</summary>
public abstract record Msg
{
    public sealed record Hello(string Name, int Car, int Color, uint Version) : Msg;
    public sealed record Welcome(byte Id) : Msg;
    public sealed record Reject(string Reason) : Msg;
    public sealed record Lobby(List<PlayerInfo> Players, int Map, int Laps, NetOptions Opts) : Msg;
    public sealed record Start(List<PlayerInfo> Players, int Map, int Laps, NetOptions Opts) : Msg;
    public sealed record State(byte Id, float X, float Z, float H, float Vx, float Vz, float Yaw, float Steer, float Cp, bool Brake, float Slide, float Ts) : Msg;
    public sealed record Finish(byte Id, float Time) : Msg;
    public sealed record Bye(byte Id) : Msg;
    public sealed record Ping(ulong Ms) : Msg;
    public sealed record Pong(ulong Ms) : Msg;

    /// <summary>Same key order as serde: "t" first, then the fields as declared.</summary>
    public string Encode()
    {
        using var ms = new MemoryStream();
        using (var w = new Utf8JsonWriter(ms))
        {
            w.WriteStartObject();
            switch (this)
            {
                case Hello m:
                    w.WriteString("t", "hello"); w.WriteString("name", m.Name); w.WriteNumber("car", m.Car);
                    w.WriteNumber("color", m.Color); w.WriteNumber("version", m.Version);
                    break;
                case Welcome m: w.WriteString("t", "welcome"); w.WriteNumber("id", m.Id); break;
                case Reject m: w.WriteString("t", "reject"); w.WriteString("reason", m.Reason); break;
                case Lobby m: w.WriteString("t", "lobby"); WritePlayers(w, m.Players); w.WriteNumber("map", m.Map); w.WriteNumber("laps", m.Laps); m.Opts.Write(w); break;
                case Start m: w.WriteString("t", "start"); WritePlayers(w, m.Players); w.WriteNumber("map", m.Map); w.WriteNumber("laps", m.Laps); m.Opts.Write(w); break;
                case State m:
                    w.WriteString("t", "state"); w.WriteNumber("id", m.Id);
                    F(w, "x", m.X); F(w, "z", m.Z); F(w, "h", m.H); F(w, "vx", m.Vx); F(w, "vz", m.Vz);
                    F(w, "yaw", m.Yaw); F(w, "steer", m.Steer); F(w, "cp", m.Cp); w.WriteBoolean("brake", m.Brake); F(w, "slide", m.Slide); F(w, "ts", m.Ts);
                    break;
                case Finish m: w.WriteString("t", "finish"); w.WriteNumber("id", m.Id); F(w, "time", m.Time); break;
                case Bye m: w.WriteString("t", "bye"); w.WriteNumber("id", m.Id); break;
                case Ping m: w.WriteString("t", "ping"); w.WriteNumber("ms", m.Ms); break;
                case Pong m: w.WriteString("t", "pong"); w.WriteNumber("ms", m.Ms); break;
            }
            w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(ms.ToArray());
    }

    static void F(Utf8JsonWriter w, string key, float v) => w.WriteNumber(key, float.IsFinite(v) ? v : 0f);

    static void WritePlayers(Utf8JsonWriter w, List<PlayerInfo> players)
    {
        w.WriteStartArray("players");
        foreach (var p in players)
        {
            w.WriteStartObject();
            w.WriteNumber("id", p.Id); w.WriteString("name", p.Name); w.WriteNumber("car", p.Car); w.WriteNumber("color", p.Color);
            w.WriteEndObject();
        }
        w.WriteEndArray();
    }

    /// <summary>Parses a frame; null when it is not a message we know (like serde, unknown keys are ignored).</summary>
    public static Msg? Decode(string text)
    {
        try
        {
            using var doc = JsonDocument.Parse(text);
            var o = doc.RootElement;
            string Str(string k) => o.GetProperty(k).GetString() ?? throw new FormatException();
            int Int(string k) => o.GetProperty(k).GetInt32();
            byte Id() => o.GetProperty("id").GetByte();
            float Fl(string k) => o.GetProperty(k).GetSingle();
            List<PlayerInfo> Pl() => o.GetProperty("players").EnumerateArray()
                .Select(p => new PlayerInfo(p.GetProperty("id").GetByte(), p.GetProperty("name").GetString() ?? "", p.GetProperty("car").GetInt32(), p.GetProperty("color").GetInt32()))
                .ToList();
            return Str("t") switch
            {
                "hello" => new Hello(Str("name"), Int("car"), Int("color"), o.GetProperty("version").GetUInt32()),
                "welcome" => new Welcome(Id()),
                "reject" => new Reject(Str("reason")),
                "lobby" => new Lobby(Pl(), Int("map"), Int("laps"), NetOptions.Read(o)),
                "start" => new Start(Pl(), Int("map"), Int("laps"), NetOptions.Read(o)),
                "state" => new State(Id(), Fl("x"), Fl("z"), Fl("h"), Fl("vx"), Fl("vz"), Fl("yaw"), Fl("steer"), Fl("cp"), o.GetProperty("brake").GetBoolean(), Fl("slide"),
                    // "ts" may be missing, like serde's default
                    o.TryGetProperty("ts", out var ts) ? ts.GetSingle() : 0f),
                "finish" => new Finish(Id(), Fl("time")),
                "bye" => new Bye(Id()),
                "ping" => new Ping(o.GetProperty("ms").GetUInt64()),
                "pong" => new Pong(o.GetProperty("ms").GetUInt64()),
                _ => null,
            };
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or FormatException or InvalidOperationException)
        {
            return null;
        }
    }
}

/// <summary>What the game needs to know.</summary>
public abstract record NetEvent
{
    public sealed record Joined(byte Id) : NetEvent;
    public sealed record Lobby(List<PlayerInfo> Players, int Map, int Laps, NetOptions Opts) : NetEvent;
    public sealed record Start(List<PlayerInfo> Players, int Map, int Laps, NetOptions Opts) : NetEvent;
    public sealed record State(Msg.State Msg) : NetEvent;
    public sealed record Finish(byte Id, float Time) : NetEvent;
    public sealed record Left(byte Id) : NetEvent;
    public sealed record Rejected(string Reason) : NetEvent;
    /// <summary>The whole sentence to show.</summary>
    public sealed record Disconnected(string Reason) : NetEvent;
}

/// <summary>One WebSocket: a send loop fed by Send, a read loop filling Inbox. Null in Inbox = closed.</summary>
sealed class Pipe
{
    WebSocket? ws;
    readonly Channel<string> outbox = Channel.CreateUnbounded<string>();
    public readonly ConcurrentQueue<Msg?> Inbox = new();
    /// <summary>the socket is up (a client's comes up in the background)</summary>
    public volatile bool Open;
    /// <summary>why the socket never came up</summary>
    public volatile string? Failure;
    volatile bool closeAsked;
    int closed;
    readonly TaskCompletionSource readDone = new(TaskCreationOptions.RunContinuationsAsynchronously);

    public Pipe(WebSocket ws)
    {
        Start(ws);
    }

    /// <summary>Opens the socket off the game thread; what is sent meanwhile waits in the outbox.</summary>
    public Pipe(Func<Task<WebSocket>> open)
    {
        _ = Task.Run(async () =>
        {
            WebSocket w;
            try { w = await open(); }
            catch (Exception e)
            {
                Failure = e.Message;
                MarkClosed();
                return;
            }
            if (closeAsked)
            {
                // left before the socket came up
                w.Abort();
                w.Dispose();
                MarkClosed();
                return;
            }
            Start(w);
        });
    }

    void Start(WebSocket w)
    {
        ws = w;
        Open = true;
        _ = Task.Run(SendLoop);
        _ = Task.Run(ReadLoop);
    }

    public void Send(string text) => outbox.Writer.TryWrite(text);

    /// <summary>Sends what is queued, then closes the socket.</summary>
    public void Close()
    {
        closeAsked = true;
        outbox.Writer.TryComplete();
    }

    void MarkClosed()
    {
        if (Interlocked.Exchange(ref closed, 1) == 0) Inbox.Enqueue(null);
    }

    async Task SendLoop()
    {
        var w = ws!;
        try
        {
            await foreach (var text in outbox.Reader.ReadAllAsync())
                await w.SendAsync(Encoding.UTF8.GetBytes(text), WebSocketMessageType.Text, true, CancellationToken.None);
            using var cts = new CancellationTokenSource(500);
            await w.CloseOutputAsync(WebSocketCloseStatus.NormalClosure, null, cts.Token);
            // a moment for the other side's close, so no unread byte turns into a reset
            await Task.WhenAny(readDone.Task, Task.Delay(500));
        }
        catch (Exception) { }
        MarkClosed();
        w.Abort();
    }

    async Task ReadLoop()
    {
        var w = ws!;
        var buf = new byte[16 * 1024];
        var acc = new MemoryStream();
        try
        {
            while (w.State == WebSocketState.Open || w.State == WebSocketState.CloseSent)
            {
                var r = await w.ReceiveAsync(buf, CancellationToken.None);
                if (r.MessageType == WebSocketMessageType.Close) break;
                acc.Write(buf, 0, r.Count);
                if (!r.EndOfMessage) continue;
                if (r.MessageType == WebSocketMessageType.Text && Msg.Decode(Encoding.UTF8.GetString(acc.GetBuffer(), 0, (int)acc.Length)) is { } m)
                    Inbox.Enqueue(m);
                acc.SetLength(0);
            }
        }
        catch (Exception) { }
        readDone.TrySetResult();
        MarkClosed();
        outbox.Writer.TryComplete();
    }
}

public abstract class Net
{
    public const int Port = 47820;
    /// <summary>2: the host referees positions and finish times.
    /// 3: pings, timeouts, and the sender's clock in each state.
    /// 4: race options (layout, weather, collisions) in the lobby and start messages.</summary>
    public const uint Version = 5;
    /// <summary>UDP port where hosts answer "who is there?" on the local network.</summary>
    public const int DiscoveryPort = 47821;
    /// <summary>A player silent this long (seconds) is shown to the host as not answering.</summary>
    public const float SilentAfter = 2f;
    public const int MaxPlayers = 6;
    /// <summary>Seconds between two pings, each way.</summary>
    public const float PingEvery = 1f;
    /// <summary>Seconds of silence after which the other side counts as gone.</summary>
    public const float Timeout = 6f;
    /// <summary>Seconds a new connection has to say hello.</summary>
    public const float HelloTimeout = 5f;
    /// <summary>Seconds between two states of the local car (20 a second).</summary>
    public const float SendEvery = 0.05f;
    /// <summary>The one-way delay taken into account is at most this (seconds).</summary>
    public const float MaxOneWay = 0.25f;

    /// <summary>Milliseconds on a clock, for pings.</summary>
    protected static ulong Ms(System.Diagnostics.Stopwatch clock) => (ulong)clock.ElapsedMilliseconds;

    /// <summary>Round trip in seconds from an echoed ping, folded into the running estimate.</summary>
    protected static float? FoldRtt(float? rtt, System.Diagnostics.Stopwatch clock, ulong ms)
    {
        ulong now = Ms(clock);
        float sample = (now > ms ? now - ms : 0) / 1000f;
        if (sample > Timeout) return rtt;
        return rtt is float r ? r + (sample - r) * 0.25f : sample;
    }

    public abstract byte? MyId { get; }
    public abstract List<NetEvent> Poll();
    /// <summary>Sends a message from this player (the host relays it to everybody).</summary>
    public abstract void Send(Msg m);
    public abstract void Close();

    /// <summary>This computer's address on the local network, to tell the other players.</summary>
    public static string? LanIp()
    {
        try
        {
            // connecting a UDP socket sends nothing; it only picks the outgoing interface
            using var s = new Socket(AddressFamily.InterNetwork, SocketType.Dgram, ProtocolType.Udp);
            s.Connect(IPAddress.Parse("192.0.2.1"), 9);
            return (s.LocalEndPoint as IPEndPoint)?.Address.ToString();
        }
        catch (SocketException) { return null; }
    }
}

public sealed class Host : Net
{
    sealed class Peer(Pipe pipe, float now)
    {
        public readonly Pipe Pipe = pipe;
        public PlayerInfo? Info;
        public bool Alive = true;
        public readonly float Joined = now;
        public float Heard = now, Pinged = now;
        public float? Rtt;

        /// <summary>Half the round trip: how late this peer's messages arrive.</summary>
        public float OneWay => MathF.Min((Rtt ?? 0f) * 0.5f, MaxOneWay);
    }

    public PlayerInfo Me;
    readonly List<Peer> peers = [];
    readonly ConcurrentQueue<Pipe> newPeers = new();
    readonly TcpListener listener;
    byte nextId = 1;
    public int Map, Laps;
    public NetOptions Opts = new();
    public bool Racing;
    Referee? referee;
    /// <summary>answers the LAN search (null when another host on this computer has the port)</summary>
    readonly UdpClient? beacon;
    readonly int port;
    readonly System.Diagnostics.Stopwatch raceStart = new();
    readonly System.Diagnostics.Stopwatch epoch = System.Diagnostics.Stopwatch.StartNew();

    /// <summary>Listens on all interfaces; throws a message when the port is taken.</summary>
    public Host(PlayerInfo me, int map, int laps, int port)
    {
        Me = me with { Id = 0 };
        Map = map;
        Laps = laps;
        this.port = port;
        try
        {
            listener = new TcpListener(IPAddress.Any, port);
            listener.Start();
        }
        catch (SocketException e)
        {
            throw new InvalidOperationException($"port {port} : {e.Message}");
        }
        _ = Task.Run(AcceptLoop);
        try
        {
            var b = new UdpClient(AddressFamily.InterNetwork);
            b.Client.Bind(new IPEndPoint(IPAddress.Any, DiscoveryPort));
            beacon = b;
        }
        catch (SocketException) { beacon = null; }
    }

    /// <summary>Players that have not been heard from for a while: (id, seconds).</summary>
    public List<(byte id, float quiet)> Silent()
    {
        float now = (float)epoch.Elapsed.TotalSeconds;
        return peers.Where(p => p.Alive && p.Info is not null && now - p.Heard > SilentAfter).Select(p => (p.Info!.Id, now - p.Heard)).ToList();
    }

    /// <summary>Sends a player away (the host chose to go on without them).</summary>
    public List<NetEvent> Kick(byte id)
    {
        var events = new List<NetEvent>();
        if (peers.Find(p => p.Alive && p.Info?.Id == id) is { } peer)
        {
            peer.Pipe.Send(new Msg.Reject("ne répondait plus").Encode());
            DropPeer(peer, events);
        }
        peers.RemoveAll(p => !p.Alive);
        return events;
    }

    /// <summary>Answers the "who is there?" of players looking for a game.</summary>
    void AnswerSearch()
    {
        if (beacon is null) return;
        try
        {
            while (beacon.Available > 0)
            {
                var from = new IPEndPoint(IPAddress.Any, 0);
                byte[] data = beacon.Receive(ref from);
                if (Beacon.Decode(data) is not Beacon.Find) continue;
                var game = new Beacon.Game(Me.Name, port, Players().Count, Map, Racing, Version);
                byte[] text = Encoding.UTF8.GetBytes(game.Encode());
                beacon.Send(text, text.Length, from);
            }
        }
        catch (SocketException) { }
    }

    async Task AcceptLoop()
    {
        while (true)
        {
            TcpClient client;
            try { client = await listener.AcceptTcpClientAsync(); }
            catch (Exception) { return; }
            _ = Task.Run(async () =>
            {
                try
                {
                    client.NoDelay = true;
                    var stream = client.GetStream();
                    using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(5));
                    if (!await Handshake(stream, cts.Token)) { client.Close(); return; }
                    var ws = WebSocket.CreateFromStream(stream, new WebSocketCreationOptions { IsServer = true, KeepAliveInterval = TimeSpan.FromSeconds(10) });
                    newPeers.Enqueue(new Pipe(ws));
                }
                catch (Exception) { client.Close(); }
            });
        }
    }

    /// <summary>Reads the HTTP upgrade request and answers "101 Switching Protocols".</summary>
    static async Task<bool> Handshake(NetworkStream stream, CancellationToken ct)
    {
        var head = new List<byte>();
        var one = new byte[1];
        while (head.Count < 8192)
        {
            if (await stream.ReadAsync(one, ct) == 0) return false;
            head.Add(one[0]);
            int n = head.Count;
            if (n >= 4 && head[n - 4] == '\r' && head[n - 3] == '\n' && head[n - 2] == '\r' && head[n - 1] == '\n') break;
        }
        string text = Encoding.ASCII.GetString(head.ToArray());
        string? key = null;
        foreach (var line in text.Split("\r\n"))
        {
            int colon = line.IndexOf(':');
            if (colon > 0 && line[..colon].Trim().Equals("Sec-WebSocket-Key", StringComparison.OrdinalIgnoreCase))
                key = line[(colon + 1)..].Trim();
        }
        if (key is null || !text.StartsWith("GET ", StringComparison.Ordinal))
        {
            await stream.WriteAsync(Encoding.ASCII.GetBytes("HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\n\r\n"), ct);
            return false;
        }
        string accept = Convert.ToBase64String(SHA1.HashData(Encoding.ASCII.GetBytes(key + "258EAFA5-E914-47DA-95CA-C5AB0DC85B11")));
        string reply = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
                       $"Sec-WebSocket-Accept: {accept}\r\n\r\n";
        await stream.WriteAsync(Encoding.ASCII.GetBytes(reply), ct);
        return true;
    }

    public override byte? MyId => 0;

    public List<PlayerInfo> Players()
    {
        var list = new List<PlayerInfo> { Me };
        list.AddRange(peers.Where(p => p.Alive && p.Info is not null).Select(p => p.Info!));
        return list;
    }

    /// <summary>Round trip to a player (seconds), once known.</summary>
    public float? PeerRtt(byte id) => peers.Find(p => p.Alive && p.Info?.Id == id)?.Rtt;

    void Broadcast(Msg m, byte? except)
    {
        string text = m.Encode();
        foreach (var p in peers)
            if (p.Alive && p.Info is { } info && info.Id != except) p.Pipe.Send(text);
    }

    public void SendLobby() => Broadcast(new Msg.Lobby(Players(), Map, Laps, Opts), null);

    public void StartRace()
    {
        Racing = true;
        var players = Players();
        referee = new Referee(Map, Opts.Layout, Laps, players);
        raceStart.Restart();
        Broadcast(new Msg.Start(players, Map, Laps, Opts), null);
    }

    /// <summary>Back to the lobby after a race: new players may join again.</summary>
    public void EndRace()
    {
        Racing = false;
        referee = null;
        SendLobby();
    }

    /// <summary>A peer is gone: everybody hears about it. True when it was a player.</summary>
    bool DropPeer(Peer peer, List<NetEvent> events)
    {
        if (!peer.Alive) return false;
        peer.Alive = false;
        peer.Pipe.Close();
        if (peer.Info is not { } gone) return false;
        Broadcast(new Msg.Bye(gone.Id), null);
        events.Add(new NetEvent.Left(gone.Id));
        return true;
    }

    public override List<NetEvent> Poll()
    {
        var events = new List<NetEvent>();
        float now = (float)epoch.Elapsed.TotalSeconds;
        AnswerSearch();
        while (newPeers.TryDequeue(out var pipe)) peers.Add(new Peer(pipe, now));
        bool lobbyChanged = false;
        foreach (var peer in peers)
        {
            while (peer.Alive && peer.Pipe.Inbox.TryDequeue(out var msg))
            {
                if (msg is null)
                {
                    lobbyChanged |= DropPeer(peer, events);
                    break;
                }
                peer.Heard = now;
                switch (msg)
                {
                    case Msg.Ping ping:
                        peer.Pipe.Send(new Msg.Pong(ping.Ms).Encode());
                        break;
                    case Msg.Pong pong:
                        peer.Rtt = FoldRtt(peer.Rtt, epoch, pong.Ms);
                        break;
                    case Msg.Hello h when peer.Info is null:
                    {
                        int count = Players().Count;
                        string? reason = h.Version != Version ? "version différente du jeu"
                            : Racing ? "une course est en cours"
                            : count >= MaxPlayers ? "la partie est pleine"
                            : null;
                        if (reason is not null)
                        {
                            peer.Pipe.Send(new Msg.Reject(reason).Encode());
                            peer.Pipe.Close();
                            peer.Alive = false;
                            break;
                        }
                        byte id = nextId;
                        nextId = (byte)Math.Max(nextId + 1 & 0xFF, 1);
                        peer.Info = new PlayerInfo(id, Profile.CleanName(h.Name), Math.Clamp(h.Car, 0, 2), ((h.Color % Cars.Paints.Length) + Cars.Paints.Length) % Cars.Paints.Length);
                        peer.Pipe.Send(new Msg.Welcome(id).Encode());
                        // a first ping right away: the round trip is known before the start
                        peer.Pipe.Send(new Msg.Ping(Ms(epoch)).Encode());
                        peer.Pinged = now;
                        events.Add(new NetEvent.Joined(id));
                        lobbyChanged = true;
                        break;
                    }
                    case Msg.State s when peer.Info is { } info:
                    {
                        // a client may only speak for itself; the host's clock when the car
                        // was there: its message took about half a round trip
                        float clock = (float)raceStart.Elapsed.TotalSeconds - Race.Countdown - peer.OneWay;
                        var verdict = referee?.Observe(info.Id, new System.Numerics.Vector2(s.X, s.Z), clock) ?? new Verdict.Accept(s.Cp);
                        float progress;
                        switch (verdict)
                        {
                            case Verdict.Accept a: progress = a.Progress; break;
                            case Verdict.Finished f: progress = f.Progress; break;
                            case Verdict.Kick:
                                peer.Pipe.Send(new Msg.Reject("positions incohérentes").Encode());
                                lobbyChanged |= DropPeer(peer, events);
                                continue;
                            default: continue;
                        }
                        var m = s with { Id = info.Id, Cp = progress };
                        Broadcast(m, info.Id);
                        events.Add(new NetEvent.State(m));
                        if (verdict is Verdict.Finished done)
                        {
                            // the official time goes to everybody, the finisher included
                            Broadcast(new Msg.Finish(info.Id, done.Time), null);
                            events.Add(new NetEvent.Finish(info.Id, done.Time));
                        }
                        break;
                    }
                    // finish times come from the referee, never from the clients
                    case Msg.Finish:
                        break;
                }
            }
            if (!peer.Alive) continue;
            if (peer.Info is null && now - peer.Joined > HelloTimeout)
            {
                // connected but never said who it is
                peer.Alive = false;
                peer.Pipe.Close();
            }
            else if (now - peer.Heard > Timeout)
                lobbyChanged |= DropPeer(peer, events);
            else if (peer.Info is not null && now - peer.Pinged >= PingEvery)
            {
                peer.Pipe.Send(new Msg.Ping(Ms(epoch)).Encode());
                peer.Pinged = now;
            }
        }
        peers.RemoveAll(p => !p.Alive);
        if (lobbyChanged && !Racing) SendLobby();
        if (lobbyChanged) events.Add(new NetEvent.Lobby(Players(), Map, Laps, Opts));
        return events;
    }

    public override void Send(Msg m) => Broadcast(m, null);

    public override void Close()
    {
        foreach (var p in peers) p.Pipe.Close();
        peers.Clear();
        listener.Stop();
        beacon?.Dispose();
    }
}

public sealed class Client : Net
{
    public byte? Id;
    readonly Pipe pipe;
    bool closed, open;
    readonly System.Diagnostics.Stopwatch epoch = System.Diagnostics.Stopwatch.StartNew();
    float heard, pinged;
    /// <summary>round trip to the host (seconds), once a pong came back</summary>
    public float? Rtt;

    Client(Pipe pipe) => this.pipe = pipe;

    /// <summary>Starts joining addr ("192.168.1.20" or "host:port") without waiting:
    /// Poll reports Joined, or Disconnected with the reason.</summary>
    public static Client Connect(string addr, string name, int car, int color)
    {
        addr = addr.Trim();
        var c = new Client(new Pipe(() => OpenSocket(addr)));
        // queued now, sent as soon as the socket is up
        c.pipe.Send(new Msg.Hello(name, car, color, Version).Encode());
        return c;
    }

    /// <summary>Resolves, connects and shakes hands: the slow part of joining, run off the game thread.</summary>
    static async Task<WebSocket> OpenSocket(string addr)
    {
        string withPort = addr.Contains(':') ? addr : $"{addr}:{Port}";
        if (!Uri.TryCreate($"ws://{withPort}/", UriKind.Absolute, out var uri))
            throw new InvalidOperationException("adresse invalide");
        var ws = new ClientWebSocket();
        ws.Options.KeepAliveInterval = TimeSpan.FromSeconds(10);
        try
        {
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(5));
            await ws.ConnectAsync(uri, cts.Token);
        }
        catch (Exception e)
        {
            ws.Dispose();
            throw new InvalidOperationException(e is OperationCanceledException ? "pas de réponse" : e.InnerException?.Message ?? e.Message);
        }
        return ws;
    }

    /// <summary>Half the round trip to the host (seconds): how late the host's messages arrive.</summary>
    public float OneWay => MathF.Min((Rtt ?? 0f) * 0.5f, MaxOneWay);

    public override byte? MyId => Id;

    public override List<NetEvent> Poll()
    {
        var events = new List<NetEvent>();
        if (closed) return events;
        float now = (float)epoch.Elapsed.TotalSeconds;
        if (!open && pipe.Open)
        {
            open = true;
            heard = now;
            // a first ping right away
            pipe.Send(new Msg.Ping(Ms(epoch)).Encode());
            pinged = now;
        }
        while (pipe.Inbox.TryDequeue(out var msg))
        {
            if (msg is null)
            {
                closed = true;
                events.Add(new NetEvent.Disconnected(pipe.Failure is { } why ? $"Connexion impossible : {why}" : "Déconnecté : l'hôte a fermé la partie"));
                return events;
            }
            heard = now;
            switch (msg)
            {
                case Msg.Ping p: pipe.Send(new Msg.Pong(p.Ms).Encode()); break;
                case Msg.Pong p: Rtt = FoldRtt(Rtt, epoch, p.Ms); break;
                case Msg.Welcome w:
                    Id = w.Id;
                    events.Add(new NetEvent.Joined(w.Id));
                    break;
                case Msg.Reject r:
                    closed = true;
                    events.Add(new NetEvent.Rejected(r.Reason));
                    return events;
                case Msg.Lobby l: events.Add(new NetEvent.Lobby(l.Players, Math.Clamp(l.Map, 0, Maps.Count - 1), l.Laps, l.Opts)); break;
                case Msg.Start s: events.Add(new NetEvent.Start(s.Players, Math.Clamp(s.Map, 0, Maps.Count - 1), s.Laps, s.Opts)); break;
                case Msg.State s: events.Add(new NetEvent.State(s)); break;
                case Msg.Finish f: events.Add(new NetEvent.Finish(f.Id, f.Time)); break;
                case Msg.Bye b: events.Add(new NetEvent.Left(b.Id)); break;
            }
        }
        if (open)
        {
            if (now - heard > Timeout)
            {
                closed = true;
                events.Add(new NetEvent.Disconnected($"Déconnecté : plus de nouvelles de l'hôte depuis {Timeout:0} s"));
            }
            else if (now - pinged >= PingEvery)
            {
                pipe.Send(new Msg.Ping(Ms(epoch)).Encode());
                pinged = now;
            }
        }
        return events;
    }

    public override void Send(Msg m) => pipe.Send(m.Encode());

    public override void Close() => pipe.Close();
}

/// <summary>The LAN search, over UDP (JSON tagged by "t" like the game messages).</summary>
public abstract record Beacon
{
    /// <summary>a player looking for games</summary>
    public sealed record Find(uint Version) : Beacon;
    /// <summary>a host's answer</summary>
    public sealed record Game(string Name, int Port, int Players, int Map, bool Racing, uint Version) : Beacon;

    public string Encode()
    {
        using var ms = new MemoryStream();
        using (var w = new Utf8JsonWriter(ms))
        {
            w.WriteStartObject();
            switch (this)
            {
                case Find f: w.WriteString("t", "find"); w.WriteNumber("version", f.Version); break;
                case Game g:
                    w.WriteString("t", "game"); w.WriteString("name", g.Name); w.WriteNumber("port", g.Port); w.WriteNumber("players", g.Players);
                    w.WriteNumber("map", g.Map); w.WriteBoolean("racing", g.Racing); w.WriteNumber("version", g.Version);
                    break;
            }
            w.WriteEndObject();
        }
        return Encoding.UTF8.GetString(ms.ToArray());
    }

    public static Beacon? Decode(byte[] data)
    {
        try
        {
            using var doc = JsonDocument.Parse(data);
            var o = doc.RootElement;
            return o.GetProperty("t").GetString() switch
            {
                "find" => new Find(o.GetProperty("version").GetUInt32()),
                "game" => new Game(o.GetProperty("name").GetString() ?? "", o.GetProperty("port").GetInt32(), o.GetProperty("players").GetInt32(),
                    o.GetProperty("map").GetInt32(), o.GetProperty("racing").GetBoolean(), o.GetProperty("version").GetUInt32()),
                _ => null,
            };
        }
        catch (Exception e) when (e is JsonException or KeyNotFoundException or FormatException or InvalidOperationException) { return null; }
    }
}

/// <summary>A game found on the local network. Addr: address to join ("192.168.1.20:47820").</summary>
public sealed record LanGame(string Addr, string Name, int Players, int Map, bool Racing, uint Version, float Seen);

/// <summary>Looks for games on the local network: asks every second, keeps the answers
/// heard in the last 4 seconds.</summary>
public sealed class Finder : IDisposable
{
    readonly UdpClient? sock;
    float? asked;
    public List<LanGame> Games = [];
    readonly System.Diagnostics.Stopwatch clock = System.Diagnostics.Stopwatch.StartNew();
    /// <summary>where to ask: the broadcast address, and this computer</summary>
    static readonly IPEndPoint[] Targets = [new(IPAddress.Broadcast, Net.DiscoveryPort), new(IPAddress.Loopback, Net.DiscoveryPort)];

    public Finder()
    {
        try
        {
            sock = new UdpClient(new IPEndPoint(IPAddress.Any, 0)) { EnableBroadcast = true };
        }
        catch (SocketException) { sock = null; }
    }

    public void Poll()
    {
        if (sock is null) return;
        float now = (float)clock.Elapsed.TotalSeconds;
        try
        {
            if (asked is not float t || now - t >= 1f)
            {
                asked = now;
                byte[] text = Encoding.UTF8.GetBytes(new Beacon.Find(Net.Version).Encode());
                foreach (var target in Targets)
                {
                    try { sock.Send(text, text.Length, target); }
                    catch (SocketException) { }
                }
            }
            while (sock.Available > 0)
            {
                var from = new IPEndPoint(IPAddress.Any, 0);
                byte[] data = sock.Receive(ref from);
                if (Beacon.Decode(data) is not Beacon.Game g) continue;
                string addr = $"{from.Address}:{g.Port}";
                var game = new LanGame(addr, Profile.CleanName(g.Name), g.Players, Math.Clamp(g.Map, 0, Maps.Count - 1), g.Racing, g.Version, now);
                int k = Games.FindIndex(x => x.Addr == addr);
                if (k >= 0) Games[k] = game; else Games.Add(game);
            }
        }
        catch (SocketException) { }
        // the same game may answer on loopback and on the LAN address: keep one
        Games.RemoveAll(g => now - g.Seen >= 4f);
        var seen = new HashSet<(string, string, int)>();
        Games = Games.Where(g => seen.Add((g.Name, g.Addr[(g.Addr.LastIndexOf(':') + 1)..], g.Players))).ToList();
    }

    public void Dispose() => sock?.Dispose();
}

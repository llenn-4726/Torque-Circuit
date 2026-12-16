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
//   lobby   {players: [{id,name,car,color}], map, laps}
//   start   {players, map, laps}               host -> all
//   state   {id, x, z, h, vx, vz, yaw, steer, cp, brake, slide}
//   finish  {id, time}                         host -> all (official; ignored from clients)
//   bye     {id}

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

/// <summary>A network message (one JSON text frame).</summary>
public abstract record Msg
{
    public sealed record Hello(string Name, int Car, int Color, uint Version) : Msg;
    public sealed record Welcome(byte Id) : Msg;
    public sealed record Reject(string Reason) : Msg;
    public sealed record Lobby(List<PlayerInfo> Players, int Map, int Laps) : Msg;
    public sealed record Start(List<PlayerInfo> Players, int Map, int Laps) : Msg;
    public sealed record State(byte Id, float X, float Z, float H, float Vx, float Vz, float Yaw, float Steer, float Cp, bool Brake, float Slide) : Msg;
    public sealed record Finish(byte Id, float Time) : Msg;
    public sealed record Bye(byte Id) : Msg;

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
                case Lobby m: w.WriteString("t", "lobby"); WritePlayers(w, m.Players); w.WriteNumber("map", m.Map); w.WriteNumber("laps", m.Laps); break;
                case Start m: w.WriteString("t", "start"); WritePlayers(w, m.Players); w.WriteNumber("map", m.Map); w.WriteNumber("laps", m.Laps); break;
                case State m:
                    w.WriteString("t", "state"); w.WriteNumber("id", m.Id);
                    F(w, "x", m.X); F(w, "z", m.Z); F(w, "h", m.H); F(w, "vx", m.Vx); F(w, "vz", m.Vz);
                    F(w, "yaw", m.Yaw); F(w, "steer", m.Steer); F(w, "cp", m.Cp); w.WriteBoolean("brake", m.Brake); F(w, "slide", m.Slide);
                    break;
                case Finish m: w.WriteString("t", "finish"); w.WriteNumber("id", m.Id); F(w, "time", m.Time); break;
                case Bye m: w.WriteString("t", "bye"); w.WriteNumber("id", m.Id); break;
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
                "lobby" => new Lobby(Pl(), Int("map"), Int("laps")),
                "start" => new Start(Pl(), Int("map"), Int("laps")),
                "state" => new State(Id(), Fl("x"), Fl("z"), Fl("h"), Fl("vx"), Fl("vz"), Fl("yaw"), Fl("steer"), Fl("cp"), o.GetProperty("brake").GetBoolean(), Fl("slide")),
                "finish" => new Finish(Id(), Fl("time")),
                "bye" => new Bye(Id()),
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
    public sealed record Lobby(List<PlayerInfo> Players, int Map, int Laps) : NetEvent;
    public sealed record Start(List<PlayerInfo> Players, int Map, int Laps) : NetEvent;
    public sealed record State(Msg.State Msg) : NetEvent;
    public sealed record Finish(byte Id, float Time) : NetEvent;
    public sealed record Left(byte Id) : NetEvent;
    public sealed record Rejected(string Reason) : NetEvent;
    public sealed record Disconnected(string Reason) : NetEvent;
}

/// <summary>One WebSocket: a send loop fed by Send, a read loop filling Inbox. Null in Inbox = closed.</summary>
sealed class Pipe
{
    readonly WebSocket ws;
    readonly Channel<string> outbox = Channel.CreateUnbounded<string>();
    public readonly ConcurrentQueue<Msg?> Inbox = new();
    int closed;

    public Pipe(WebSocket ws)
    {
        this.ws = ws;
        _ = Task.Run(SendLoop);
        _ = Task.Run(ReadLoop);
    }

    public void Send(string text) => outbox.Writer.TryWrite(text);

    /// <summary>Sends what is queued, then closes the socket.</summary>
    public void Close() => outbox.Writer.TryComplete();

    void MarkClosed()
    {
        if (Interlocked.Exchange(ref closed, 1) == 0) Inbox.Enqueue(null);
    }

    async Task SendLoop()
    {
        try
        {
            await foreach (var text in outbox.Reader.ReadAllAsync())
                await ws.SendAsync(Encoding.UTF8.GetBytes(text), WebSocketMessageType.Text, true, CancellationToken.None);
            using var cts = new CancellationTokenSource(500);
            await ws.CloseOutputAsync(WebSocketCloseStatus.NormalClosure, null, cts.Token);
        }
        catch (Exception) { }
        MarkClosed();
        ws.Abort();
    }

    async Task ReadLoop()
    {
        var buf = new byte[16 * 1024];
        var acc = new MemoryStream();
        try
        {
            while (ws.State == WebSocketState.Open || ws.State == WebSocketState.CloseSent)
            {
                var r = await ws.ReceiveAsync(buf, CancellationToken.None);
                if (r.MessageType == WebSocketMessageType.Close) break;
                acc.Write(buf, 0, r.Count);
                if (!r.EndOfMessage) continue;
                if (r.MessageType == WebSocketMessageType.Text && Msg.Decode(Encoding.UTF8.GetString(acc.GetBuffer(), 0, (int)acc.Length)) is { } m)
                    Inbox.Enqueue(m);
                acc.SetLength(0);
            }
        }
        catch (Exception) { }
        MarkClosed();
        outbox.Writer.TryComplete();
    }
}

public abstract class Net
{
    public const int Port = 47820;
    /// <summary>2: the host referees positions and finish times.</summary>
    public const uint Version = 2;
    public const int MaxPlayers = 6;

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
    sealed class Peer(Pipe pipe)
    {
        public readonly Pipe Pipe = pipe;
        public PlayerInfo? Info;
        public bool Alive = true;
    }

    public PlayerInfo Me;
    readonly List<Peer> peers = [];
    readonly ConcurrentQueue<Pipe> newPeers = new();
    readonly TcpListener listener;
    byte nextId = 1;
    public int Map, Laps;
    public bool Racing;
    Referee? referee;
    readonly System.Diagnostics.Stopwatch raceStart = new();

    /// <summary>Listens on all interfaces; throws a message when the port is taken.</summary>
    public Host(PlayerInfo me, int map, int laps, int port)
    {
        Me = me with { Id = 0 };
        Map = map;
        Laps = laps;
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

    void Broadcast(Msg m, byte? except)
    {
        string text = m.Encode();
        foreach (var p in peers)
            if (p.Alive && p.Info is { } info && info.Id != except) p.Pipe.Send(text);
    }

    public void SendLobby() => Broadcast(new Msg.Lobby(Players(), Map, Laps), null);

    public void StartRace()
    {
        Racing = true;
        var players = Players();
        referee = new Referee(Map, Laps, players);
        raceStart.Restart();
        Broadcast(new Msg.Start(players, Map, Laps), null);
    }

    /// <summary>Back to the lobby after a race: new players may join again.</summary>
    public void EndRace()
    {
        Racing = false;
        referee = null;
        SendLobby();
    }

    public override List<NetEvent> Poll()
    {
        var events = new List<NetEvent>();
        while (newPeers.TryDequeue(out var pipe)) peers.Add(new Peer(pipe));
        bool lobbyChanged = false;
        foreach (var peer in peers)
        {
            while (peer.Alive && peer.Pipe.Inbox.TryDequeue(out var msg))
            {
                switch (msg)
                {
                    case null:
                        peer.Alive = false;
                        if (peer.Info is { } gone)
                        {
                            Broadcast(new Msg.Bye(gone.Id), null);
                            events.Add(new NetEvent.Left(gone.Id));
                            lobbyChanged = true;
                        }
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
                        events.Add(new NetEvent.Joined(id));
                        lobbyChanged = true;
                        break;
                    }
                    case Msg.State s when peer.Info is { } info:
                    {
                        // a client may only speak for itself
                        float clock = (float)raceStart.Elapsed.TotalSeconds - Race.Countdown;
                        var verdict = referee?.Observe(info.Id, new System.Numerics.Vector2(s.X, s.Z), clock) ?? new Verdict.Accept(s.Cp);
                        float progress;
                        switch (verdict)
                        {
                            case Verdict.Accept a: progress = a.Progress; break;
                            case Verdict.Finished f: progress = f.Progress; break;
                            case Verdict.Kick:
                                peer.Pipe.Send(new Msg.Reject("positions incohérentes").Encode());
                                peer.Pipe.Close();
                                peer.Alive = false;
                                Broadcast(new Msg.Bye(info.Id), null);
                                events.Add(new NetEvent.Left(info.Id));
                                lobbyChanged = true;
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
        }
        peers.RemoveAll(p => !p.Alive);
        if (lobbyChanged && !Racing) SendLobby();
        if (lobbyChanged) events.Add(new NetEvent.Lobby(Players(), Map, Laps));
        return events;
    }

    public override void Send(Msg m) => Broadcast(m, null);

    public override void Close()
    {
        foreach (var p in peers) p.Pipe.Close();
        peers.Clear();
        listener.Stop();
    }
}

public sealed class Client : Net
{
    public byte? Id;
    readonly Pipe pipe;
    bool closed;

    Client(Pipe pipe) => this.pipe = pipe;

    /// <summary>Connects to addr ("192.168.1.20" or "host:port") and says hello; throws a message on failure.</summary>
    public static Client Connect(string addr, string name, int car, int color)
    {
        string withPort = addr.Contains(':') ? addr : $"{addr}:{Port}";
        if (!Uri.TryCreate($"ws://{withPort}/", UriKind.Absolute, out var uri))
            throw new InvalidOperationException("adresse invalide");
        var ws = new ClientWebSocket();
        ws.Options.KeepAliveInterval = TimeSpan.FromSeconds(10);
        try
        {
            using var cts = new CancellationTokenSource(TimeSpan.FromSeconds(3));
            ws.ConnectAsync(uri, cts.Token).GetAwaiter().GetResult();
        }
        catch (Exception e)
        {
            ws.Dispose();
            throw new InvalidOperationException($"connexion impossible : {e.Message}");
        }
        var c = new Client(new Pipe(ws));
        c.pipe.Send(new Msg.Hello(name, car, color, Version).Encode());
        return c;
    }

    public override byte? MyId => Id;

    public override List<NetEvent> Poll()
    {
        var events = new List<NetEvent>();
        while (pipe.Inbox.TryDequeue(out var msg))
        {
            switch (msg)
            {
                case null:
                    if (!closed)
                    {
                        closed = true;
                        events.Add(new NetEvent.Disconnected("l'hôte a fermé la partie"));
                    }
                    return events;
                case Msg.Welcome w:
                    Id = w.Id;
                    events.Add(new NetEvent.Joined(w.Id));
                    break;
                case Msg.Reject r:
                    closed = true;
                    events.Add(new NetEvent.Rejected(r.Reason));
                    break;
                case Msg.Lobby l: events.Add(new NetEvent.Lobby(l.Players, l.Map, l.Laps)); break;
                case Msg.Start s: events.Add(new NetEvent.Start(s.Players, s.Map, s.Laps)); break;
                case Msg.State s: events.Add(new NetEvent.State(s)); break;
                case Msg.Finish f: events.Add(new NetEvent.Finish(f.Id, f.Time)); break;
                case Msg.Bye b: events.Add(new NetEvent.Left(b.Id)); break;
            }
        }
        return events;
    }

    public override void Send(Msg m) => pipe.Send(m.Encode());

    public override void Close() => pipe.Close();
}

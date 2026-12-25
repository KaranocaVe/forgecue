using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using ForgeCue.Core;

namespace ForgeCue.App.Services;

/// <summary>
/// Local ephemeral loopback HTTP/1.1 mock server backing <c>--screenshot-demo</c> mode with
/// realistic multi-source data fed directly into the real <c>forgecue_cabi.dll</c> Rust engine.
/// </summary>
public sealed class DemoMockServer : IDisposable
{
    private readonly TcpListener _listener;
    private readonly CancellationTokenSource _cts = new();
    private readonly Task _loopTask;
    public string BaseUrl { get; }

    public DemoMockServer()
    {
        _listener = new TcpListener(IPAddress.Loopback, 0);
        _listener.Start();
        int port = ((IPEndPoint)_listener.LocalEndpoint).Port;
        BaseUrl = $"http://127.0.0.1:{port}";
        _loopTask = Task.Run(() => ServeLoopAsync(_cts.Token));
    }

    public async Task SeedEngineAsync(ForgeCueClient client)
    {
        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "bitbucket_dc",
            Hostname = $"{BaseUrl}/bbdc",
            Token = "BBDC-demo-forgecue-win11-token",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gitlab",
            Hostname = BaseUrl,
            Token = "glpat-demo-forgecue-win11-token",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gitea",
            Hostname = BaseUrl,
            Token = "0123456789abcdef0123456789abcdef01234567",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "sentry",
            Hostname = BaseUrl,
            Token = "sntrys_demo_forgecue_win11_token",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gotify",
            Hostname = $"{BaseUrl}/gotify",
            Token = "C_gotify_demo_win11_token",
        });

        await client.AddAccountPublicAsync(new AddAccountPublicRequest
        {
            Forge = "feed",
            Hostname = $"{BaseUrl}/feed.atom",
        });

        await client.RefreshAsync(force: true);
    }

    private async Task ServeLoopAsync(CancellationToken ct)
    {
        while (!ct.IsCancellationRequested)
        {
            TcpClient client;
            try
            {
                client = await _listener.AcceptTcpClientAsync(ct).ConfigureAwait(false);
            }
            catch
            {
                break;
            }

            _ = Task.Run(() => HandleClientAsync(client, ct), CancellationToken.None);
        }
    }

    private async Task HandleClientAsync(TcpClient client, CancellationToken ct)
    {
        using (client)
        {
            try
            {
                using NetworkStream stream = client.GetStream();
                using var reader = new StreamReader(stream, Encoding.ASCII, false, 4096, leaveOpen: true);

                string? requestLine = await reader.ReadLineAsync(ct).ConfigureAwait(false);
                if (string.IsNullOrWhiteSpace(requestLine)) return;

                string[] parts = requestLine.Split(' ');
                if (parts.Length < 2) return;

                string method = parts[0].ToUpperInvariant();
                string rawTarget = parts[1];
                int qIdx = rawTarget.IndexOf('?');
                string path = qIdx >= 0 ? rawTarget[..qIdx] : rawTarget;

                int contentLength = 0;
                string? line;
                while (!string.IsNullOrEmpty(line = await reader.ReadLineAsync(ct).ConfigureAwait(false)))
                {
                    if (line.StartsWith("Content-Length:", StringComparison.OrdinalIgnoreCase) &&
                        int.TryParse(line["Content-Length:".Length..].Trim(), out int len))
                    {
                        contentLength = len;
                    }
                }

                if (contentLength > 0)
                {
                    char[] buf = new char[contentLength];
                    int read = 0;
                    while (read < contentLength)
                    {
                        int n = await reader.ReadAsync(buf.AsMemory(read, contentLength - read), ct).ConfigureAwait(false);
                        if (n <= 0) break;
                        read += n;
                    }
                }

                (int statusCode, string contentType, string body) = Route(method, path);
                byte[] bodyBytes = Encoding.UTF8.GetBytes(body);
                string reason = statusCode == 404 ? "Not Found" : "OK";
                string extraHeaders = path.StartsWith("/bbdc/", StringComparison.Ordinal)
                    ? "X-AUSERNAME: karano\r\nX-AUSERID: 401\r\n"
                    : string.Empty;
                string header =
                    $"HTTP/1.1 {statusCode} {reason}\r\n" +
                    $"Content-Type: {contentType}\r\n" +
                    $"Content-Length: {bodyBytes.Length}\r\n" +
                    extraHeaders +
                    "Connection: close\r\n\r\n";

                await stream.WriteAsync(Encoding.ASCII.GetBytes(header), ct).ConfigureAwait(false);
                if (bodyBytes.Length > 0)
                {
                    await stream.WriteAsync(bodyBytes, ct).ConfigureAwait(false);
                }
                await stream.FlushAsync(ct).ConfigureAwait(false);
            }
            catch
            {
                // Ignore client disconnect during teardown.
            }
        }
    }

    private (int Status, string ContentType, string Body) Route(string method, string path)
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;

        // ---- Bitbucket Data Center (/bbdc/rest/api/1.0/...) ----
        if (method == "GET" && path == "/bbdc/rest/api/1.0/application-properties")
        {
            return (200, "application/json; charset=utf-8", """{"version":"9.4.1"}""");
        }
        if (method == "GET" && path == "/bbdc/rest/api/1.0/users")
        {
            return (200, "application/json; charset=utf-8",
                """{"values":[{"id":401,"name":"karano","slug":"karano","displayName":"Karano Chen"}],"isLastPage":true}""");
        }
        if (method == "GET" && path == "/bbdc/rest/api/1.0/inbox/pull-requests")
        {
            var payload = new
            {
                values = new object[]
                {
                    new
                    {
                        id = 742,
                        title = "Adopt Fluent 2 Mica Base and DesktopAcrylic flyout chrome",
                        description = "Wires WinAppSDK 1.8 native TitleBar, NavigationView InfoBadges, CommunityToolkit SettingsCards, and panic-free C99 ABI callbacks.",
                        state = "OPEN",
                        createdDate = now.AddHours(-3).ToUnixTimeMilliseconds(),
                        updatedDate = now.AddMinutes(-2).ToUnixTimeMilliseconds(),
                        toRef = new
                        {
                            repository = new
                            {
                                slug = "forgecue-windows",
                                project = new { key = "FORGE" },
                                links = new
                                {
                                    self = new[]
                                    {
                                        new { href = "https://bitbucket.example.com/projects/FORGE/repos/forgecue-windows" }
                                    },
                                },
                            },
                        },
                        author = new
                        {
                            user = new { name = "elena", slug = "elena", displayName = "Elena Vance" },
                        },
                        reviewers = new object[]
                        {
                            new { user = new { name = "marcus", slug = "marcus", displayName = "Marcus Chen" }, status = "APPROVED", approved = true },
                            new { user = new { name = "linnea", slug = "linnea", displayName = "Linnea Holm" }, status = "NEEDS_WORK", approved = false },
                            new { user = new { name = "alex", slug = "alex", displayName = "Alex Park" }, status = "UNAPPROVED", approved = false },
                        },
                        links = new
                        {
                            self = new[]
                            {
                                new { href = "https://bitbucket.example.com/projects/FORGE/repos/forgecue-windows/pull-requests/742" }
                            },
                        },
                    },
                },
                isLastPage = true,
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(payload));
        }

        // ---- GitLab API v4 ----
        if (method == "GET" && path == "/api/v4/user")
        {
            return (200, "application/json; charset=utf-8",
                """{"id":101,"username":"karano","name":"Karano Chen"}""");
        }
        if (method == "GET" && path == "/api/v4/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"17.7.0"}""");
        }
        if (method == "GET" && path == "/api/v4/personal_access_tokens/self")
        {
            return (200, "application/json; charset=utf-8", """{"scopes":["api","read_user"]}""");
        }
        if (method == "GET" && path == "/api/v4/todos")
        {
            var todos = new object[]
            {
                new
                {
                    id = 1001,
                    state = "pending",
                    action_name = "review_requested",
                    target_type = "MergeRequest",
                    target_url = "https://gitlab.com/forgecue/forgecue-core/-/merge_requests/184",
                    body = "Implements zero-copy C99 ABI callback trampolines, Mica Base window chrome, and deterministic ARM64 build verification for Windows 11.",
                    updated_at = now.AddMinutes(-4).ToString("O"),
                    author = new { username = "elena", name = "Elena Vance" },
                    project = new { path = "forgecue-core", path_with_namespace = "forgecue/forgecue-core" },
                    target = new
                    {
                        iid = 184,
                        title = "feat(windows): Native WinUI 3 Fluent 2 shell & C-ABI bridge",
                        state = "opened",
                        draft = false,
                        user_notes_count = 7,
                    },
                },
                new
                {
                    id = 1002,
                    state = "pending",
                    action_name = "mentioned",
                    target_type = "MergeRequest",
                    target_url = "https://gitlab.com/forgecue/forgecue-core/-/merge_requests/179",
                    body = "@karano Can we confirm ETag 304 caching preserves local watermarks across sleep/wake transitions?",
                    updated_at = now.AddMinutes(-19).ToString("O"),
                    author = new { username = "marcus", name = "Marcus Reed" },
                    project = new { path = "forgecue-core", path_with_namespace = "forgecue/forgecue-core" },
                    target = new
                    {
                        iid = 179,
                        title = "fix(sync): Preserve conditional ETag headers after wake recovery",
                        state = "opened",
                        draft = false,
                        user_notes_count = 4,
                    },
                },
                new
                {
                    id = 1003,
                    state = "pending",
                    action_name = "build_failed",
                    target_type = "MergeRequest",
                    target_url = "https://gitlab.com/forgecue/windows-packaging/-/merge_requests/38",
                    body = "Pipeline #8912 failed during WinAppSDK self-contained ARM64 packaging smoke step.",
                    updated_at = now.AddMinutes(-42).ToString("O"),
                    author = new { username = "ci-bot", name = "Release Pipeline" },
                    project = new { path = "windows-packaging", path_with_namespace = "forgecue/windows-packaging" },
                    target = new
                    {
                        iid = 38,
                        title = "chore(ci): Publish win-arm64 and win-x64 self-contained artifacts",
                        state = "opened",
                        draft = true,
                        user_notes_count = 2,
                    },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(todos));
        }
        if (method == "POST" && path.StartsWith("/api/v4/todos/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", """{"state":"done"}""");
        }

        // ---- Forgejo / Gitea API v1 ----
        if (method == "GET" && path == "/api/v1/user")
        {
            return (200, "application/json; charset=utf-8",
                """{"id":202,"login":"karano","full_name":"Karano Chen"}""");
        }
        if (method == "GET" && path == "/api/v1/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"10.0.1-forgejo"}""");
        }
        if (method == "GET" && path == "/api/v1/notifications")
        {
            var items = new object[]
            {
                new
                {
                    id = 2001,
                    unread = true,
                    updated_at = now.AddMinutes(-12).ToString("O"),
                    subject = new
                    {
                        title = "Upgrade SQLite WAL checkpoint tuning for high-frequency feeds",
                        type = "Pull",
                        html_url = "https://codeberg.org/forgecue/storage-engine/pulls/64",
                        state = "open",
                    },
                    repository = new
                    {
                        name = "storage-engine",
                        full_name = "forgecue/storage-engine",
                        html_url = "https://codeberg.org/forgecue/storage-engine",
                        owner = new { login = "forgecue" },
                    },
                },
                new
                {
                    id = 2002,
                    unread = true,
                    updated_at = now.AddHours(-2).ToString("O"),
                    subject = new
                    {
                        title = "Track per-account delivery policy override in snapshot diff",
                        type = "Issue",
                        html_url = "https://codeberg.org/forgecue/storage-engine/issues/59",
                        state = "open",
                    },
                    repository = new
                    {
                        name = "storage-engine",
                        full_name = "forgecue/storage-engine",
                        html_url = "https://codeberg.org/forgecue/storage-engine",
                        owner = new { login = "forgecue" },
                    },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(items));
        }
        if (method == "PATCH" && path.StartsWith("/api/v1/notifications/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", "{}");
        }

        // ---- Sentry API v0 ----
        if (method == "GET" && (path == "/api/0/users/me/" || path == "/api/0/users/me"))
        {
            return (200, "application/json; charset=utf-8",
                """{"id":"303","username":"karano","name":"Karano Chen","email":"karano@forgecue.dev"}""");
        }
        if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations"))
        {
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new[]
            {
                new { slug = "forgecue-cloud", links = new { regionUrl = BaseUrl } }
            }));
        }
        if (method == "GET" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues", StringComparison.Ordinal))
        {
            var issues = new object[]
            {
                new
                {
                    id = "5501",
                    shortId = "SYNC-218",
                    title = "RateLimitExceeded: GitHub GraphQL secondary burst limit on eu-west worker",
                    culprit = "crates/forgecue-adapters/src/github/graphql.rs",
                    permalink = "https://sentry.io/organizations/forgecue-cloud/issues/5501/",
                    level = "error",
                    status = "unresolved",
                    count = "247",
                    userCount = 31,
                    lastSeen = now.AddMinutes(-8).ToString("O"),
                    firstSeen = now.AddHours(-5).ToString("O"),
                    project = new { slug = "sync-worker" },
                },
                new
                {
                    id = "5502",
                    shortId = "RELAY-094",
                    title = "TlsHandshakeTimeout: Self-hosted enterprise root CA verification retry",
                    culprit = "crates/forgecue-adapters/src/http.rs",
                    permalink = "https://sentry.io/organizations/forgecue-cloud/issues/5502/",
                    level = "warning",
                    status = "unresolved",
                    count = "18",
                    userCount = 4,
                    lastSeen = now.AddMinutes(-53).ToString("O"),
                    firstSeen = now.AddHours(-9).ToString("O"),
                    project = new { slug = "sync-worker" },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(issues));
        }
        if (method == "PUT" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", """{"status":"resolved"}""");
        }

        // ---- Gotify Push Relay ----
        if (method == "GET" && path == "/gotify/current/user")
        {
            return (200, "application/json; charset=utf-8", """{"id":404,"name":"ops-relay"}""");
        }
        if (method == "GET" && path == "/gotify/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"2.6.0"}""");
        }
        if (method == "GET" && path == "/gotify/application")
        {
            return (200, "application/json; charset=utf-8",
                """[{"id":1,"name":"Release Pipeline"},{"id":2,"name":"Production Cluster"}]""");
        }
        if (method == "GET" && path == "/gotify/message")
        {
            var payload = new
            {
                messages = new object[]
                {
                    new
                    {
                        id = 701,
                        appid = 1,
                        title = "Windows 11 ARM64 & x64 builds verified",
                        message = "ForgeCue-win-arm64.zip and ForgeCue-win-x64.zip passed all C-ABI and WinUI packaging checks.",
                        priority = 8,
                        date = now.AddMinutes(-15).ToString("O"),
                    },
                    new
                    {
                        id = 702,
                        appid = 2,
                        title = "EU-Central edge latency returned to nominal (14ms)",
                        message = "Auto-remediation cleared queue backlog across 3 worker nodes.",
                        priority = 4,
                        date = now.AddHours(-3).ToString("O"),
                    },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(payload));
        }
        if (method == "DELETE" && path.StartsWith("/gotify/message/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", "{}");
        }

        // ---- Public Atom Feed ----
        if (method == "GET" && path == "/feed.atom")
        {
            string updated1 = now.AddMinutes(-28).ToString("O");
            string updated2 = now.AddHours(-6).ToString("O");
            string xml = $"""
                <?xml version="1.0" encoding="utf-8"?>
                <feed xmlns="http://www.w3.org/2005/Atom">
                  <title>ForgeCue Releases</title>
                  <id>urn:forgecue:releases</id>
                  <updated>{updated1}</updated>
                  <entry>
                    <title>ForgeCue v0.6.0 — Native Windows 11 Fluent 2 &amp; Linux Frontends</title>
                    <id>urn:forgecue:release:0.6.0</id>
                    <link href="https://github.com/forgecue/forgecue/releases/tag/v0.6.0" />
                    <updated>{updated1}</updated>
                    <summary>Ships native WinUI 3 (Mica + DesktopAcrylic), GNOME Libadwaita, and KDE Plasma 6 Kirigami frontends sharing the same Rust Core engine.</summary>
                    <category term="release" />
                    <category term="windows" />
                  </entry>
                  <entry>
                    <title>Rust Core 0.6.0 C99 ABI Contract Published</title>
                    <id>urn:forgecue:release:0.6.0-cabi</id>
                    <link href="https://github.com/forgecue/forgecue/releases/tag/v0.6.0-cabi" />
                    <updated>{updated2}</updated>
                    <summary>Panic-free C99 ABI with FIFO event delivery, coalescing sync progress, and capability-driven done semantics.</summary>
                    <category term="sdk" />
                  </entry>
                </feed>
                """;
            return (200, "application/atom+xml; charset=utf-8", xml);
        }

        return (404, "application/json; charset=utf-8", """{"message":"not found"}""");
    }

    public void Dispose()
    {
        _cts.Cancel();
        try { _listener.Stop(); } catch { }
        try { _loopTask.Wait(TimeSpan.FromSeconds(2)); } catch { }
        _cts.Dispose();
    }
}

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using ForgeCue.Core;

namespace ForgeCue.App.Services;

/// <summary>
/// Local ephemeral loopback HTTP/1.1 mock server backing <c>--screenshot-demo</c> mode with
/// realistic multi-source data fed directly into the real <c>forgecue_cabi.dll</c> Rust engine,
/// including full GitHub REST + GraphQL (<c>FetchMergedNotifications</c>) hydration via
/// <see cref="CabiEngineConfig.GithubApiBaseOverride"/>.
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
            Forge = "github",
            Hostname = "github.com",
            Token = "ghp_forgecueWin11DemoToken0123456789abcdef",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gitlab",
            Hostname = BaseUrl,
            Token = "glpat-demo-forgecue-win11-token",
        });

        await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "bitbucket_dc",
            Hostname = $"{BaseUrl}/bbdc",
            Token = "BBDC-demo-forgecue-win11-token",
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
                using var reader = new StreamReader(stream, Encoding.UTF8, detectEncodingFromByteOrderMarks: false, bufferSize: 8192, leaveOpen: true);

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

                string requestBody = string.Empty;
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
                    requestBody = new string(buf, 0, read);
                }

                (int statusCode, string contentType, string body, string extraHeaders) = Route(method, path, requestBody);
                byte[] bodyBytes = Encoding.UTF8.GetBytes(body);
                string reason = statusCode switch
                {
                    204 => "No Content",
                    404 => "Not Found",
                    _ => "OK",
                };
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

    private (int Status, string ContentType, string Body, string ExtraHeaders) Route(
        string method,
        string path,
        string requestBody)
    {
        DateTimeOffset now = DateTimeOffset.UtcNow;

        // ---- GitHub REST + GraphQL API (via CabiEngineConfig.GithubApiBaseOverride) ----
        if (method == "GET" && path == "/user")
        {
            return (
                200,
                "application/json; charset=utf-8",
                """{"id":777,"login":"karano","name":"Karano Chen"}""",
                "X-OAuth-Scopes: notifications, read:user, repo\r\n");
        }
        if (method == "GET" && path == "/notifications")
        {
            var items = new object[]
            {
                new
                {
                    id = "gh-1186",
                    unread = true,
                    updated_at = now.AddMinutes(-2).ToString("O"),
                    reason = "review_requested",
                    subject = new
                    {
                        title = "Adopt Fluent 2 Mica Base, hierarchical navigation & Outlook reading pane",
                        type = "PullRequest",
                        url = $"{BaseUrl}/repos/forgecue/forgecue-windows/pulls/1186",
                        latest_comment_url = $"{BaseUrl}/repos/forgecue/forgecue-windows/issues/comments/9910",
                    },
                    repository = new
                    {
                        name = "forgecue-windows",
                        full_name = "forgecue/forgecue-windows",
                        html_url = "https://github.com/forgecue/forgecue-windows",
                        owner = new { login = "forgecue", type = "Organization" },
                    },
                },
                new
                {
                    id = "gh-1140",
                    unread = true,
                    updated_at = now.AddMinutes(-14).ToString("O"),
                    reason = "assign",
                    subject = new
                    {
                        title = "Support DesktopAcrylic tray flyout anchoring on multi-DPI Windows 11 taskbars",
                        type = "Issue",
                        url = $"{BaseUrl}/repos/forgecue/forgecue-windows/issues/1140",
                        latest_comment_url = $"{BaseUrl}/repos/forgecue/forgecue-windows/issues/comments/9912",
                    },
                    repository = new
                    {
                        name = "forgecue-windows",
                        full_name = "forgecue/forgecue-windows",
                        html_url = "https://github.com/forgecue/forgecue-windows",
                        owner = new { login = "forgecue", type = "Organization" },
                    },
                },
                new
                {
                    id = "gh-1179",
                    unread = true,
                    updated_at = now.AddMinutes(-48).ToString("O"),
                    reason = "mention",
                    subject = new
                    {
                        title = "refactor(cabi): Panic-free C99 callback trampolines & FIFO event delivery",
                        type = "PullRequest",
                        url = $"{BaseUrl}/repos/forgecue/forgecue-windows/pulls/1179",
                        latest_comment_url = $"{BaseUrl}/repos/forgecue/forgecue-windows/issues/comments/9915",
                    },
                    repository = new
                    {
                        name = "forgecue-windows",
                        full_name = "forgecue/forgecue-windows",
                        html_url = "https://github.com/forgecue/forgecue-windows",
                        owner = new { login = "forgecue", type = "Organization" },
                    },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(items), string.Empty);
        }
        if (method == "POST" && path == "/graphql")
        {
            return (200, "application/json; charset=utf-8", BuildGitHubGraphQlResponse(requestBody, now), string.Empty);
        }
        if ((method == "PATCH" || method == "DELETE" || method == "PUT") &&
            path.StartsWith("/notifications/threads/", StringComparison.Ordinal))
        {
            return (204, "application/json; charset=utf-8", string.Empty, string.Empty);
        }

        // ---- Bitbucket Data Center (/bbdc/rest/api/1.0/...) ----
        if (method == "GET" && path == "/bbdc/rest/api/1.0/application-properties")
        {
            return (200, "application/json; charset=utf-8", """{"version":"9.4.1"}""", "X-AUSERNAME: karano\r\nX-AUSERID: 401\r\n");
        }
        if (method == "GET" && path == "/bbdc/rest/api/1.0/users")
        {
            return (200, "application/json; charset=utf-8",
                """{"values":[{"id":401,"name":"karano","slug":"karano","displayName":"Karano Chen"}],"isLastPage":true}""",
                "X-AUSERNAME: karano\r\nX-AUSERID: 401\r\n");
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
                        title = "Harden enterprise root CA verification for internal mirrors",
                        description = "Ensures custom corporate certificates are loaded cleanly on Windows Schannel and Linux rustls.",
                        state = "OPEN",
                        createdDate = now.AddHours(-3).ToUnixTimeMilliseconds(),
                        updatedDate = now.AddMinutes(-24).ToUnixTimeMilliseconds(),
                        toRef = new
                        {
                            repository = new
                            {
                                slug = "enterprise-sync",
                                project = new { key = "FORGE" },
                                links = new
                                {
                                    self = new[]
                                    {
                                        new { href = "https://bitbucket.example.com/projects/FORGE/repos/enterprise-sync" }
                                    },
                                },
                            },
                        },
                        author = new
                        {
                            user = new { name = "marcus", slug = "marcus", displayName = "Marcus Chen" },
                        },
                        reviewers = new object[]
                        {
                            new { user = new { name = "elena", slug = "elena", displayName = "Elena Vance" }, status = "APPROVED", approved = true },
                            new { user = new { name = "linnea", slug = "linnea", displayName = "Linnea Holm" }, status = "UNAPPROVED", approved = false },
                        },
                        links = new
                        {
                            self = new[]
                            {
                                new { href = "https://bitbucket.example.com/projects/FORGE/repos/enterprise-sync/pull-requests/742" }
                            },
                        },
                    },
                },
                isLastPage = true,
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(payload), "X-AUSERNAME: karano\r\nX-AUSERID: 401\r\n");
        }

        // ---- GitLab API v4 ----
        if (method == "GET" && path == "/api/v4/user")
        {
            return (200, "application/json; charset=utf-8",
                """{"id":101,"username":"karano","name":"Karano Chen"}""", string.Empty);
        }
        if (method == "GET" && path == "/api/v4/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"17.7.0"}""", string.Empty);
        }
        if (method == "GET" && path == "/api/v4/personal_access_tokens/self")
        {
            return (200, "application/json; charset=utf-8", """{"scopes":["api","read_user"]}""", string.Empty);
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
                    updated_at = now.AddMinutes(-5).ToString("O"),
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
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(todos), string.Empty);
        }
        if (method == "POST" && path.StartsWith("/api/v4/todos/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", """{"state":"done"}""", string.Empty);
        }

        // ---- Sentry API v0 ----
        if (method == "GET" && (path == "/api/0/users/me/" || path == "/api/0/users/me"))
        {
            return (200, "application/json; charset=utf-8",
                """{"id":"303","username":"karano","name":"Karano Chen","email":"karano@forgecue.dev"}""", string.Empty);
        }
        if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations"))
        {
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new[]
            {
                new { slug = "forgecue-cloud", links = new { regionUrl = BaseUrl } }
            }), string.Empty);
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
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(issues), string.Empty);
        }
        if (method == "PUT" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", """{"status":"resolved"}""", string.Empty);
        }

        // ---- Gotify Push Relay ----
        if (method == "GET" && path == "/gotify/current/user")
        {
            return (200, "application/json; charset=utf-8", """{"id":404,"name":"ops-relay"}""", string.Empty);
        }
        if (method == "GET" && path == "/gotify/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"2.6.0"}""", string.Empty);
        }
        if (method == "GET" && path == "/gotify/application")
        {
            return (200, "application/json; charset=utf-8",
                """[{"id":1,"name":"Release Pipeline"},{"id":2,"name":"Production Cluster"}]""", string.Empty);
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
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(payload), string.Empty);
        }
        if (method == "DELETE" && path.StartsWith("/gotify/message/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", "{}", string.Empty);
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
            return (200, "application/atom+xml; charset=utf-8", xml, string.Empty);
        }

        return (404, "application/json; charset=utf-8", """{"message":"not found"}""", string.Empty);
    }

    private static string BuildGitHubGraphQlResponse(string requestBody, DateTimeOffset now)
    {
        var data = new Dictionary<string, object>();
        try
        {
            using JsonDocument doc = JsonDocument.Parse(requestBody);
            if (doc.RootElement.TryGetProperty("variables", out JsonElement vars) &&
                vars.ValueKind == JsonValueKind.Object)
            {
                for (int idx = 0; idx < 20; idx++)
                {
                    if (!vars.TryGetProperty($"number{idx}", out JsonElement numEl) ||
                        !numEl.TryGetInt64(out long number))
                    {
                        break;
                    }

                    string alias = $"node{idx}";
                    if (number == 1186)
                    {
                        data[alias] = new { pullRequest = CreatePr1186Fragment(now) };
                    }
                    else if (number == 1140)
                    {
                        data[alias] = new { issue = CreateIssue1140Fragment(now) };
                    }
                    else if (number == 1179)
                    {
                        data[alias] = new { pullRequest = CreateMergedPr1179Fragment(now) };
                    }
                }
            }
        }
        catch
        {
            data["node0"] = new { pullRequest = CreatePr1186Fragment(now) };
        }

        return JsonSerializer.Serialize(new { data });
    }

    private static object CreatePr1186Fragment(DateTimeOffset now)
    {
        var reactionGroups = new object[]
        {
            new { content = "ROCKET", reactors = new { totalCount = 3 } },
            new { content = "THUMBS_UP", reactors = new { totalCount = 2 } },
            new { content = "EYES", reactors = new { totalCount = 1 } },
        };

        return new
        {
            __typename = "PullRequest",
            number = 1186,
            title = "Adopt Fluent 2 Mica Base, hierarchical navigation & Outlook reading pane",
            url = "https://github.com/forgecue/forgecue-windows/pull/1186",
            state = "OPEN",
            merged = false,
            isDraft = false,
            isInMergeQueue = false,
            reviewDecision = "CHANGES_REQUESTED",
            milestone = new { state = "OPEN", title = "v0.6.0 Windows 11 Craft" },
            author = new { login = "elena", name = "Elena Vance", htmlUrl = "https://github.com/elena", type = "User" },
            comments = new
            {
                totalCount = 7,
                nodes = new object[]
                {
                    new
                    {
                        updatedAt = now.AddMinutes(-2).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1186#issuecomment-9910",
                        author = new { login = "elena", name = "Elena Vance", htmlUrl = "https://github.com/elena", type = "User" },
                        reactions = new { totalCount = 6 },
                        reactionGroups,
                    },
                },
            },
            reviewRequests = new
            {
                nodes = new object[]
                {
                    new { requestedReviewer = new { __typename = "User", login = "karano" } },
                },
            },
            reviews = new
            {
                totalCount = 3,
                nodes = new object[]
                {
                    new
                    {
                        state = "APPROVED",
                        submittedAt = now.AddMinutes(-18).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-1",
                        author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" },
                    },
                    new
                    {
                        state = "CHANGES_REQUESTED",
                        submittedAt = now.AddMinutes(-11).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-2",
                        author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" },
                    },
                    new
                    {
                        state = "PENDING",
                        submittedAt = now.AddMinutes(-7).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-3",
                        author = new { login = "alex", name = "Alex Park", htmlUrl = "https://github.com/alex", type = "User" },
                    },
                },
            },
            reviewThreads = new
            {
                nodes = new object[]
                {
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                    new { isResolved = false, comments = new { nodes = new[] { new { author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" } } } } },
                },
            },
            labels = new
            {
                totalCount = 4,
                nodes = new object[]
                {
                    new { name = "fluent-2", color = "0078D4" },
                    new { name = "winui-3", color = "6B4FBB" },
                    new { name = "accessibility", color = "107C10" },
                    new { name = "needs-ci-fix", color = "D13438" },
                },
            },
            closingIssuesReferences = new
            {
                nodes = new object[]
                {
                    new { number = 1140, url = "https://github.com/forgecue/forgecue-windows/issues/1140" },
                },
            },
            reactions = new { totalCount = 6 },
            reactionGroups,
            statusCheckRollup = new
            {
                state = "FAILURE",
                contexts = new
                {
                    checkRunCountsByState = new object[]
                    {
                        new { state = "SUCCESS", count = 11 },
                        new { state = "FAILURE", count = 1 },
                    },
                    statusContextCountsByState = Array.Empty<object>(),
                },
            },
        };
    }

    private static object CreateIssue1140Fragment(DateTimeOffset now)
    {
        var reactionGroups = new object[]
        {
            new { content = "THUMBS_UP", reactors = new { totalCount = 4 } },
        };

        return new
        {
            __typename = "Issue",
            number = 1140,
            title = "Support DesktopAcrylic tray flyout anchoring on multi-DPI Windows 11 taskbars",
            url = "https://github.com/forgecue/forgecue-windows/issues/1140",
            state = "OPEN",
            milestone = new { state = "OPEN", title = "v0.6.0 Windows 11 Craft" },
            author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" },
            comments = new
            {
                totalCount = 4,
                nodes = new object[]
                {
                    new
                    {
                        url = "https://github.com/forgecue/forgecue-windows/issues/1140#issuecomment-9912",
                        author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" },
                        reactions = new { totalCount = 4 },
                        reactionGroups,
                    },
                },
            },
            labels = new
            {
                totalCount = 2,
                nodes = new object[]
                {
                    new { name = "winui-3", color = "6B4FBB" },
                    new { name = "high-dpi", color = "0078D4" },
                },
            },
            issueType = new { name = "Feature", color = "BLUE" },
            status = new
            {
                name = "In Progress",
                category = new { key = "started", state = "OPEN" },
            },
            subIssuesSummary = new { total = 5, completed = 3, percentCompleted = 60 },
            issueFieldValues = new
            {
                nodes = new object[]
                {
                    new
                    {
                        __typename = "IssueFieldSingleSelectValue",
                        name = "P1 — High",
                        color = "ORANGE",
                        field = new { name = "Priority" },
                    },
                    new
                    {
                        __typename = "IssueFieldSingleSelectValue",
                        name = "Tray & Shell",
                        color = "BLUE",
                        field = new { name = "Area" },
                    },
                },
            },
            reactions = new { totalCount = 4 },
            reactionGroups,
        };
    }

    private static object CreateMergedPr1179Fragment(DateTimeOffset now)
    {
        return new
        {
            __typename = "PullRequest",
            number = 1179,
            title = "refactor(cabi): Panic-free C99 callback trampolines & FIFO event delivery",
            url = "https://github.com/forgecue/forgecue-windows/pull/1179",
            state = "MERGED",
            merged = true,
            isDraft = false,
            isInMergeQueue = false,
            milestone = new { state = "OPEN", title = "v0.6.0 Windows 11 Craft" },
            author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" },
            comments = new
            {
                totalCount = 3,
                nodes = new object[]
                {
                    new
                    {
                        updatedAt = now.AddMinutes(-48).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1179#issuecomment-9915",
                        author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" },
                        reactions = new { totalCount = 2 },
                        reactionGroups = new object[]
                        {
                            new { content = "HEART", reactors = new { totalCount = 2 } },
                        },
                    },
                },
            },
            reviewRequests = new { nodes = Array.Empty<object>() },
            reviews = new
            {
                totalCount = 1,
                nodes = new object[]
                {
                    new
                    {
                        state = "APPROVED",
                        submittedAt = now.AddMinutes(-52).ToString("O"),
                        url = "https://github.com/forgecue/forgecue-windows/pull/1179#pullrequestreview-9",
                        author = new { login = "elena", name = "Elena Vance", htmlUrl = "https://github.com/elena", type = "User" },
                    },
                },
            },
            reviewThreads = new { nodes = Array.Empty<object>() },
            labels = new
            {
                totalCount = 2,
                nodes = new object[]
                {
                    new { name = "rust-core", color = "B60205" },
                    new { name = "c-abi", color = "0E8A16" },
                },
            },
            closingIssuesReferences = new { nodes = Array.Empty<object>() },
            reactions = new { totalCount = 2 },
            reactionGroups = new object[]
            {
                new { content = "HEART", reactors = new { totalCount = 2 } },
            },
            statusCheckRollup = new
            {
                state = "SUCCESS",
                contexts = new
                {
                    checkRunCountsByState = new object[]
                    {
                        new { state = "SUCCESS", count = 12 },
                    },
                    statusContextCountsByState = Array.Empty<object>(),
                },
            },
        };
    }

    public void Dispose()
    {
        _cts.Cancel();
        try { _listener.Stop(); } catch { }
        try { _loopTask.Wait(TimeSpan.FromSeconds(2)); } catch { }
        _cts.Dispose();
    }
}

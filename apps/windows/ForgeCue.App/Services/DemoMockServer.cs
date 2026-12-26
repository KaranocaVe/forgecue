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
            Token = "sntrys_demo-forgecue-win11-token",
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
                """{"id":777,"login":"alice","name":"Alice Vance"}""",
                "X-OAuth-Scopes: notifications, read:user, repo\r\n");
        }
        if (method == "GET" && path == "/notifications")
        {
            var items = new object[]
            {
                new
                {
                    id = "gh-1337",
                    unread = true,
                    updated_at = now.AddMinutes(-2).ToString("O"),
                    reason = "review_requested",
                    subject = new
                    {
                        title = "fix: silence the borrow checker by cloning the entire universe",
                        type = "PullRequest",
                        url = $"{BaseUrl}/repos/compiler-club/borrow-therapy/pulls/1337",
                        latest_comment_url = $"{BaseUrl}/repos/compiler-club/borrow-therapy/issues/comments/9910",
                    },
                    repository = new
                    {
                        name = "borrow-therapy",
                        full_name = "compiler-club/borrow-therapy",
                        html_url = "https://github.com/compiler-club/borrow-therapy",
                        owner = new { login = "compiler-club", type = "Organization" },
                    },
                },
                new
                {
                    id = "gh-1",
                    unread = true,
                    updated_at = now.AddMinutes(-14).ToString("O"),
                    reason = "assign",
                    subject = new
                    {
                        title = "Help: been stuck inside Vim since 2019, please send rescue",
                        type = "Issue",
                        url = $"{BaseUrl}/repos/dotfiles/vim-escape/issues/1",
                        latest_comment_url = $"{BaseUrl}/repos/dotfiles/vim-escape/issues/comments/9912",
                    },
                    repository = new
                    {
                        name = "vim-escape",
                        full_name = "dotfiles/vim-escape",
                        html_url = "https://github.com/dotfiles/vim-escape",
                        owner = new { login = "dotfiles", type = "Organization" },
                    },
                },
                new
                {
                    id = "gh-2026",
                    unread = true,
                    updated_at = now.AddMinutes(-48).ToString("O"),
                    reason = "mention",
                    subject = new
                    {
                        title = "refactor: replace 40,000 lines of prompt engineering with an if-statement",
                        type = "PullRequest",
                        url = $"{BaseUrl}/repos/ai-hype/agi-wrapper/pulls/2026",
                        latest_comment_url = $"{BaseUrl}/repos/ai-hype/agi-wrapper/issues/comments/9915",
                    },
                    repository = new
                    {
                        name = "agi-wrapper",
                        full_name = "ai-hype/agi-wrapper",
                        html_url = "https://github.com/ai-hype/agi-wrapper",
                        owner = new { login = "ai-hype", type = "Organization" },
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
            return (200, "application/json; charset=utf-8", """{"version":"9.4.1"}""", "X-AUSERNAME: alice\r\nX-AUSERID: 401\r\n");
        }
        if (method == "GET" && path == "/bbdc/rest/api/1.0/users")
        {
            return (200, "application/json; charset=utf-8",
                """{"values":[{"id":401,"name":"alice","slug":"alice","displayName":"Alice Vance"}],"isLastPage":true}""",
                "X-AUSERNAME: alice\r\nX-AUSERID: 401\r\n");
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
                        title = "fix: stop Frankfurt microservice from only working on Tuesdays",
                        description = "Turns out someone hardcoded dayOfWeek == 2 during a 2017 hackathon and left a comment saying 'TODO: remove before prod'.",
                        state = "OPEN",
                        createdDate = now.AddHours(-3).ToUnixTimeMilliseconds(),
                        updatedDate = now.AddMinutes(-24).ToUnixTimeMilliseconds(),
                        toRef = new
                        {
                            repository = new
                            {
                                slug = "legacy-bus",
                                project = new { key = "FORGE" },
                                links = new
                                {
                                    self = new[]
                                    {
                                        new { href = "https://bitbucket.example.com/projects/FORGE/repos/legacy-bus" }
                                    },
                                },
                            },
                        },
                        author = new
                        {
                            user = new { name = "klaus", slug = "klaus", displayName = "Klaus Weber" },
                        },
                        reviewers = new object[]
                        {
                            new { user = new { name = "elena", slug = "elena", displayName = "Elena Vance" }, status = "APPROVED", approved = true },
                            new { user = new { name = "stefan", slug = "stefan", displayName = "Stefan Lindner" }, status = "UNAPPROVED", approved = false },
                        },
                        links = new
                        {
                            self = new[]
                            {
                                new { href = "https://bitbucket.example.com/projects/FORGE/repos/legacy-bus/pull-requests/742" }
                            },
                        },
                    },
                },
                isLastPage = true,
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(payload), "X-AUSERNAME: alice\r\nX-AUSERID: 401\r\n");
        }

        // ---- GitLab API v4 ----
        if (method == "GET" && path == "/api/v4/user")
        {
            return (200, "application/json; charset=utf-8",
                """{"id":101,"username":"alice","name":"Alice Vance"}""", string.Empty);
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
                    target_url = "https://gitlab.com/friday-ops/prod-deploy/-/merge_requests/404",
                    body = "All unit tests pass after I commented out the failing ones. Pizza is already ordered for on-call.",
                    updated_at = now.AddMinutes(-5).ToString("O"),
                    author = new { username = "yolo-dave", name = "Dave Ops" },
                    project = new { path = "prod-deploy", path_with_namespace = "friday-ops/prod-deploy" },
                    target = new
                    {
                        iid = 404,
                        title = "feat: deploy directly to prod at 17:59 on Friday (what could go wrong)",
                        state = "opened",
                        draft = false,
                        user_notes_count = 11,
                    },
                },
                new
                {
                    id = 1002,
                    state = "pending",
                    action_name = "mentioned",
                    target_type = "MergeRequest",
                    target_url = "https://gitlab.com/infra/glue-scripts/-/merge_requests/179",
                    body = "@alice It has been running in a detached tmux session since 2021 without restarting, so technically it counts as battle-tested.",
                    updated_at = now.AddMinutes(-19).ToString("O"),
                    author = new { username = "bash-wizard", name = "Marcus Bash" },
                    project = new { path = "glue-scripts", path_with_namespace = "infra/glue-scripts" },
                    target = new
                    {
                        iid = 179,
                        title = "chore: promote 'temp_fix_v2_FINAL_REAL.sh' to permanent infrastructure",
                        state = "opened",
                        draft = false,
                        user_notes_count = 6,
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
                """{"id":"303","username":"alice","name":"Alice Vance","email":"alice@compiler.club"}""", string.Empty);
        }
        if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations"))
        {
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new[]
            {
                new { slug = "prod-ops", links = new { regionUrl = BaseUrl } }
            }), string.Empty);
        }
        if (method == "GET" && path.StartsWith("/api/0/organizations/prod-ops/issues", StringComparison.Ordinal))
        {
            var issues = new object[]
            {
                new
                {
                    id = "5501",
                    shortId = "BILL-404",
                    title = "NullPointerException: 'undefined' is not a function (again)",
                    culprit = "Triggered 9,842 times since @intern-chad merged \"tiny CSS tweak\".",
                    permalink = "https://sentry.io/organizations/prod-ops/issues/5501/",
                    level = "fatal",
                    status = "unresolved",
                    count = "9842",
                    userCount = 412,
                    lastSeen = now.AddMinutes(-8).ToString("O"),
                    firstSeen = now.AddHours(-2).ToString("O"),
                    project = new { slug = "billing-service" },
                },
            };
            return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(issues), string.Empty);
        }
        if (method == "PUT" && path.StartsWith("/api/0/organizations/prod-ops/issues/", StringComparison.Ordinal))
        {
            return (200, "application/json; charset=utf-8", """{"status":"resolved"}""", string.Empty);
        }

        // ---- Gotify Push Relay ----
        if (method == "GET" && path == "/gotify/current/user")
        {
            return (200, "application/json; charset=utf-8", """{"id":404,"name":"homelab-rack"}""", string.Empty);
        }
        if (method == "GET" && path == "/gotify/version")
        {
            return (200, "application/json; charset=utf-8", """{"version":"2.6.0"}""", string.Empty);
        }
        if (method == "GET" && path == "/gotify/application")
        {
            return (200, "application/json; charset=utf-8",
                """[{"id":1,"name":"Homelab Rack"}]""", string.Empty);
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
                        title = "Living room NAS hit 82°C — free space heater mode activated",
                        message = "Proxmox fans audible from the stairwell. Please remove the cat from the exhaust vent.",
                        priority = 9,
                        date = now.AddMinutes(-12).ToString("O"),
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
            string updated1 = now.AddMinutes(-40).ToString("O");
            string xml = $"""
                <?xml version="1.0" encoding="utf-8"?>
                <feed xmlns="http://www.w3.org/2005/Atom">
                  <title>Dev Dispatch</title>
                  <id>urn:devdispatch:feed</id>
                  <updated>{updated1}</updated>
                  <entry>
                    <title>Announcing Rust 2.0: borrow checker now critiques your variable names</title>
                    <id>urn:devdispatch:rust-2-variable-names</id>
                    <link href="https://devdispatch.example.dev/posts/rust-2-variable-names" />
                    <updated>{updated1}</updated>
                    <summary>Variables named 'tmp2' or 'data_final_v3' are now hard compiler errors.</summary>
                    <category term="rust" />
                    <category term="compiler-therapy" />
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
                    if (number == 1337)
                    {
                        data[alias] = new { pullRequest = CreatePr1337Fragment(now) };
                    }
                    else if (number == 1)
                    {
                        data[alias] = new { issue = CreateIssue1Fragment(now) };
                    }
                    else if (number == 2026)
                    {
                        data[alias] = new { pullRequest = CreatePr2026Fragment(now) };
                    }
                }
            }
        }
        catch
        {
            data["node0"] = new { pullRequest = CreatePr1337Fragment(now) };
        }

        return JsonSerializer.Serialize(new { data });
    }

    private static object CreatePr1337Fragment(DateTimeOffset now)
    {
        var reactionGroups = new object[]
        {
            new { content = "THUMBS_UP", reactors = new { totalCount = 18 } },
            new { content = "ROCKET", reactors = new { totalCount = 7 } },
            new { content = "HEART", reactors = new { totalCount = 4 } },
        };

        return new
        {
            __typename = "PullRequest",
            number = 1337,
            title = "fix: silence the borrow checker by cloning the entire universe",
            url = "https://github.com/compiler-club/borrow-therapy/pull/1337",
            state = "OPEN",
            merged = false,
            isDraft = false,
            isInMergeQueue = false,
            reviewDecision = "CHANGES_REQUESTED",
            milestone = new { state = "OPEN", title = "v1.0 Before Heat Death" },
            author = new { login = "ferris-wheel", name = "Ferris Vance", htmlUrl = "https://github.com/ferris-wheel", type = "User" },
            comments = new
            {
                totalCount = 14,
                nodes = new object[]
                {
                    new
                    {
                        updatedAt = now.AddMinutes(-2).ToString("O"),
                        url = "https://github.com/compiler-club/borrow-therapy/pull/1337#issuecomment-9910",
                        body = "RAM usage grew by 14 GB, but it compiles on the first try and my therapist says I am making real progress.",
                        author = new { login = "ferris-wheel", name = "Ferris Vance", htmlUrl = "https://github.com/ferris-wheel", type = "User" },
                        reactions = new { totalCount = 29 },
                        reactionGroups,
                    },
                },
            },
            reviewRequests = new
            {
                nodes = new object[]
                {
                    new { requestedReviewer = new { __typename = "User", login = "alice" } },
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
                        url = "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-1",
                        author = new { login = "clippy-enjoyer", name = "Clippy Enjoyer", htmlUrl = "https://github.com/clippy-enjoyer", type = "User" },
                    },
                    new
                    {
                        state = "CHANGES_REQUESTED",
                        submittedAt = now.AddMinutes(-11).ToString("O"),
                        url = "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-2",
                        author = new { login = "linus-jr", name = "Linus Jr", htmlUrl = "https://github.com/linus-jr", type = "User" },
                    },
                    new
                    {
                        state = "PENDING",
                        submittedAt = now.AddMinutes(-7).ToString("O"),
                        url = "https://github.com/compiler-club/borrow-therapy/pull/1337#pullrequestreview-3",
                        author = new { login = "senior-oncall", name = "Senior Oncall", htmlUrl = "https://github.com/senior-oncall", type = "User" },
                    },
                },
            },
            reviewThreads = new
            {
                nodes = new object[]
                {
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "clippy-enjoyer", name = "Clippy Enjoyer", htmlUrl = "https://github.com/clippy-enjoyer", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "clippy-enjoyer", name = "Clippy Enjoyer", htmlUrl = "https://github.com/clippy-enjoyer", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "clippy-enjoyer", name = "Clippy Enjoyer", htmlUrl = "https://github.com/clippy-enjoyer", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linus-jr", name = "Linus Jr", htmlUrl = "https://github.com/linus-jr", type = "User" } } } } },
                    new { isResolved = true, comments = new { nodes = new[] { new { author = new { login = "linus-jr", name = "Linus Jr", htmlUrl = "https://github.com/linus-jr", type = "User" } } } } },
                    new { isResolved = false, comments = new { nodes = new[] { new { author = new { login = "linus-jr", name = "Linus Jr", htmlUrl = "https://github.com/linus-jr", type = "User" } } } } },
                },
            },
            labels = new
            {
                totalCount = 4,
                nodes = new object[]
                {
                    new { name = "works-on-my-machine", color = "0078D4" },
                    new { name = "zero-cost-ish", color = "6B4FBB" },
                    new { name = "ram-is-cheap", color = "CA5010" },
                    new { name = "lgtm", color = "107C10" },
                },
            },
            closingIssuesReferences = new
            {
                nodes = new object[]
                {
                    new { number = 42, url = "https://github.com/compiler-club/borrow-therapy/issues/42" },
                    new { number = 108, url = "https://github.com/compiler-club/borrow-therapy/issues/108" },
                },
            },
            reactions = new { totalCount = 29 },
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

    private static object CreateIssue1Fragment(DateTimeOffset now)
    {
        var reactionGroups = new object[]
        {
            new { content = "THUMBS_UP", reactors = new { totalCount = 42 } },
            new { content = "LAUGH", reactors = new { totalCount = 19 } },
        };

        return new
        {
            __typename = "Issue",
            number = 1,
            title = "Help: been stuck inside Vim since 2019, please send rescue",
            url = "https://github.com/dotfiles/vim-escape/issues/1",
            state = "OPEN",
            milestone = new { state = "OPEN", title = "v1.0 Escape Plan" },
            author = new { login = "new-hire", name = "New Hire", htmlUrl = "https://github.com/new-hire", type = "User" },
            comments = new
            {
                totalCount = 19,
                nodes = new object[]
                {
                    new
                    {
                        url = "https://github.com/dotfiles/vim-escape/issues/1#issuecomment-9912",
                        author = new { login = "new-hire", name = "New Hire", htmlUrl = "https://github.com/new-hire", type = "User" },
                        reactions = new { totalCount = 61 },
                        reactionGroups,
                    },
                },
            },
            labels = new
            {
                totalCount = 2,
                nodes = new object[]
                {
                    new { name = "help-wanted", color = "0078D4" },
                    new { name = "ctrl-c-didnt-work", color = "D13438" },
                },
            },
            issueType = new { name = "SOS", color = "RED" },
            status = new
            {
                name = "In Progress",
                category = new { key = "started", state = "OPEN" },
            },
            subIssuesSummary = new { total = 5, completed = 1, percentCompleted = 20 },
            issueFieldValues = new
            {
                nodes = new object[]
                {
                    new
                    {
                        __typename = "IssueFieldSingleSelectValue",
                        name = "P0 — Send Help",
                        color = "RED",
                        field = new { name = "Priority" },
                    },
                    new
                    {
                        __typename = "IssueFieldSingleSelectValue",
                        name = "Tried :q! (failed)",
                        color = "BLUE",
                        field = new { name = "Escape Attempt" },
                    },
                },
            },
            reactions = new { totalCount = 61 },
            reactionGroups,
        };
    }

    private static object CreatePr2026Fragment(DateTimeOffset now)
    {
        var reactionGroups = new object[]
        {
            new { content = "ROCKET", reactors = new { totalCount = 31 } },
            new { content = "HEART", reactors = new { totalCount = 14 } },
        };

        return new
        {
            __typename = "PullRequest",
            number = 2026,
            title = "refactor: replace 40,000 lines of prompt engineering with an if-statement",
            url = "https://github.com/ai-hype/agi-wrapper/pull/2026",
            state = "OPEN",
            merged = false,
            isDraft = false,
            isInMergeQueue = false,
            reviewDecision = "APPROVED",
            milestone = new { state = "OPEN", title = "Series B Demo" },
            author = new { login = "pragmatist", name = "Ada Pragmatist", htmlUrl = "https://github.com/pragmatist", type = "User" },
            comments = new
            {
                totalCount = 8,
                nodes = new object[]
                {
                    new
                    {
                        updatedAt = now.AddMinutes(-48).ToString("O"),
                        url = "https://github.com/ai-hype/agi-wrapper/pull/2026#issuecomment-9915",
                        author = new { login = "pragmatist", name = "Ada Pragmatist", htmlUrl = "https://github.com/pragmatist", type = "User" },
                        reactions = new { totalCount = 45 },
                        reactionGroups,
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
                        url = "https://github.com/ai-hype/agi-wrapper/pull/2026#pullrequestreview-9",
                        author = new { login = "alice", name = "Alice Vance", htmlUrl = "https://github.com/alice", type = "User" },
                    },
                },
            },
            reviewThreads = new { nodes = Array.Empty<object>() },
            labels = new
            {
                totalCount = 2,
                nodes = new object[]
                {
                    new { name = "10x-reduction", color = "107C10" },
                    new { name = "no-more-hallucinations", color = "6B4FBB" },
                },
            },
            closingIssuesReferences = new { nodes = Array.Empty<object>() },
            reactions = new { totalCount = 45 },
            reactionGroups,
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

using System.Net;
using System.Net.Sockets;
using System.Text;
using System.Text.Json;
using ForgeCue.Core;
using Xunit;

namespace ForgeCue.Core.Tests;

[CollectionDefinition("CabiSerial", DisableParallelization = true)]
public sealed class CabiSerialCollectionDefinition { }

[Collection("CabiSerial")]
public sealed class ClientIntegrationTests
{
    private static ForgeCueClient CreateInMemoryClient()
    {
        return new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = true,
            InMemoryCredentials = true,
            EnableBackgroundScheduler = false,
        });
    }

    [Fact]
    public void ContractVersion_And_ActiveEngineCount_Lifecycle()
    {
        Assert.Equal("0.6.0", ForgeCueClient.ContractVersion);

        ulong baseline = ForgeCueClient.ActiveEngineCount;
        using (var client = CreateInMemoryClient())
        {
            Assert.Equal(baseline + 1, ForgeCueClient.ActiveEngineCount);
            Assert.False(client.IsRunning);
        }

        Assert.Equal(baseline, ForgeCueClient.ActiveEngineCount);
    }

    [Fact]
    public async Task Lifecycle_Start_Running_Shutdown_And_SubscriptionDrop()
    {
        var sawStopped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);
        var dropped = new TaskCompletionSource<bool>(TaskCreationOptions.RunContinuationsAsynchronously);

        await using var client = CreateInMemoryClient();
        await client.StartAsync();
        Assert.True(client.IsRunning);

        using ForgeCueSubscriptionHandle sub = client.Subscribe(
            onEvent: ev =>
            {
                if (string.Equals(ev.Type, "engineStopped", StringComparison.Ordinal))
                {
                    sawStopped.TrySetResult(true);
                }
            },
            onDropped: () => dropped.TrySetResult(true));

        Assert.NotNull(sub.InitialSnapshot);
        Assert.True(sub.InitialSnapshot.ConfigStatus.Valid || !string.IsNullOrEmpty(sub.InitialSnapshot.Status));

        await client.ShutdownAsync();
        Assert.False(client.IsRunning);

        Task completedStop = await Task.WhenAny(sawStopped.Task, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.Same(sawStopped.Task, completedStop);

        sub.Dispose();
        Task completedDrop = await Task.WhenAny(dropped.Task, sub.DroppedTask, Task.Delay(TimeSpan.FromSeconds(5)));
        Assert.True(sub.IsDropped || completedDrop == dropped.Task || completedDrop == sub.DroppedTask);
    }

    [Fact]
    public async Task Providers_EnumeratesAll15WithAccurateCapabilities()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        List<CabiProviderDescriptor> providers = client.ListProviders();
        Assert.Equal(15, providers.Count);

        CabiProviderDescriptor github = Assert.Single(providers, p => p.Id == "github");
        Assert.True(github.SupportsDeviceFlow);
        Assert.Equal("archive_inbox", github.DoneSemantics);

        CabiProviderDescriptor gotify = Assert.Single(providers, p => p.Id == "gotify");
        Assert.Equal("delete_remote", gotify.DoneSemantics);
        Assert.True(gotify.SupportsMarkAsDone);

        CabiProviderDescriptor sentry = Assert.Single(providers, p => p.Id == "sentry");
        Assert.Equal("local_dismiss", sentry.DoneSemantics);
        Assert.True(sentry.SupportsRemoteResolve);
        Assert.Equal("local_watermark", sentry.ReadStateOwnership);

        CabiProviderDescriptor feed = Assert.Single(providers, p => p.Id == "feed");
        Assert.Equal("optional", feed.CredentialRequirement);
        Assert.Equal("local_dismiss", feed.DoneSemantics);
    }

    [Fact]
    public async Task QueryValidation_And_SearchTokenValidation_And_ConfigRoundtrip()
    {
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // Strict query validation must fail with structured invalid_input error
        ForgeCueException ex = Assert.Throws<ForgeCueException>(() =>
            client.QueryNotifications(new CabiQueryParams
            {
                Forges = ["nonexistent_forge_xyz"],
            }));
        Assert.Equal("invalid_input", ex.Code);

        // Search token validation normalizes qualifier case
        string canonical = client.ValidateSearchToken("ORG:ForgeCue");
        Assert.Equal("org:ForgeCue", canonical);

        Assert.Throws<ForgeCueException>(() => client.ValidateSearchToken("bogus:value"));

        // Config JSON roundtrip
        string initialJson = client.GetConfigJson();
        Assert.Contains("schemaVersion", initialJson);

        ForgeCueConfigDocument cfg = client.GetConfig();
        cfg.Settings.FetchIntervalMs = 120_000;
        cfg.Ui.WrapNotificationTitle = true;
        cfg.Filters.HideBots = true;

        string updatedJson = client.UpdateConfigJson(JsonSerializer.Serialize(cfg, ForgeCueJson.WriteOptions));
        Assert.Contains("120000", updatedJson);

        ForgeCueConfigDocument reread = client.GetConfig();
        Assert.Equal(120_000UL, reread.Settings.FetchIntervalMs);
        Assert.True(reread.Ui.WrapNotificationTitle);
        Assert.True(reread.Filters.HideBots);

        CabiConfigCheckReport check = client.CheckConfigStrict();
        Assert.True(check.Valid);
        Assert.False(check.NewerSchema);
    }

    [Fact]
    public async Task LoopbackHttpServer_EnrollRefreshQueryMarkReadAndDone()
    {
        using var server = new LoopbackMockForgeServer();
        await using var client = CreateInMemoryClient();
        await client.StartAsync();

        // 1. Enroll GitLab, Sentry, Gotify, and public Atom Feed against the real loopback HTTP server
        CabiAccount gitlab = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gitlab",
            Hostname = server.BaseUrl,
            Token = "glpat-integration-test-token",
        });
        Assert.Equal("gitlab", gitlab.Forge);
        Assert.Equal("karano", gitlab.Login);

        CabiAccount sentry = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "sentry",
            Hostname = server.BaseUrl,
            Token = "sntrys_integration_test_token",
        });
        Assert.Equal("sentry", sentry.Forge);
        Assert.True(sentry.Capabilities.RemoteResolve);

        CabiAccount gotify = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "gotify",
            Hostname = $"{server.BaseUrl}/gotify",
            Token = "C_gotify_integration_token",
        });
        Assert.Equal("gotify", gotify.Forge);
        Assert.Equal("delete_remote", gotify.Capabilities.DoneSemantics);

        CabiAccount feed = await client.AddAccountPublicAsync(new AddAccountPublicRequest
        {
            Forge = "feed",
            Hostname = $"{server.BaseUrl}/feed.atom",
        });
        Assert.Equal("feed", feed.Forge);

        // 2. Refresh all enrolled sources through the real Rust sync engine
        CabiStateSnapshot snapshot = await client.RefreshAsync(force: true);
        Assert.Equal(4, snapshot.Accounts.Count);
        Assert.True(snapshot.UnreadCount >= 4, $"Expected >= 4 unread notifications, got {snapshot.UnreadCount}");

        // 3. Query grouped notifications, containers, and facets
        List<CabiNotificationGroup> groups = client.QueryGroups(new CabiQueryParams
        {
            GroupBy = "REPOSITORY",
            SortOrder = "updated_desc",
        });
        Assert.NotEmpty(groups);

        List<CabiContainerSummary> containers = client.GetContainerSummaries();
        Assert.NotEmpty(containers);

        CabiFacetCounts facets = client.GetFacetCounts();
        Assert.NotEmpty(facets.Forges);

        // 4. Mark GitLab notification as read and verify unread count drops
        ulong unreadBefore = snapshot.UnreadCount;
        List<CabiNotification> gitlabItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gitlab.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(gitlabItems);

        CabiBulkActionReport readReport = await client.MarkAsReadAsync(gitlab.Id, [gitlabItems[0].Id]);
        Assert.True(readReport.FirstError is null, $"MarkAsRead failed: {readReport.FirstError?.Kind} {readReport.FirstError?.Message} (HTTP {readReport.FirstError?.HttpStatus})");
        Assert.Contains(gitlabItems[0].Id, readReport.SucceededIds);

        CabiStateSnapshot afterRead = client.GetSnapshot();
        Assert.True(afterRead.UnreadCount < unreadBefore,
            $"Expected unread count to drop below {unreadBefore}, got {afterRead.UnreadCount}");

        // 5. Resolve a Sentry alert remotely and delete a Gotify message via MarkAsDone
        List<CabiNotification> sentryItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [sentry.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(sentryItems);
        CabiBulkActionReport resolveReport = await client.ResolveNotificationsAsync(sentry.Id, [sentryItems[0].Id]);
        Assert.True(resolveReport.FirstError is null, $"Resolve failed: {resolveReport.FirstError?.Kind} {resolveReport.FirstError?.Message}");
        Assert.Contains(sentryItems[0].Id, resolveReport.SucceededIds);
        Assert.Contains(sentryItems[0].Id, server.ResolvedSentryIds);

        List<CabiNotification> gotifyItems = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gotify.Id],
            UnreadOnly = true,
        });
        Assert.NotEmpty(gotifyItems);
        CabiBulkActionReport deleteReport = await client.MarkAsDoneAsync(gotify.Id, [gotifyItems[0].Id]);
        Assert.True(deleteReport.FirstError is null, $"Gotify delete failed: {deleteReport.FirstError?.Kind} {deleteReport.FirstError?.Message}");
        Assert.Contains(gotifyItems[0].Id, deleteReport.SucceededIds);
        Assert.Contains(gotifyItems[0].Id, server.DeletedGotifyIds);
    }

    [Fact]
    public async Task GithubApiBaseOverride_EnforcesLoopbackAndHydratesGraphQl()
    {
        // 1. Reject non-ephemeral storage/credentials and non-loopback hosts fail-closed
        ForgeCueException exNonEphemeral = Assert.Throws<ForgeCueException>(() =>
            new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = false,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = "http://127.0.0.1:18080/",
            }));
        Assert.Equal("invalid_input", exNonEphemeral.Code);

        ForgeCueException exRemote = Assert.Throws<ForgeCueException>(() =>
            new ForgeCueClient(new CabiEngineConfig
            {
                InMemoryStorage = true,
                InMemoryCredentials = true,
                EnableBackgroundScheduler = false,
                GithubApiBaseOverride = "https://api.example.com/",
            }));
        Assert.Equal("invalid_input", exRemote.Code);

        // 2. Valid ephemeral loopback override drives REAL Rust GitHubAdapter REST + GraphQL enrichment
        using var server = new LoopbackMockForgeServer();
        await using var client = new ForgeCueClient(new CabiEngineConfig
        {
            InMemoryStorage = true,
            InMemoryCredentials = true,
            EnableBackgroundScheduler = false,
            GithubApiBaseOverride = $"{server.BaseUrl}/",
        });
        await client.StartAsync();

        CabiAccount gh = await client.AddAccountPatAsync(new AddAccountPatRequest
        {
            Forge = "github",
            Hostname = "github.com",
            Token = "ghp_forgecueIntegrationTestToken0123456789",
        });
        Assert.Equal("github", gh.Forge);
        Assert.Equal("karano", gh.Login);
        Assert.Contains("notifications", gh.Scopes);
        Assert.Equal("archive_inbox", gh.Capabilities.DoneSemantics);

        await client.RefreshAsync(force: true);
        List<CabiNotification> items = client.QueryNotifications(new CabiQueryParams
        {
            AccountIds = [gh.Id],
        });
        CabiNotification pr = Assert.Single(items, n => n.Identifier == "#1186");
        Assert.True(pr.Enriched);
        Assert.Equal("open", pr.State);
        Assert.Equal("failure", pr.ChecksStatus);
        Assert.Equal(11U, pr.ChecksPassed);
        Assert.Equal(1U, pr.ChecksFailed);
        Assert.Equal(12U, pr.ChecksTotal);
        Assert.Equal(3, pr.Reviewers.Count);
        Assert.Contains(pr.Reviewers, r => r.User == "marcus" && r.State == "approved" && r.ResolvedThreads == 3 && r.TotalThreads == 3);
        Assert.Contains(pr.Reviewers, r => r.User == "linnea" && r.State == "changes_requested" && r.ResolvedThreads == 2 && r.TotalThreads == 3);
        Assert.Contains(pr.Reviewers, r => r.User == "alex" && r.State == "pending");
        Assert.Equal(4, pr.Labels.Count);
        Assert.Equal("v0.6.0 Windows 11 Craft", pr.MilestoneTitle);
        Assert.Equal(7U, pr.CommentCount);
        Assert.NotEmpty(pr.Reactions);
    }

    private sealed class LoopbackMockForgeServer : IDisposable
    {
        private readonly TcpListener _listener;
        private readonly CancellationTokenSource _cts = new();
        private readonly Task _loopTask;
        private readonly HashSet<string> _doneGitLabIds = new(StringComparer.Ordinal);
        public HashSet<string> ResolvedSentryIds { get; } = new(StringComparer.Ordinal);
        public HashSet<string> DeletedGotifyIds { get; } = new(StringComparer.Ordinal);
        public string BaseUrl { get; }

        public LoopbackMockForgeServer()
        {
            _listener = new TcpListener(IPAddress.Loopback, 0);
            _listener.Start();
            int port = ((IPEndPoint)_listener.LocalEndpoint).Port;
            BaseUrl = $"http://127.0.0.1:{port}";
            _loopTask = Task.Run(() => ServeLoopAsync(_cts.Token));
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
                    using var reader = new StreamReader(stream, Encoding.ASCII, detectEncodingFromByteOrderMarks: false, bufferSize: 4096, leaveOpen: true);

                    string? requestLine = await reader.ReadLineAsync(ct).ConfigureAwait(false);
                    if (string.IsNullOrWhiteSpace(requestLine))
                    {
                        return;
                    }

                    string[] parts = requestLine.Split(' ');
                    if (parts.Length < 2)
                    {
                        return;
                    }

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
                        200 => "OK",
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
                    byte[] headerBytes = Encoding.ASCII.GetBytes(header);
                    await stream.WriteAsync(headerBytes, ct).ConfigureAwait(false);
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

        private (int Status, string ContentType, string Body, string ExtraHeaders) Route(string method, string path, string requestBody)
        {
            if (method == "GET" && path == "/user")
            {
                return (200, "application/json; charset=utf-8",
                    """{"id":777,"login":"karano","name":"Karano Chen"}""",
                    "X-OAuth-Scopes: notifications, read:user, repo\r\n");
            }
            if (method == "GET" && path == "/notifications")
            {
                var ghItems = new object[]
                {
                    new
                    {
                        id = "gh-1186",
                        unread = true,
                        updated_at = "2026-12-25T10:55:00Z",
                        reason = "review_requested",
                        subject = new
                        {
                            title = "feat(win11): Fluent 2 shell polish, hierarchical nav & rich PR detail pane",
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
                };
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(ghItems), string.Empty);
            }
            if (method == "POST" && path == "/graphql")
            {
                var reactionGroups = new object[]
                {
                    new { content = "ROCKET", reactors = new { totalCount = 3 } },
                    new { content = "THUMBS_UP", reactors = new { totalCount = 2 } },
                    new { content = "EYES", reactors = new { totalCount = 1 } },
                };
                var prNode = new
                {
                    __typename = "PullRequest",
                    number = 1186,
                    title = "feat(win11): Fluent 2 shell polish, hierarchical nav & rich PR detail pane",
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
                                updatedAt = "2026-12-25T10:55:00Z",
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
                                submittedAt = "2026-12-25T10:30:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-1",
                                author = new { login = "marcus", name = "Marcus Chen", htmlUrl = "https://github.com/marcus", type = "User" },
                            },
                            new
                            {
                                state = "CHANGES_REQUESTED",
                                submittedAt = "2026-12-25T10:42:00Z",
                                url = "https://github.com/forgecue/forgecue-windows/pull/1186#pullrequestreview-2",
                                author = new { login = "linnea", name = "Linnea Holm", htmlUrl = "https://github.com/linnea", type = "User" },
                            },
                            new
                            {
                                state = "PENDING",
                                submittedAt = "2026-12-25T10:45:00Z",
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

                var gqlResp = new
                {
                    data = new Dictionary<string, object>
                    {
                        ["node0"] = new { pullRequest = prNode },
                    },
                };
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(gqlResp), string.Empty);
            }
            if (method == "GET" && path == "/api/v4/user")
            {
                return (200, "application/json; charset=utf-8", """{"id":101,"username":"karano","name":"Karano Chen"}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/version")
            {
                return (200, "application/json; charset=utf-8", """{"version":"17.6.0"}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/personal_access_tokens/self")
            {
                return (200, "application/json; charset=utf-8", """{"scopes":["api","read_user"]}""", string.Empty);
            }
            if (method == "GET" && path == "/api/v4/todos")
            {
                var items = new List<object>();
                lock (_doneGitLabIds)
                {
                    if (!_doneGitLabIds.Contains("901"))
                    {
                        items.Add(new
                        {
                            id = 901,
                            state = "pending",
                            action_name = "review_requested",
                            target_type = "MergeRequest",
                            target_url = "https://gitlab.example.com/forgecue/core/-/merge_requests/42",
                            body = "Please review the Windows C-ABI lifecycle cleanup.",
                            updated_at = "2026-12-25T10:30:00Z",
                            author = new { username = "alice", name = "Alice Lin" },
                            project = new { path = "core", path_with_namespace = "forgecue/core" },
                            target = new { iid = 42, title = "Stabilize C-ABI subscription shutdown", state = "opened", user_notes_count = 3 },
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(items), string.Empty);
            }
            if (method == "POST" && path.StartsWith("/api/v4/todos/", StringComparison.Ordinal) && path.EndsWith("/mark_as_done", StringComparison.Ordinal))
            {
                string id = path["/api/v4/todos/".Length..^"/mark_as_done".Length];
                lock (_doneGitLabIds) { _doneGitLabIds.Add(id); }
                return (200, "application/json; charset=utf-8", """{"state":"done"}""", string.Empty);
            }
            if (method == "GET" && (path == "/api/0/users/me/" || path == "/api/0/users/me"))
            {
                return (200, "application/json; charset=utf-8", """{"id":"303","username":"karano","name":"Karano Chen","email":"karano@forgecue.dev"}""", string.Empty);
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
                var issues = new List<object>();
                lock (ResolvedSentryIds)
                {
                    if (!ResolvedSentryIds.Contains("5501"))
                    {
                        issues.Add(new
                        {
                            id = "5501",
                            shortId = "FORGECUE-42",
                            title = "TimeoutException: upstream webhook dispatch exceeded 10s",
                            culprit = "workers/webhook_dispatch.rs",
                            permalink = "https://sentry.io/organizations/forgecue-cloud/issues/5501/",
                            level = "error",
                            status = "unresolved",
                            count = "184",
                            userCount = 19,
                            lastSeen = "2026-12-25T10:40:00Z",
                            firstSeen = "2026-12-25T09:00:00Z",
                            project = new { slug = "sync-worker" },
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(issues), string.Empty);
            }
            if (method == "PUT" && path.StartsWith("/api/0/organizations/forgecue-cloud/issues/", StringComparison.Ordinal))
            {
                string id = path["/api/0/organizations/forgecue-cloud/issues/".Length..].TrimEnd('/');
                lock (ResolvedSentryIds) { ResolvedSentryIds.Add(id); }
                return (200, "application/json; charset=utf-8", """{"status":"resolved"}""", string.Empty);
            }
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
                return (200, "application/json; charset=utf-8", """[{"id":1,"name":"Release Pipeline"}]""", string.Empty);
            }
            if (method == "GET" && path == "/gotify/message")
            {
                var msgs = new List<object>();
                lock (DeletedGotifyIds)
                {
                    if (!DeletedGotifyIds.Contains("701"))
                    {
                        msgs.Add(new
                        {
                            id = 701,
                            appid = 1,
                            title = "Windows ARM64 build ready for signing",
                            message = "Artifact ForgeCue-win-arm64.zip passed 100% of integration checks.",
                            priority = 8,
                            date = "2026-12-25T10:45:00Z",
                        });
                    }
                }
                return (200, "application/json; charset=utf-8", JsonSerializer.Serialize(new { messages = msgs }), string.Empty);
            }
            if (method == "DELETE" && path.StartsWith("/gotify/message/", StringComparison.Ordinal))
            {
                string id = path["/gotify/message/".Length..].TrimEnd('/');
                lock (DeletedGotifyIds) { DeletedGotifyIds.Add(id); }
                return (200, "application/json; charset=utf-8", "{}", string.Empty);
            }
            if (method == "GET" && path == "/feed.atom")
            {
                string xml = """
                    <?xml version="1.0" encoding="utf-8"?>
                    <feed xmlns="http://www.w3.org/2005/Atom">
                      <title>ForgeCue Releases</title>
                      <id>urn:forgecue:releases</id>
                      <updated>2026-12-25T10:50:00Z</updated>
                      <entry>
                        <title>ForgeCue v0.6.0 — Native Windows 11 &amp; Linux Frontends</title>
                        <id>urn:forgecue:release:0.6.0</id>
                        <link href="https://github.com/forgecue/forgecue/releases/tag/v0.6.0" />
                        <updated>2026-12-25T10:50:00Z</updated>
                        <summary>Introduces Fluent 2 WinUI 3, GNOME Libadwaita, and KDE Plasma 6 frontends backed by shared Rust Core.</summary>
                        <category term="release" />
                      </entry>
                    </feed>
                    """;
                return (200, "application/atom+xml; charset=utf-8", xml, string.Empty);
            }

            return (404, "application/json; charset=utf-8", """{"message":"not found"}""", string.Empty);
        }

        public void Dispose()
        {
            _cts.Cancel();
            try { _listener.Stop(); } catch { }
            try { _loopTask.Wait(TimeSpan.FromSeconds(2)); } catch { }
            _cts.Dispose();
        }
    }
}

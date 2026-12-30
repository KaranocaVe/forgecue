#if FORGECUE_DEMO_HARNESS
using System.Diagnostics;
using System.Text;
using System.Text.Json;
using ForgeCue.Core;

namespace ForgeCue.App.Services;

/// <summary>
/// Thin subprocess wrapper around the shared Rust <c>forgecue-demo-server</c> binary backing
/// <c>--screenshot-demo</c> and <c>--screenshot-showcase</c>. Keeps stdin open for the server's
/// lifetime so closing stdin in <see cref="Dispose"/> (or parent exit) terminates the child cleanly
/// with zero orphan processes.
/// </summary>
public sealed class DemoMockServer : IDisposable
{
    private readonly Process _process;
    private int _disposed;

    public string BaseUrl { get; }

    public DemoMockServer()
    {
        string binary = ResolveServerBinary();
        var psi = new ProcessStartInfo
        {
            FileName = binary,
            Arguments = "--profile windows --port 0",
            UseShellExecute = false,
            CreateNoWindow = true,
            RedirectStandardInput = true,
            RedirectStandardOutput = true,
            RedirectStandardError = true,
            StandardOutputEncoding = Encoding.UTF8,
            StandardErrorEncoding = Encoding.UTF8,
        };

        _process = Process.Start(psi)
            ?? throw new InvalidOperationException($"Failed to launch demo server binary '{binary}'.");
        _process.ErrorDataReceived += static (_, _) => { };
        _process.BeginErrorReadLine();

        try
        {
            using var timeoutCts = new CancellationTokenSource(TimeSpan.FromSeconds(10));
            string? readyLine = _process.StandardOutput
                .ReadLineAsync(timeoutCts.Token)
                .AsTask()
                .GetAwaiter()
                .GetResult();

            if (string.IsNullOrWhiteSpace(readyLine))
            {
                throw new InvalidOperationException("forgecue-demo-server exited before emitting its ready handshake.");
            }

            using JsonDocument doc = JsonDocument.Parse(readyLine);
            string? baseUrl = doc.RootElement.TryGetProperty("base_url", out JsonElement urlEl)
                ? urlEl.GetString()
                : null;
            if (string.IsNullOrWhiteSpace(baseUrl))
            {
                throw new InvalidOperationException($"forgecue-demo-server handshake missing 'base_url': {readyLine}");
            }

            BaseUrl = baseUrl.TrimEnd('/');
        }
        catch
        {
            Dispose();
            throw;
        }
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

    private static string ResolveServerBinary()
    {
        string? envPath = Environment.GetEnvironmentVariable("FORGECUE_DEMO_SERVER_BIN");
        if (!string.IsNullOrWhiteSpace(envPath) && File.Exists(envPath))
        {
            return envPath;
        }

        string exeName = OperatingSystem.IsWindows() ? "forgecue-demo-server.exe" : "forgecue-demo-server";
        string besideExe = Path.Combine(AppContext.BaseDirectory, exeName);
        if (File.Exists(besideExe))
        {
            return besideExe;
        }

        for (DirectoryInfo? dir = new DirectoryInfo(AppContext.BaseDirectory); dir is not null; dir = dir.Parent)
        {
            string releaseCandidate = Path.Combine(dir.FullName, "target", "release", exeName);
            if (File.Exists(releaseCandidate)) return releaseCandidate;
            string debugCandidate = Path.Combine(dir.FullName, "target", "debug", exeName);
            if (File.Exists(debugCandidate)) return debugCandidate;
        }

        return exeName;
    }

    public void Dispose()
    {
        if (Interlocked.Exchange(ref _disposed, 1) != 0)
        {
            return;
        }

        try { _process.StandardInput.Close(); } catch { }
        try
        {
            if (!_process.HasExited && !_process.WaitForExit(2000))
            {
                _process.Kill(entireProcessTree: true);
                _process.WaitForExit(1000);
            }
        }
        catch { }
        finally
        {
            _process.Dispose();
        }
    }
}
#endif

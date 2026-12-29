using System.Diagnostics;

namespace ForgeCue.App.Services;

/// <summary>
/// Centralized fire-and-forget wrapper for UI event handlers and background tasks so
/// unhandled exceptions never unwind out of <c>async void</c> handlers and terminate WinUI 3.
/// </summary>
public static class AsyncHelper
{
    public static void SafeFireAndForget(
        Func<Task> operation,
        Action<Exception>? onError = null,
        Action? onFinally = null)
    {
        ArgumentNullException.ThrowIfNull(operation);
        _ = ExecuteAsync(operation, onError, onFinally);
    }

    private static async Task ExecuteAsync(
        Func<Task> operation,
        Action<Exception>? onError,
        Action? onFinally)
    {
        try
        {
            await operation();
        }
        catch (OperationCanceledException)
        {
            // Expected cancellation path; never treat as an unhandled error.
        }
        catch (Exception ex)
        {
            Debug.WriteLine($"ForgeCue async operation failed: {ex}");
            try
            {
                onError?.Invoke(ex);
            }
            catch (Exception callbackEx)
            {
                Debug.WriteLine($"ForgeCue async error callback failed: {callbackEx}");
            }
        }
        finally
        {
            try
            {
                onFinally?.Invoke();
            }
            catch (Exception finallyEx)
            {
                Debug.WriteLine($"ForgeCue async finally callback failed: {finallyEx}");
            }
        }
    }
}

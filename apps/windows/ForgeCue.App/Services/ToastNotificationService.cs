using System.Security.Cryptography;
using System.Text;
using ForgeCue.Core;
using Microsoft.Windows.AppLifecycle;
using Microsoft.Windows.AppNotifications;
using Microsoft.Windows.AppNotifications.Builder;

namespace ForgeCue.App.Services;

/// <summary>
/// Interactive Windows 11 toast notification service using Windows App SDK
/// <see cref="AppNotificationManager"/> + <see cref="AppNotificationBuilder"/>.
/// Strictly subscribes <see cref="AppNotificationManager.NotificationInvoked"/> before calling
/// <see cref="AppNotificationManager.Register"/>.
/// </summary>
public sealed class ToastNotificationService : IDisposable
{
    internal const string NotificationGroup = "forgecue";
    internal const string BatchTag = "batch";
    internal const string TestTag = "test";
    internal const string UpdateTag = "update";
    private const int MaxIndividualToasts = 3;

    private readonly LocalizationService _loc;
    private readonly object _batchLock = new();
    private readonly HashSet<string> _activeBatchKeys = new(StringComparer.Ordinal);
    private bool _hasActiveBatch;
    private bool _registered;

    public event Action<string, string, string>? ActionInvoked; // (action, accountId, notificationId)

    public ToastNotificationService(LocalizationService loc)
    {
        _loc = loc;
    }

    public void Initialize()
    {
        try
        {
            AppNotificationManager manager = AppNotificationManager.Default;
            manager.NotificationInvoked += OnNotificationInvoked;
            manager.Register();
            _registered = true;

            AppActivationArguments args = AppInstance.GetCurrent().GetActivatedEventArgs();
            if (args.Kind == ExtendedActivationKind.AppNotification &&
                args.Data is AppNotificationActivatedEventArgs notifArgs)
            {
                DispatchActivation(notifArgs);
            }
        }
        catch
        {
            // Gracefully degrade when running unpackaged without COM shortcut registration.
            _registered = false;
        }
    }

    /// <summary>
    /// Computes a deterministic, Action-Center-safe ASCII tag (32 lowercase hex chars, &lt;= 64 limit)
    /// derived from <paramref name="compositeKey"/> so toasts can be updated or withdrawn reliably.
    /// </summary>
    internal static string TagForCompositeKey(string compositeKey)
    {
        byte[] hash = SHA256.HashData(Encoding.UTF8.GetBytes(compositeKey));
        return Convert.ToHexString(hash, 0, 16).ToLowerInvariant();
    }

    private static string ResolveCompositeKey(CabiNotification notification)
    {
        return !string.IsNullOrWhiteSpace(notification.CompositeKey)
            ? notification.CompositeKey
            : $"{notification.AccountId}:{notification.Id}";
    }

    public void ShowNewNotifications(IReadOnlyList<CabiNotification> items, bool playSound, int volume = 100)
    {
        if (!_registered || items.Count == 0)
        {
            return;
        }

        bool shouldPlaySound = playSound && volume > 0;

        try
        {
            if (items.Count <= MaxIndividualToasts)
            {
                for (int i = 0; i < items.Count; i++)
                {
                    CabiNotification n = items[i];
                    var builder = new AppNotificationBuilder()
                        .AddArgument("action", "open")
                        .AddArgument("accountId", n.AccountId)
                        .AddArgument("notificationId", n.Id)
                        .AddText(n.Title)
                        .AddText(string.IsNullOrWhiteSpace(n.Excerpt)
                            ? n.RepoFullName
                            : $"{n.RepoFullName} — {n.Excerpt}")
                        .AddButton(new AppNotificationButton(_loc.Get("Action_OpenInBrowser"))
                            .AddArgument("action", "open")
                            .AddArgument("accountId", n.AccountId)
                            .AddArgument("notificationId", n.Id))
                        .AddButton(new AppNotificationButton(_loc.Get("Action_MarkRead"))
                            .AddArgument("action", "mark_read")
                            .AddArgument("accountId", n.AccountId)
                            .AddArgument("notificationId", n.Id));

                    // Mute when sound is disabled, volume is 0, or on subsequent toasts in a burst.
                    if (!shouldPlaySound || i > 0)
                    {
                        builder.MuteAudio();
                    }

                    AppNotification notification = builder.BuildNotification();
                    notification.Tag = TagForCompositeKey(ResolveCompositeKey(n));
                    notification.Group = NotificationGroup;
                    AppNotificationManager.Default.Show(notification);
                }
            }
            else
            {
                var builder = new AppNotificationBuilder()
                    .AddArgument("action", "focus")
                    .AddText(_loc.Format("Toast_BatchTitle", items.Count))
                    .AddText(string.Join(" · ", items.Take(3).Select(i => i.Title)));

                if (!shouldPlaySound)
                {
                    builder.MuteAudio();
                }

                AppNotification notification = builder.BuildNotification();
                notification.Tag = BatchTag;
                notification.Group = NotificationGroup;

                lock (_batchLock)
                {
                    _activeBatchKeys.Clear();
                    foreach (CabiNotification item in items)
                    {
                        _activeBatchKeys.Add(ResolveCompositeKey(item));
                    }
                    _hasActiveBatch = true;
                }

                AppNotificationManager.Default.Show(notification);
            }
        }
        catch
        {
            // Never crash UI on toast delivery failure.
        }
    }

    public bool ShowTestNotification(bool playSound, int volume)
    {
        if (!_registered)
        {
            return false;
        }

        try
        {
            var builder = new AppNotificationBuilder()
                .AddArgument("action", "focus")
                .AddText(_loc.Get("Toast_TestTitle"))
                .AddText(_loc.Get("Toast_TestBody"));

            if (!playSound || volume <= 0)
            {
                builder.MuteAudio();
            }

            AppNotification notification = builder.BuildNotification();
            notification.Tag = TestTag;
            notification.Group = NotificationGroup;
            AppNotificationManager.Default.Show(notification);
            return true;
        }
        catch
        {
            // Never crash UI on toast delivery failure.
            return false;
        }
    }

    public bool ShowUpdateAvailableNotification(string version, bool readyToRestart)
    {
        if (!_registered || string.IsNullOrWhiteSpace(version))
        {
            return false;
        }

        try
        {
            string title = readyToRestart
                ? _loc.Format("Toast_UpdateReadyTitle", version)
                : _loc.Format("Toast_UpdateAvailableTitle", version);
            string body = readyToRestart
                ? _loc.Get("Toast_UpdateReadyBody")
                : _loc.Get("Toast_UpdateAvailableBody");

            var builder = new AppNotificationBuilder()
                .AddArgument("action", "open_updates")
                .AddText(title)
                .AddText(body)
                .AddButton(new AppNotificationButton(_loc.Get("Action_OpenSettings"))
                    .AddArgument("action", "open_updates"))
                .MuteAudio();

            AppNotification notification = builder.BuildNotification();
            notification.Tag = UpdateTag;
            notification.Group = NotificationGroup;
            AppNotificationManager.Default.Show(notification);
            return true;
        }
        catch
        {
            // Never crash UI on toast delivery failure.
            return false;
        }
    }

    public async Task WithdrawNotificationsAsync(IReadOnlyList<string> compositeKeys, bool hasRemainingUnread)
    {
        if (!_registered)
        {
            return;
        }

        try
        {
            foreach (string key in compositeKeys)
            {
                if (string.IsNullOrWhiteSpace(key))
                {
                    continue;
                }

                try
                {
                    string tag = TagForCompositeKey(key);
                    await AppNotificationManager.Default.RemoveByTagAndGroupAsync(tag, NotificationGroup);
                }
                catch
                {
                    // Ignore per-item removal errors so remaining keys still withdraw.
                }
            }

            bool shouldWithdrawBatch;
            lock (_batchLock)
            {
                foreach (string key in compositeKeys)
                {
                    if (!string.IsNullOrWhiteSpace(key))
                    {
                        _activeBatchKeys.Remove(key);
                    }
                }

                if (!hasRemainingUnread)
                {
                    _activeBatchKeys.Clear();
                    _hasActiveBatch = false;
                    shouldWithdrawBatch = true;
                }
                else if (_hasActiveBatch && _activeBatchKeys.Count == 0)
                {
                    _hasActiveBatch = false;
                    shouldWithdrawBatch = true;
                }
                else
                {
                    shouldWithdrawBatch = false;
                }
            }

            if (shouldWithdrawBatch)
            {
                try
                {
                    await AppNotificationManager.Default.RemoveByTagAndGroupAsync(BatchTag, NotificationGroup);
                }
                catch
                {
                    // Ignore unpackaged/OS removal errors.
                }
            }
        }
        catch
        {
            // Never crash UI on toast withdrawal failure.
        }
    }

    private void OnNotificationInvoked(AppNotificationManager sender, AppNotificationActivatedEventArgs args)
    {
        DispatchActivation(args);
    }

    private void DispatchActivation(AppNotificationActivatedEventArgs args)
    {
        IDictionary<string, string> map = args.Arguments;
        string action = map.TryGetValue("action", out string? a) ? a : "focus";
        string accountId = map.TryGetValue("accountId", out string? aid) ? aid : string.Empty;
        string notificationId = map.TryGetValue("notificationId", out string? nid) ? nid : string.Empty;
        ActionInvoked?.Invoke(action, accountId, notificationId);
    }

    public void Dispose()
    {
        if (!_registered)
        {
            return;
        }

        _registered = false;
        lock (_batchLock)
        {
            _activeBatchKeys.Clear();
            _hasActiveBatch = false;
        }

        try
        {
            AppNotificationManager manager = AppNotificationManager.Default;
            manager.NotificationInvoked -= OnNotificationInvoked;
            manager.Unregister();
        }
        catch
        {
            // Ignore teardown errors.
        }
    }
}

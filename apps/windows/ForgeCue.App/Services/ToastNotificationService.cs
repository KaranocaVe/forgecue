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
/// <see cref="AppNotificationManager.Register"/> and delegates all burst-coalescing &amp;
/// withdrawal planning to Rust Core (<see cref="ForgeCueClient.PlanNotificationDelivery"/>).
/// </summary>
public sealed class ToastNotificationService : IDisposable
{
    internal const string NotificationGroup = "forgecue";
    internal const string BatchTag = "batch";
    internal const string TestTag = "test";
    internal const string UpdateTag = "update";
    private const string CoreBatchNotificationId = "forgecue-batch";

    private readonly LocalizationService _loc;
    private readonly object _batchLock = new();
    private List<string> _activeBatchKeys = [];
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

    private static string ResolveDisplayContainer(CabiNotification notification)
    {
        if (!string.IsNullOrWhiteSpace(notification.DisplayContainerName))
        {
            return notification.DisplayContainerName;
        }
        return notification.RepoFullName;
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
            var itemsByKey = new Dictionary<string, CabiNotification>(items.Count, StringComparer.Ordinal);
            var incomingKeys = new List<CabiNotificationKey>(items.Count);
            foreach (CabiNotification item in items)
            {
                string key = ResolveCompositeKey(item);
                itemsByKey.TryAdd(key, item);
                incomingKeys.Add(new CabiNotificationKey
                {
                    AccountId = item.AccountId,
                    NotificationId = item.Id,
                });
            }

            CabiDeliveryPlan plan;
            lock (_batchLock)
            {
                plan = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
                {
                    NewItems = incomingKeys,
                    ActiveBatchKeys = _activeBatchKeys,
                    RemovedKeys = [],
                });
                _activeBatchKeys = plan.NextActiveBatchKeys;
            }

            if (plan.WithdrawIds.Count > 0)
            {
                IReadOnlyList<string> toWithdraw = plan.WithdrawIds;
                AsyncHelper.SafeFireAndForget(() => RemovePlannedIdsAsync(toWithdraw));
            }

            for (int i = 0; i < plan.IndividualKeys.Count; i++)
            {
                string key = plan.IndividualKeys[i];
                if (!itemsByKey.TryGetValue(key, out CabiNotification? n))
                {
                    continue;
                }

                string container = ResolveDisplayContainer(n);
                var builder = new AppNotificationBuilder()
                    .AddArgument("action", "open")
                    .AddArgument("accountId", n.AccountId)
                    .AddArgument("notificationId", n.Id)
                    .AddText(n.Title)
                    .AddText(string.IsNullOrWhiteSpace(n.Excerpt)
                        ? container
                        : $"{container} — {n.Excerpt}")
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
                notification.Tag = TagForCompositeKey(key);
                notification.Group = NotificationGroup;
                AppNotificationManager.Default.Show(notification);
            }

            if (plan.Summary is CabiCoalescedBatch summary)
            {
                IEnumerable<string> previewTitles = summary.CompositeKeys
                    .Select(k => itemsByKey.TryGetValue(k, out CabiNotification? n) ? n.Title : null)
                    .Where(static t => !string.IsNullOrWhiteSpace(t))
                    .Take(3)!;

                var builder = new AppNotificationBuilder()
                    .AddArgument("action", "focus")
                    .AddText(_loc.GetPlural("Toast_BatchTitle", summary.Count, summary.Count))
                    .AddText(string.Join(" · ", previewTitles));

                if (!shouldPlaySound)
                {
                    builder.MuteAudio();
                }

                AppNotification notification = builder.BuildNotification();
                notification.Tag = BatchTag;
                notification.Group = NotificationGroup;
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
            CabiDeliveryPlan plan;
            lock (_batchLock)
            {
                IReadOnlyList<string> removedKeys = hasRemainingUnread
                    ? compositeKeys
                    : compositeKeys
                        .Concat(_activeBatchKeys)
                        .Where(static k => !string.IsNullOrWhiteSpace(k))
                        .Distinct(StringComparer.Ordinal)
                        .ToList();

                plan = ForgeCueClient.PlanNotificationDelivery(new PlanNotificationDeliveryRequest
                {
                    NewItems = [],
                    ActiveBatchKeys = _activeBatchKeys,
                    RemovedKeys = removedKeys,
                });
                _activeBatchKeys = plan.NextActiveBatchKeys;
            }

            await RemovePlannedIdsAsync(plan.WithdrawIds);
        }
        catch
        {
            // Never crash UI on toast withdrawal failure.
        }
    }

    private static async Task RemovePlannedIdsAsync(IReadOnlyList<string> withdrawIds)
    {
        foreach (string id in withdrawIds)
        {
            if (string.IsNullOrWhiteSpace(id))
            {
                continue;
            }

            string tag = string.Equals(id, CoreBatchNotificationId, StringComparison.Ordinal)
                ? BatchTag
                : TagForCompositeKey(id);

            try
            {
                await AppNotificationManager.Default.RemoveByTagAndGroupAsync(tag, NotificationGroup);
            }
            catch
            {
                // Ignore per-item removal errors so remaining IDs still withdraw.
            }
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
            _activeBatchKeys = [];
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

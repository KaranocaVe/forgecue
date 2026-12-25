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
    private readonly LocalizationService _loc;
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

    public void ShowNewNotifications(IReadOnlyList<CabiNotification> items, bool playSound)
    {
        if (!_registered || items.Count == 0)
        {
            return;
        }

        try
        {
            if (items.Count == 1)
            {
                CabiNotification n = items[0];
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

                if (!playSound)
                {
                    builder.MuteAudio();
                }

                AppNotificationManager.Default.Show(builder.BuildNotification());
            }
            else
            {
                var builder = new AppNotificationBuilder()
                    .AddArgument("action", "focus")
                    .AddText($"ForgeCue — {items.Count} new notifications")
                    .AddText(string.Join(" · ", items.Take(3).Select(i => i.Title)));

                if (!playSound)
                {
                    builder.MuteAudio();
                }

                AppNotificationManager.Default.Show(builder.BuildNotification());
            }
        }
        catch
        {
            // Never crash UI on toast delivery failure.
        }
    }

    private void OnNotificationInvoked(AppNotificationManager sender, AppNotificationActivatedEventArgs args)
    {
        DispatchActivation(args);
    }

    private void DispatchActivation(AppNotificationActivatedEventArgs args)
    {
        IReadOnlyDictionary<string, string> map = args.Arguments;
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

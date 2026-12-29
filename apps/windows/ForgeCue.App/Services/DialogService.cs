using Microsoft.UI;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Shapes;
using Windows.Foundation;
using Windows.UI;

namespace ForgeCue.App.Services;

/// <summary>
/// WinUI 3 modal <see cref="ContentDialog"/> presentation, theme/smoke scrim styling,
/// and single-dialog concurrency guard extracted out of <see cref="ViewModels.AppStateController"/>
/// so ViewModels remain free of <see cref="VisualTreeHelper"/> and resource-dictionary coupling.
/// </summary>
public static class DialogService
{
    private static int _isDialogOpen;

    public static void UpdateAppModalSmokeResources(bool isDarkEffective)
    {
        try
        {
            if (Application.Current?.Resources is not ResourceDictionary appRes)
            {
                return;
            }

            if (FluentIconHelper.IsHighContrast())
            {
                appRes.Remove("ContentDialogSmokeFill");
                appRes.Remove("SmokeFillColorDefaultBrush");
                appRes.Remove("ContentDialogLightDismissOverlayBackground");
                appRes.Remove("PopupLightDismissOverlayBackground");
                return;
            }

            Color smokeColor = isDarkEffective
                ? Color.FromArgb(0x73, 0x00, 0x00, 0x00)
                : Color.FromArgb(0x4D, 0x00, 0x00, 0x00);
            var smokeBrush = new SolidColorBrush(smokeColor);
            var transparentBrush = new SolidColorBrush(Colors.Transparent);

            appRes["ContentDialogSmokeFill"] = smokeBrush;
            appRes["SmokeFillColorDefaultBrush"] = smokeBrush;
            appRes["ContentDialogLightDismissOverlayBackground"] = transparentBrush;
            appRes["PopupLightDismissOverlayBackground"] = smokeBrush;
        }
        catch
        {
            // Ignore resource update failures during shutdown.
        }
    }

    /// <summary>
    /// Prepares every <see cref="ContentDialog"/> with explicit <see cref="XamlRoot"/>, theme,
    /// dark-safe modal smoke scrim, Dark Dimmed surface cohesion, and destructive button styling
    /// while preserving <see cref="ContentDialogButton.Close"/> as the safe default.
    /// </summary>
    public static void PrepareDialog(
        ContentDialog dialog,
        XamlRoot xamlRoot,
        ElementTheme requestedTheme,
        bool isDarkTheme,
        bool isDarkDimmed,
        bool isDestructive = false)
    {
        dialog.XamlRoot = xamlRoot;
        dialog.RequestedTheme = requestedTheme;
        dialog.CornerRadius = new CornerRadius(8);

        bool isDarkEffective = requestedTheme == ElementTheme.Dark ||
            (requestedTheme == ElementTheme.Default && isDarkTheme);

        UpdateAppModalSmokeResources(isDarkEffective);

        if (!FluentIconHelper.IsHighContrast())
        {
            Color smokeColor = isDarkEffective
                ? Color.FromArgb(0x73, 0x00, 0x00, 0x00)
                : Color.FromArgb(0x4D, 0x00, 0x00, 0x00);
            var smokeBrush = new SolidColorBrush(smokeColor);
            var transparentBrush = new SolidColorBrush(Colors.Transparent);

            dialog.Resources["ContentDialogSmokeFill"] = smokeBrush;
            dialog.Resources["SmokeFillColorDefaultBrush"] = smokeBrush;
            dialog.Resources["ContentDialogLightDismissOverlayBackground"] = transparentBrush;
            dialog.Resources["PopupLightDismissOverlayBackground"] = smokeBrush;

            if (isDarkDimmed && isDarkEffective)
            {
                dialog.Resources["ContentDialogBackground"] = new SolidColorBrush(Color.FromArgb(255, 0x22, 0x27, 0x2E));
                dialog.Resources["ContentDialogTopOverlay"] = new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B));
                dialog.Resources["ContentDialogBorderBrush"] = new SolidColorBrush(Color.FromArgb(255, 0x44, 0x4C, 0x56));
                dialog.Resources["ContentDialogSeparatorBorderBrush"] = new SolidColorBrush(Color.FromArgb(255, 0x37, 0x3E, 0x47));
                foreach ((string key, Color color) in FluentIconHelper.DarkDimmedSurfaceResources)
                {
                    dialog.Resources[key] = new SolidColorBrush(color);
                }
            }

            TypedEventHandler<ContentDialog, ContentDialogOpenedEventArgs>? onOpened = null;
            onOpened = (sender, _) =>
            {
                sender.Opened -= onOpened;
                try
                {
                    if (sender.XamlRoot is not null)
                    {
                        foreach (Popup popup in VisualTreeHelper.GetOpenPopupsForXamlRoot(sender.XamlRoot))
                        {
                            if (ReferenceEquals(popup.Child, sender) || !popup.IsLightDismissEnabled)
                            {
                                popup.RequestedTheme = requestedTheme;
                                popup.LightDismissOverlayMode = LightDismissOverlayMode.Off;
                            }
                        }
                    }

                    if (!FluentIconHelper.IsHighContrast())
                    {
                        Rectangle? smokeRect = FindNamedVisualChild<Rectangle>(sender, "SmokeLayerBackground");
                        if (smokeRect is not null)
                        {
                            smokeRect.Fill = new SolidColorBrush(smokeColor);
                        }
                    }
                }
                catch
                {
                    // Ignore transient visual tree teardown races.
                }
            };
            dialog.Opened += onOpened;
        }

        if (isDestructive)
        {
            if (Application.Current?.Resources.TryGetValue("DestructiveButtonStyle", out object? res) == true &&
                res is Style destructiveStyle)
            {
                dialog.PrimaryButtonStyle = destructiveStyle;
            }
            dialog.DefaultButton = ContentDialogButton.Close;
        }
    }

    public static async Task<ContentDialogResult?> TryShowContentDialogAsync(ContentDialog dialog)
    {
        if (Interlocked.CompareExchange(ref _isDialogOpen, 1, 0) != 0)
        {
            return null;
        }

        try
        {
            return await dialog.ShowAsync();
        }
        finally
        {
            Interlocked.Exchange(ref _isDialogOpen, 0);
        }
    }

    public static ContentDialog CreateGotifyDeleteConfirmDialog(
        LocalizationService loc,
        XamlRoot xamlRoot,
        ElementTheme theme,
        bool isDarkTheme,
        bool isDarkDimmed)
    {
        var dialog = new ContentDialog
        {
            Title = loc.Get("Confirm_DeleteGotifyTitle"),
            Content = loc.Get("Confirm_DeleteGotifyBody"),
            PrimaryButtonText = loc.Get("Action_DeleteMessage"),
            CloseButtonText = loc.Get("Action_Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        PrepareDialog(dialog, xamlRoot, theme, isDarkTheme, isDarkDimmed, isDestructive: true);
        return dialog;
    }

    public static async Task<bool> ConfirmDestructiveDoneAsync(
        LocalizationService loc,
        XamlRoot? xamlRoot,
        ElementTheme theme,
        bool isDarkTheme,
        bool isDarkDimmed)
    {
        if (xamlRoot is null)
        {
            return false;
        }

        ContentDialog dialog = CreateGotifyDeleteConfirmDialog(loc, xamlRoot, theme, isDarkTheme, isDarkDimmed);
        ContentDialogResult? result = await TryShowContentDialogAsync(dialog);
        return result == ContentDialogResult.Primary;
    }

    private static T? FindNamedVisualChild<T>(DependencyObject root, string name) where T : FrameworkElement
    {
        int count = VisualTreeHelper.GetChildrenCount(root);
        for (int i = 0; i < count; i++)
        {
            DependencyObject child = VisualTreeHelper.GetChild(root, i);
            if (child is T typed && string.Equals(typed.Name, name, StringComparison.Ordinal))
            {
                return typed;
            }
            T? nested = FindNamedVisualChild<T>(child, name);
            if (nested is not null)
            {
                return nested;
            }
        }
        return null;
    }
}

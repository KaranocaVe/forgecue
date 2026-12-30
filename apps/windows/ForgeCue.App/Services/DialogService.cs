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
            SolidColorBrush smokeBrush = ThemePaletteManager.GetCachedBrush(smokeColor);
            SolidColorBrush transparentBrush = ThemePaletteManager.TransparentBrush;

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
            SolidColorBrush smokeBrush = ThemePaletteManager.GetCachedBrush(smokeColor);
            SolidColorBrush transparentBrush = ThemePaletteManager.TransparentBrush;

            dialog.Resources["ContentDialogSmokeFill"] = smokeBrush;
            dialog.Resources["SmokeFillColorDefaultBrush"] = smokeBrush;
            dialog.Resources["ContentDialogLightDismissOverlayBackground"] = transparentBrush;
            dialog.Resources["PopupLightDismissOverlayBackground"] = smokeBrush;

            ThemePaletteManager.SetDarkDimmed(isDarkDimmed && isDarkEffective);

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
                        Rectangle? smokeRect = sender.FindNamedDescendant<Rectangle>("SmokeLayerBackground");
                        if (smokeRect is not null)
                        {
                            smokeRect.Fill = ThemePaletteManager.GetCachedBrush(smokeColor);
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

    public static async Task<bool> ConfirmMarkAllDoneAsync(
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

        var dialog = new ContentDialog
        {
            Title = loc.Get("Confirm_MarkAllDoneTitle"),
            Content = loc.Get("Confirm_MarkAllDoneBody"),
            PrimaryButtonText = loc.Get("Action_MarkAllDone"),
            CloseButtonText = loc.Get("Action_Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };
        PrepareDialog(dialog, xamlRoot, theme, isDarkTheme, isDarkDimmed);
        ContentDialogResult? result = await TryShowContentDialogAsync(dialog);
        return result == ContentDialogResult.Primary;
    }
}

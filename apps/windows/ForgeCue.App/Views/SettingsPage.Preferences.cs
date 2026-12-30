using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.Services;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.System;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage
{
    private void UpdateSyncTriageSummary(ForgeCueConfigDocument cfg)
    {
        if (_controller is null) return;
        LocalizationService loc = _controller.Loc;
        string onText = loc.Get("Toggle_On");
        string offText = loc.Get("Toggle_Off");
        SyncTriageSummaryText.Text = loc.Format(
            "Settings_SyncTriage_SummaryOnOff",
            cfg.Settings.DetailedNotifications ? onText : offText,
            cfg.Settings.Participating ? onText : offText);
    }

    private void EnsureLanguageItemsPopulated()
    {
        if (_languageItemsPopulated) return;
        _languageItemsPopulated = true;

        // Preserve index 0 (LangSystemItem, Tag = "") and populate all Core-supported languages.
        while (LanguageComboBox.Items.Count > 1)
        {
            LanguageComboBox.Items.RemoveAt(LanguageComboBox.Items.Count - 1);
        }

        foreach (CabiLanguageDescriptor lang in LocalizationService.SupportedLanguages)
        {
            LanguageComboBox.Items.Add(new ComboBoxItem
            {
                Content = lang.NativeName,
                Tag = lang.Code,
            });
        }
    }

    private static void SelectComboByTag(ComboBox combo, string tag, bool forceRefreshDisplay = false)
    {
        for (int i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem item &&
                string.Equals(item.Tag as string, tag, StringComparison.OrdinalIgnoreCase))
            {
                if (combo.SelectedIndex == i)
                {
                    if (!forceRefreshDisplay)
                    {
                        return;
                    }
                    combo.SelectedIndex = -1;
                }
                combo.SelectedIndex = i;
                return;
            }
        }

        if (combo.Items.Count > 0)
        {
            if (combo.SelectedIndex != 0 || forceRefreshDisplay)
            {
                combo.SelectedIndex = -1;
                combo.SelectedIndex = 0;
            }
        }
    }

    private void UpdateThemeCardsSelection(string? themeSlug)
    {
        string normalized = (themeSlug ?? "SYSTEM").Trim().ToUpperInvariant() switch
        {
            "LIGHT" or "LIGHT_COLORBLIND" or "LIGHT_TRITANOPIA" => "LIGHT",
            "DARK" or "DARK_COLORBLIND" or "DARK_TRITANOPIA" => "DARK",
            "DARK_DIMMED" => "DARK_DIMMED",
            _ => "SYSTEM",
        };

        string selectedStatus = _controller?.Loc.Get("Accessibility_Selected") ?? "Selected";
        SetThemeCardActive(ThemeButtonSystem, ThemeActiveRingSystem, ThemePreviewBorderSystem, ThemeCardLabelSystem, normalized == "SYSTEM", selectedStatus);
        SetThemeCardActive(ThemeButtonLight, ThemeActiveRingLight, ThemePreviewBorderLight, ThemeCardLabelLight, normalized == "LIGHT", selectedStatus);
        SetThemeCardActive(ThemeButtonDark, ThemeActiveRingDark, ThemePreviewBorderDark, ThemeCardLabelDark, normalized == "DARK", selectedStatus);
        SetThemeCardActive(ThemeButtonDarkDimmed, ThemeActiveRingDarkDimmed, ThemePreviewBorderDarkDimmed, ThemeCardLabelDarkDimmed, normalized == "DARK_DIMMED", selectedStatus);
    }

    private static void SetThemeCardActive(
        Button button,
        Border ring,
        Border previewBorder,
        TextBlock label,
        bool isActive,
        string selectedStatus)
    {
        ring.Visibility = isActive ? Visibility.Visible : Visibility.Collapsed;
        previewBorder.BorderThickness = isActive ? new Thickness(0) : new Thickness(1);
        label.FontWeight = isActive
            ? Microsoft.UI.Text.FontWeights.SemiBold
            : Microsoft.UI.Text.FontWeights.Normal;
        AutomationProperties.SetItemStatus(button, isActive ? selectedStatus : string.Empty);
    }

    private void ThemeCardButton_Click(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        if (sender is FrameworkElement { Tag: string themeSlug })
        {
            UpdateThemeCardsSelection(themeSlug);
            PatchConfigFireAndForget(new { ui = new { theme = themeSlug } });
        }
    }

    private void GeneralSetting_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;

        if (ReferenceEquals(sender, LanguageComboBox) &&
            (LanguageComboBox.SelectedItem as ComboBoxItem)?.Tag is string lang)
        {
            string? resolved = string.IsNullOrWhiteSpace(lang) ? null : lang;
            PatchConfigFireAndForget(new { ui = new { language = resolved } });
        }
        else if (ReferenceEquals(sender, GroupByComboBox) &&
            (GroupByComboBox.SelectedItem as ComboBoxItem)?.Tag is string gb)
        {
            PatchConfigFireAndForget(new { ui = new { groupBy = gb } });
        }
        else if (ReferenceEquals(sender, OpenLinksComboBox) &&
            (OpenLinksComboBox.SelectedItem as ComboBoxItem)?.Tag is string openLinks)
        {
            PatchConfigFireAndForget(new { platform = new { openLinks } });
        }
    }

    private void FetchIntervalBox_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs args)
    {
        if (_loading || double.IsNaN(args.NewValue)) return;
        ulong mins = (ulong)Math.Clamp(Math.Round(args.NewValue), 1, 60);
        PatchConfigFireAndForget(new { settings = new { fetchIntervalMs = mins * 60_000UL } });
    }

    private void LaunchAtLoginToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading || _controller is null) return;
        bool desired = LaunchAtLoginToggle.IsOn;
        if (!StartupService.SetLaunchAtLogin(desired))
        {
            _loading = true;
            try
            {
                LaunchAtLoginToggle.IsOn = !desired;
            }
            finally
            {
                _loading = false;
            }
            ShowInfo(InfoBarSeverity.Error, _controller.Loc.Get("Settings_Msg_StartupFailed"));
        }
    }

    private void GeneralToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;

        object? patch = sender switch
        {
            ToggleSwitch ts when ReferenceEquals(ts, FetchAllToggle) =>
                new { settings = new { fetchAllNotifications = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, DetailedEnrichmentToggle) =>
                new { settings = new { detailedNotifications = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, ParticipatingToggle) =>
                new { settings = new { participating = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, FetchReadToggle) =>
                new { settings = new { fetchReadNotifications = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, MarkDoneOnOpenToggle) =>
                new { settings = new { markAsDoneOnOpen = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, MarkDoneOnUnsubscribeToggle) =>
                new { settings = new { markAsDoneOnUnsubscribe = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, DelayStateToggle) =>
                new { settings = new { delayNotificationState = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, WrapTitleToggle) =>
                new { ui = new { wrapNotificationTitle = ts.IsOn } },
            _ => null,
        };

        if (patch is not null)
        {
            PatchConfigFireAndForget(patch);
        }
    }

    private void UpdatePolicyComboBox_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;
        if ((UpdatePolicyComboBox.SelectedItem as ComboBoxItem)?.Tag is string policy)
        {
            PatchConfigFireAndForget(new { platform = new { automaticUpdates = policy } });
        }
    }

    private void UpdateNotifyToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        PatchConfigFireAndForget(new { platform = new { showUpdateNotifications = UpdateNotifyToggle.IsOn } });
    }

    private void UpdateActionButton_Click(object sender, RoutedEventArgs e)
    {
        if (_updateService is null || !_updateService.IsSelfUpdateSupported)
        {
            return;
        }

        if (_updateService.UpdateReadyToRestart)
        {
            _updateService.ApplyUpdatesAndRestart();
            return;
        }

        UpdateService updateService = _updateService;
        AsyncHelper.SafeFireAndForget(
            () => !string.IsNullOrWhiteSpace(updateService.AvailableVersion)
                ? updateService.DownloadUpdatesAsync()
                : updateService.CheckForUpdatesAsync(userInitiated: true),
            ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
    }

    private void UpdateUpdatesSectionUi()
    {
        if (_controller is null)
        {
            return;
        }

        LocalizationService loc = _controller.Loc;

        if (_updateService is null)
        {
            UpdateChannelValueText.Text = loc.Get("UpdateChannel_Development");
            UpdateStatusDetailText.Text = loc.Get("UpdateStatus_UnsupportedDev");
            UpdateBusyRing.IsActive = false;
            UpdateBusyRing.Visibility = Visibility.Collapsed;
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = false;
            UpdateActionButton.Content = loc.Get("UpdateBtn_Development");
            UpdatePolicyCard.IsEnabled = false;
            UpdatePolicyComboBox.IsEnabled = false;
            UpdateNotifyCard.IsEnabled = false;
            UpdateNotifyToggle.IsEnabled = false;
            ApplyUpdateActionButtonStyle(isAccent: false);
            return;
        }

        UpdateChannelValueText.Text = _updateService.GetInstallChannelDisplayName();
        UpdateStatusDetailText.Text = _updateService.StatusMessage;

        if (!_updateService.IsSelfUpdateSupported)
        {
            UpdateBusyRing.IsActive = false;
            UpdateBusyRing.Visibility = Visibility.Collapsed;
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = false;
            UpdateActionButton.Content = _updateService.InstallChannel switch
            {
                AppInstallChannel.Scoop => loc.Get("UpdateBtn_ManagedByScoop"),
                AppInstallChannel.Portable => loc.Get("UpdateBtn_PortableZip"),
                _ => loc.Get("UpdateBtn_Development"),
            };
            UpdatePolicyCard.IsEnabled = false;
            UpdatePolicyComboBox.IsEnabled = false;
            UpdateNotifyCard.IsEnabled = false;
            UpdateNotifyToggle.IsEnabled = false;
            ApplyUpdateActionButtonStyle(isAccent: false);
            return;
        }

        bool editable = !_controller.Snapshot.ConfigStatus.ReadOnly;
        UpdatePolicyCard.IsEnabled = editable;
        UpdatePolicyComboBox.IsEnabled = editable;
        UpdateNotifyCard.IsEnabled = editable;
        UpdateNotifyToggle.IsEnabled = editable;

        bool busy = _updateService.IsChecking || _updateService.IsDownloading;
        UpdateBusyRing.IsActive = busy;
        UpdateBusyRing.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;

        if (_updateService.IsDownloading)
        {
            UpdateDownloadProgressBar.Value = _updateService.DownloadProgress;
            UpdateDownloadProgressBar.Visibility = Visibility.Visible;
            UpdateActionButton.IsEnabled = false;
            UpdateActionButton.Content = loc.Get("Action_DownloadAndInstall");
            ApplyUpdateActionButtonStyle(isAccent: false);
        }
        else if (_updateService.IsChecking)
        {
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = false;
            UpdateActionButton.Content = loc.Get("Action_CheckForUpdates");
            ApplyUpdateActionButtonStyle(isAccent: false);
        }
        else if (_updateService.UpdateReadyToRestart)
        {
            UpdateDownloadProgressBar.Value = 100;
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = true;
            UpdateActionButton.Content = loc.Get("Action_RestartToApply");
            ApplyUpdateActionButtonStyle(isAccent: true);
        }
        else if (!string.IsNullOrWhiteSpace(_updateService.AvailableVersion))
        {
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = true;
            UpdateActionButton.Content = loc.Get("Action_DownloadAndInstall");
            ApplyUpdateActionButtonStyle(isAccent: true);
        }
        else
        {
            UpdateDownloadProgressBar.Visibility = Visibility.Collapsed;
            UpdateActionButton.IsEnabled = true;
            UpdateActionButton.Content = loc.Get("Action_CheckForUpdates");
            ApplyUpdateActionButtonStyle(isAccent: false);
        }
    }

    private void ApplyUpdateActionButtonStyle(bool isAccent)
    {
        string key = isAccent ? "AccentButtonStyle" : "DefaultButtonStyle";
        if (Application.Current.Resources.TryGetValue(key, out object? resource) && resource is Style style)
        {
            UpdateActionButton.Style = style;
        }
    }

    private void PlatformToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading || _controller is null) return;

        bool isHotKeyToggle = ReferenceEquals(sender, HotKeyEnabledToggle);
        object? patch = sender switch
        {
            ToggleSwitch ts when ReferenceEquals(ts, ShowToastsToggle) =>
                new { platform = new { showNotifications = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, PlaySoundToggle) =>
                ts.IsOn && _controller.Config.Platform.NotificationVolume == 0
                    ? (object)new { platform = new { playSound = true, notificationVolume = (byte)20 } }
                    : new { platform = new { playSound = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, TrayCountToggle) =>
                new { platform = new { showNotificationsCountInTray = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, HotKeyEnabledToggle) =>
                new { platform = new { keyboardShortcut = ts.IsOn } },
            ToggleSwitch ts when ReferenceEquals(ts, KeepOnBlurToggle) =>
                new { platform = new { keepWindowOnBlur = ts.IsOn } },
            _ => null,
        };

        if (patch is null) return;

        PatchConfigFireAndForget(patch, onSucceeded: () =>
        {
            if (isHotKeyToggle && _controller is not null && HotKeyEnabledToggle.IsOn && !_controller.LastHotKeyRegistrationSucceeded)
            {
                string display = PowerAndNetworkService.FormatAcceleratorForDisplay(_controller.Config.Platform.OpenShortcut);
                ShowInfo(
                    InfoBarSeverity.Warning,
                    _controller.Loc.Format("Settings_Msg_HotKeyRegisterFailed", display));
            }
        });
    }

    private void SendTestNotification_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        bool playSound = PlaySoundToggle.IsOn;
        int volume = _controller.Config.Platform.NotificationVolume;
        bool sent = TestNotificationRequested?.Invoke(playSound, volume) ?? false;
        if (sent)
        {
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_TestNotifSent"));
        }
        else
        {
            ShowInfo(InfoBarSeverity.Warning, _controller.Loc.Get("Settings_Msg_TestNotifUnavailable"));
        }
    }

    private void HotKeyTextBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter)
        {
            e.Handled = true;
            ApplyHotKey();
        }
    }

    private void ApplyHotKey_Click(object sender, RoutedEventArgs e)
    {
        ApplyHotKey();
    }

    private void ApplyHotKey()
    {
        if (_controller is null) return;
        string raw = HotKeyTextBox.Text.Trim();
        if (!PowerAndNetworkService.TryNormalizeAcceleratorForConfig(raw, out string canonical))
        {
            ShowInfo(InfoBarSeverity.Error, _controller.Loc.Get("Settings_Msg_HotKeyInvalid"));
            return;
        }

        string display = PowerAndNetworkService.FormatAcceleratorForDisplay(canonical);
        PatchConfigFireAndForget(new { platform = new { openShortcut = canonical } }, onSucceeded: () =>
        {
            if (_controller is null) return;
            HotKeyTextBox.Text = display;

            if (HotKeyEnabledToggle.IsOn && !_controller.LastHotKeyRegistrationSucceeded)
            {
                ShowInfo(InfoBarSeverity.Warning, _controller.Loc.Format("Settings_Msg_HotKeyRegisterFailed", display));
                return;
            }

            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_HotKeyUpdated", display));
        });
    }

    /* ---- Portable Filter Preferences ---- */

    private void FilterToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        PatchConfigFireAndForget(new { filters = new { hideBots = HideBotsToggle.IsOn } });
    }

    private void RenderTokenChips(WrapPanel panel, List<string> tokens, bool isInclude)
    {
        panel.Children.Clear();
        if (_controller is null) return;

        if (tokens.Count == 0)
        {
            panel.Children.Add(new TextBlock
            {
                Text = _controller.Loc.Get("Settings_TokensNone"),
                Style = (Style)Application.Current.Resources["SecondaryCaptionTextBlockStyle"],
            });
            return;
        }

        bool editable = !_controller.Snapshot.ConfigStatus.ReadOnly;
        foreach (string token in tokens)
        {
            string captured = token;
            string removeTooltip = _controller.Loc.Format("Settings_RemoveTokenTooltip", captured);
            var btn = new Button
            {
                IsEnabled = editable,
                Padding = new Thickness(10, 3, 8, 3),
                CornerRadius = new CornerRadius(12),
                Content = new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Spacing = 6,
                    Children =
                    {
                        new TextBlock { Text = captured, Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"], VerticalAlignment = VerticalAlignment.Center },
                        new FontIcon { Glyph = "\uE711", FontSize = 12, VerticalAlignment = VerticalAlignment.Center },
                    },
                },
            };
            ToolTipService.SetToolTip(btn, removeTooltip);
            AutomationProperties.SetName(btn, removeTooltip);
            btn.Click += (_, _) => RemoveToken(captured, isInclude);
            panel.Children.Add(btn);
        }
    }

    private void AddIncludeToken_Click(object sender, RoutedEventArgs e)
    {
        AddValidatedToken(IncludeTokenInput, isInclude: true);
    }

    private void AddExcludeToken_Click(object sender, RoutedEventArgs e)
    {
        AddValidatedToken(ExcludeTokenInput, isInclude: false);
    }

    private void IncludeTokenInput_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter)
        {
            e.Handled = true;
            AddValidatedToken(IncludeTokenInput, isInclude: true);
        }
    }

    private void ExcludeTokenInput_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter)
        {
            e.Handled = true;
            AddValidatedToken(ExcludeTokenInput, isInclude: false);
        }
    }

    private void AddValidatedToken(TextBox input, bool isInclude)
    {
        if (_controller is null) return;
        string raw = input.Text.Trim();
        if (string.IsNullOrEmpty(raw)) return;

        try
        {
            List<string> parsedTokens = ForgeCueClient.ParseFilterTokenList(raw);
            if (parsedTokens.Count == 0)
            {
                return;
            }

            ForgeCueConfigDocument current = _controller.Client.GetConfig();
            List<string> updated = isInclude
                ? new List<string>(current.Filters.IncludeSearchTokens)
                : new List<string>(current.Filters.ExcludeSearchTokens);

            var addedTokens = new List<string>(parsedTokens.Count);
            foreach (string canonical in parsedTokens)
            {
                if (!updated.Contains(canonical, StringComparer.OrdinalIgnoreCase))
                {
                    updated.Add(canonical);
                    addedTokens.Add(canonical);
                }
            }

            string displayAdded = addedTokens.Count > 0
                ? string.Join(", ", addedTokens)
                : string.Join(", ", parsedTokens);

            object patch = isInclude
                ? new { filters = new { includeSearchTokens = updated } }
                : new { filters = new { excludeSearchTokens = updated } };

            PatchConfigFireAndForget(patch, onSucceeded: () =>
            {
                if (_controller is null) return;
                input.Text = string.Empty;
                PopulateAll();
                ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_TokenAdded", displayAdded));
            });
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, _controller.LocalizeException(ex));
        }
    }

    private void RemoveToken(string token, bool isInclude)
    {
        if (_controller is null) return;

        try
        {
            ForgeCueConfigDocument current = _controller.Client.GetConfig();
            List<string> updated = isInclude
                ? new List<string>(current.Filters.IncludeSearchTokens)
                : new List<string>(current.Filters.ExcludeSearchTokens);
            updated.RemoveAll(t => string.Equals(t, token, StringComparison.OrdinalIgnoreCase));

            object patch = isInclude
                ? new { filters = new { includeSearchTokens = updated } }
                : new { filters = new { excludeSearchTokens = updated } };

            PatchConfigFireAndForget(patch, onSucceeded: () => PopulateAll());
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, _controller.LocalizeException(ex));
        }
    }
}

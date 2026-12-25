using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Navigation;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage : Page
{
    private AppStateController? _controller;
    private bool _loading;

    public event Action? AddAccountRequested;

    public SettingsPage()
    {
        InitializeComponent();
    }

    public void BindController(AppStateController controller)
    {
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
        }

        _controller = controller;
        _controller.StateChanged += OnStateChanged;
        PopulateAll();
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (e.Parameter is AppStateController controller)
        {
            BindController(controller);
        }
    }

    protected override void OnNavigatedFrom(NavigationEventArgs e)
    {
        base.OnNavigatedFrom(e);
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
        }
    }

    private void OnStateChanged()
    {
        PopulateAll();
    }

    public void SelectTab(string tag)
    {
        SelectorBarItem? item = SettingsSelectorBar.Items
            .OfType<SelectorBarItem>()
            .FirstOrDefault(i => string.Equals(i.Tag as string, tag, StringComparison.OrdinalIgnoreCase));
        if (item is not null)
        {
            SettingsSelectorBar.SelectedItem = item;
        }
    }

    private void PopulateAll()
    {
        if (_controller is null) return;
        _loading = true;
        try
        {
            ForgeCueConfigDocument cfg = _controller.Config;

            SelectComboByTag(ThemeComboBox, cfg.Ui.Theme);
            SelectComboByTag(LanguageComboBox, cfg.Ui.Language ?? string.Empty);
            SelectComboByTag(GroupByComboBox, cfg.Ui.GroupBy);
            SelectComboByTag(OpenLinksComboBox, cfg.Platform.OpenLinks);
            SelectComboByTag(TrayAppearanceComboBox, cfg.Platform.TrayIconAppearance);

            LaunchAtLoginToggle.IsOn = StartupService.IsLaunchAtLoginEnabled();
            FetchIntervalBox.Value = Math.Clamp(cfg.Settings.FetchIntervalMs / 60_000.0, 1.0, 60.0);

            FetchAllToggle.IsOn = cfg.Settings.FetchAllNotifications;
            DetailedEnrichmentToggle.IsOn = cfg.Settings.DetailedNotifications;
            ParticipatingToggle.IsOn = cfg.Settings.Participating;
            FetchReadToggle.IsOn = cfg.Settings.FetchReadNotifications;
            MarkDoneOnOpenToggle.IsOn = cfg.Settings.MarkAsDoneOnOpen;
            MarkDoneOnUnsubscribeToggle.IsOn = cfg.Settings.MarkAsDoneOnUnsubscribe;
            DelayStateToggle.IsOn = cfg.Settings.DelayNotificationState;
            WrapTitleToggle.IsOn = cfg.Ui.WrapNotificationTitle;

            ShowToastsToggle.IsOn = cfg.Platform.ShowNotifications;
            PlaySoundToggle.IsOn = cfg.Platform.PlaySound;
            VolumeSlider.Value = cfg.Platform.NotificationVolume;
            TrayCountToggle.IsOn = cfg.Platform.ShowNotificationsCountInTray;
            HotKeyEnabledToggle.IsOn = cfg.Platform.KeyboardShortcut;
            HotKeyTextBox.Text = cfg.Platform.OpenShortcut;
            KeepOnBlurToggle.IsOn = cfg.Platform.KeepWindowOnBlur;

            HideBotsToggle.IsOn = cfg.Filters.HideBots;
            RenderTokenChips(IncludeTokensPanel, cfg.Filters.IncludeSearchTokens, isInclude: true);
            RenderTokenChips(ExcludeTokensPanel, cfg.Filters.ExcludeSearchTokens, isInclude: false);

            RenderAccountCards();

            try
            {
                ConfigPathText.Text = _controller.Client.GetConfigPath();
            }
            catch
            {
                ConfigPathText.Text = "(in-memory)";
            }
        }
        finally
        {
            _loading = false;
        }
    }

    private static void SelectComboByTag(ComboBox combo, string tag)
    {
        for (int i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem item &&
                string.Equals(item.Tag as string, tag, StringComparison.OrdinalIgnoreCase))
            {
                combo.SelectedIndex = i;
                return;
            }
        }

        if (combo.Items.Count > 0)
        {
            combo.SelectedIndex = 0;
        }
    }

    private void RenderTokenChips(WrapPanel panel, List<string> tokens, bool isInclude)
    {
        panel.Children.Clear();
        if (tokens.Count == 0)
        {
            panel.Children.Add(new TextBlock
            {
                Text = "None configured",
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
                Opacity = 0.65,
            });
            return;
        }

        foreach (string token in tokens)
        {
            string captured = token;
            var btn = new Button
            {
                Padding = new Thickness(8, 3, 6, 3),
                CornerRadius = new CornerRadius(12),
                Content = new StackPanel
                {
                    Orientation = Orientation.Horizontal,
                    Spacing = 6,
                    Children =
                    {
                        new TextBlock { Text = captured, FontSize = 12, VerticalAlignment = VerticalAlignment.Center },
                        new FontIcon { Glyph = "\uE711", FontSize = 10, VerticalAlignment = VerticalAlignment.Center },
                    },
                },
            };
            btn.Click += (_, _) => RemoveToken(captured, isInclude);
            panel.Children.Add(btn);
        }
    }

    private void RenderAccountCards()
    {
        AccountsCardsPanel.Children.Clear();
        if (_controller is null) return;

        List<CabiAccount> accounts = _controller.Snapshot.Accounts;
        AccountsSummaryText.Text = accounts.Count == 0
            ? "No accounts connected yet."
            : $"{accounts.Count} connected source(s) across {accounts.Select(a => a.Forge).Distinct().Count()} provider(s).";

        foreach (CabiAccount acct in accounts)
        {
            CabiAccount captured = acct;
            string providerName = NotificationItemViewModel.FormatProviderName(acct.Forge);
            string primaryTag = acct.IsPrimary ? " · Primary" : string.Empty;
            string scopeHint = string.Empty;
            if (acct.ScopeStatus.Applicable && (!acct.ScopeStatus.HasRequired || !acct.ScopeStatus.HasRecommended))
            {
                var missing = acct.ScopeStatus.MissingRequired.Concat(acct.ScopeStatus.MissingRecommended).ToList();
                string cliHint = acct.ScopeStatus.ExternallyManagedCli
                    ? $" — Run: gh auth refresh -h {acct.Hostname} -s {string.Join(',', missing)}"
                    : string.Empty;
                scopeHint = $" · Missing scopes: {string.Join(", ", missing)}{cliHint}";
            }

            var expander = new SettingsExpander
            {
                Header = $"{providerName} — @{acct.Login}{primaryTag}",
                Description = $"{acct.Hostname} · {acct.MethodCompact} · Done: {acct.Capabilities.DoneSemantics}{scopeHint}",
                HeaderIcon = new FontIcon { Glyph = "\uE77B" },
                IsExpanded = accounts.Count <= 3,
            };

            // Delivery policy: Include in Badge
            var badgeToggle = new ToggleSwitch { IsOn = acct.IncludeInBadge };
            badgeToggle.Toggled += async (_, _) =>
            {
                if (_loading) return;
                await SaveDeliveryPolicyAsync(captured.Id, badgeToggle.IsOn, captured.NotifyOs, captured.MinNotifyUrgency);
            };
            expander.Items.Add(new SettingsCard
            {
                Header = "Include in unread badge count",
                Content = badgeToggle,
            });

            // Delivery policy: OS Notifications
            var notifyToggle = new ToggleSwitch { IsOn = acct.NotifyOs };
            notifyToggle.Toggled += async (_, _) =>
            {
                if (_loading) return;
                await SaveDeliveryPolicyAsync(captured.Id, captured.IncludeInBadge, notifyToggle.IsOn, captured.MinNotifyUrgency);
            };
            expander.Items.Add(new SettingsCard
            {
                Header = "Show Windows notifications",
                Content = notifyToggle,
            });

            // Delivery policy: Minimum Urgency
            var urgencyCombo = new ComboBox { MinWidth = 150 };
            urgencyCombo.Items.Add(new ComboBoxItem { Content = "Any urgency", Tag = "" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = "Low+", Tag = "low" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = "Normal+", Tag = "normal" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = "High+", Tag = "high" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = "Urgent only", Tag = "urgent" });
            SelectComboByTag(urgencyCombo, acct.MinNotifyUrgency ?? string.Empty);
            urgencyCombo.SelectionChanged += async (_, _) =>
            {
                if (_loading) return;
                string? minU = (urgencyCombo.SelectedItem as ComboBoxItem)?.Tag as string;
                await SaveDeliveryPolicyAsync(
                    captured.Id,
                    captured.IncludeInBadge,
                    captured.NotifyOs,
                    string.IsNullOrWhiteSpace(minU) ? null : minU);
            };
            expander.Items.Add(new SettingsCard
            {
                Header = "Minimum notification urgency",
                Content = urgencyCombo,
            });

            // Actions & Web Shortcuts row
            var actionPanel = new WrapPanel { HorizontalSpacing = 8, VerticalSpacing = 6 };

            if (!acct.IsPrimary)
            {
                var setPrimaryBtn = new Button { Content = "Set Primary" };
                setPrimaryBtn.Click += async (_, _) =>
                {
                    await _controller.Client.SetPrimaryAccountAsync(captured.Id);
                    _controller.ReloadFromEngine();
                };
                actionPanel.Children.Add(setPrimaryBtn);
            }

            var refreshMetaBtn = new Button { Content = "Refresh Metadata" };
            refreshMetaBtn.Click += async (_, _) =>
            {
                try
                {
                    await _controller.Client.RefreshAccountMetadataAsync(captured.Id);
                    _controller.ReloadFromEngine();
                    ShowInfo(InfoBarSeverity.Success, "Account metadata refreshed.");
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            actionPanel.Children.Add(refreshMetaBtn);

            var resetPolicyBtn = new Button { Content = "Reset Policy" };
            resetPolicyBtn.Click += async (_, _) =>
            {
                await _controller.Client.ResetAccountDeliveryPolicyAsync(captured.Id);
                _controller.ReloadFromEngine();
            };
            actionPanel.Children.Add(resetPolicyBtn);

            try
            {
                CabiAccountWebUrls urls = _controller.Client.GetAccountWebUrls(acct.Id);
                if (!string.IsNullOrWhiteSpace(urls.Notifications))
                {
                    var webNotifBtn = new Button { Content = "Web Inbox" };
                    webNotifBtn.Click += (_, _) => AppStateController.OpenExternalUrl(urls.Notifications);
                    actionPanel.Children.Add(webNotifBtn);
                }
                if (!string.IsNullOrWhiteSpace(urls.Settings))
                {
                    var webSettingsBtn = new Button { Content = "Token Settings" };
                    webSettingsBtn.Click += (_, _) => AppStateController.OpenExternalUrl(urls.Settings);
                    actionPanel.Children.Add(webSettingsBtn);
                }
            }
            catch
            {
                // Ignore if web URLs unavailable.
            }

            var removeBtn = new Button { Content = "Remove" };
            removeBtn.Click += async (_, _) =>
            {
                await _controller.Client.RemoveAccountAsync(captured.Id);
                _controller.ReloadFromEngine();
            };
            actionPanel.Children.Add(removeBtn);

            expander.Items.Add(new SettingsCard
            {
                Header = "Account actions & shortcuts",
                Content = actionPanel,
            });

            AccountsCardsPanel.Children.Add(expander);
        }
    }

    private async Task SaveDeliveryPolicyAsync(
        string accountId,
        bool includeInBadge,
        bool notifyOs,
        string? minNotifyUrgency)
    {
        if (_controller is null) return;
        try
        {
            await _controller.Client.SetAccountDeliveryPolicyAsync(new SetDeliveryPolicyRequest
            {
                AccountId = accountId,
                IncludeInBadge = includeInBadge,
                NotifyOs = notifyOs,
                MinNotifyUrgency = minNotifyUrgency,
            });
            _controller.ReloadFromEngine();
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void SaveCurrentConfig(Action<ForgeCueConfigDocument> mutate)
    {
        if (_controller is null || _loading) return;
        try
        {
            ForgeCueConfigDocument cfg = _controller.Client.GetConfig();
            mutate(cfg);
            _controller.SaveConfig(cfg);
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void ShowInfo(InfoBarSeverity severity, string message)
    {
        SettingsInfoBar.Severity = severity;
        SettingsInfoBar.Message = message;
        SettingsInfoBar.IsOpen = true;
    }

    /* ---- Event Handlers ---- */

    private void SettingsSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        string tag = (sender.SelectedItem as SelectorBarItem)?.Tag as string ?? "general";
        GeneralSection.Visibility = tag == "general" ? Visibility.Visible : Visibility.Collapsed;
        NotificationsSection.Visibility = tag == "notifications" ? Visibility.Visible : Visibility.Collapsed;
        FiltersSection.Visibility = tag == "filters" ? Visibility.Visible : Visibility.Collapsed;
        AccountsSection.Visibility = tag == "accounts" ? Visibility.Visible : Visibility.Collapsed;
        AdvancedSection.Visibility = tag == "advanced" ? Visibility.Visible : Visibility.Collapsed;
    }

    private void GeneralSetting_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg =>
        {
            if ((ThemeComboBox.SelectedItem as ComboBoxItem)?.Tag is string theme)
            {
                cfg.Ui.Theme = theme;
            }
            if ((LanguageComboBox.SelectedItem as ComboBoxItem)?.Tag is string lang)
            {
                cfg.Ui.Language = string.IsNullOrWhiteSpace(lang) ? null : lang;
            }
            if ((GroupByComboBox.SelectedItem as ComboBoxItem)?.Tag is string gb)
            {
                cfg.Ui.GroupBy = gb;
            }
            if ((OpenLinksComboBox.SelectedItem as ComboBoxItem)?.Tag is string openPref)
            {
                cfg.Platform.OpenLinks = openPref;
            }
        });
    }

    private void FetchIntervalBox_ValueChanged(NumberBox sender, NumberBoxValueChangedEventArgs args)
    {
        if (_loading || double.IsNaN(args.NewValue)) return;
        ulong mins = (ulong)Math.Clamp(Math.Round(args.NewValue), 1, 60);
        SaveCurrentConfig(cfg => cfg.Settings.FetchIntervalMs = mins * 60_000UL);
    }

    private void LaunchAtLoginToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        StartupService.SetLaunchAtLogin(LaunchAtLoginToggle.IsOn);
    }

    private void GeneralToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg =>
        {
            cfg.Settings.FetchAllNotifications = FetchAllToggle.IsOn;
            cfg.Settings.DetailedNotifications = DetailedEnrichmentToggle.IsOn;
            cfg.Settings.Participating = ParticipatingToggle.IsOn;
            cfg.Settings.FetchReadNotifications = FetchReadToggle.IsOn;
            cfg.Settings.MarkAsDoneOnOpen = MarkDoneOnOpenToggle.IsOn;
            cfg.Settings.MarkAsDoneOnUnsubscribe = MarkDoneOnUnsubscribeToggle.IsOn;
            cfg.Settings.DelayNotificationState = DelayStateToggle.IsOn;
            cfg.Ui.WrapNotificationTitle = WrapTitleToggle.IsOn;
        });
    }

    private void PlatformToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg =>
        {
            cfg.Platform.ShowNotifications = ShowToastsToggle.IsOn;
            cfg.Platform.PlaySound = PlaySoundToggle.IsOn;
            cfg.Platform.ShowNotificationsCountInTray = TrayCountToggle.IsOn;
            cfg.Platform.KeyboardShortcut = HotKeyEnabledToggle.IsOn;
            cfg.Platform.KeepWindowOnBlur = KeepOnBlurToggle.IsOn;
        });
    }

    private void PlatformSetting_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg =>
        {
            if ((TrayAppearanceComboBox.SelectedItem as ComboBoxItem)?.Tag is string appearance)
            {
                cfg.Platform.TrayIconAppearance = appearance;
            }
        });
    }

    private void VolumeSlider_ValueChanged(object sender, Microsoft.UI.Xaml.Controls.Primitives.RangeBaseValueChangedEventArgs e)
    {
        if (_loading) return;
        byte vol = (byte)Math.Clamp((int)Math.Round(e.NewValue), 0, 100);
        SaveCurrentConfig(cfg => cfg.Platform.NotificationVolume = vol);
    }

    private void ApplyHotKey_Click(object sender, RoutedEventArgs e)
    {
        string raw = HotKeyTextBox.Text.Trim();
        SaveCurrentConfig(cfg => cfg.Platform.OpenShortcut = raw);
        ShowInfo(InfoBarSeverity.Success, $"Global shortcut updated to {raw}.");
    }

    private void FilterToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg => cfg.Filters.HideBots = HideBotsToggle.IsOn);
    }

    private void AddIncludeToken_Click(object sender, RoutedEventArgs e)
    {
        AddValidatedToken(IncludeTokenInput, isInclude: true);
    }

    private void AddExcludeToken_Click(object sender, RoutedEventArgs e)
    {
        AddValidatedToken(ExcludeTokenInput, isInclude: false);
    }

    private void AddValidatedToken(TextBox input, bool isInclude)
    {
        if (_controller is null) return;
        string raw = input.Text.Trim();
        if (string.IsNullOrEmpty(raw)) return;

        try
        {
            string canonical = _controller.Client.ValidateSearchToken(raw);
            SaveCurrentConfig(cfg =>
            {
                List<string> list = isInclude ? cfg.Filters.IncludeSearchTokens : cfg.Filters.ExcludeSearchTokens;
                if (!list.Contains(canonical, StringComparer.OrdinalIgnoreCase))
                {
                    list.Add(canonical);
                }
            });
            input.Text = string.Empty;
            PopulateAll();
            ShowInfo(InfoBarSeverity.Success, $"Added filter token '{canonical}'.");
        }
        catch (ForgeCueException ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void RemoveToken(string token, bool isInclude)
    {
        SaveCurrentConfig(cfg =>
        {
            List<string> list = isInclude ? cfg.Filters.IncludeSearchTokens : cfg.Filters.ExcludeSearchTokens;
            list.RemoveAll(t => string.Equals(t, token, StringComparison.OrdinalIgnoreCase));
        });
        PopulateAll();
    }

    private void AccountsAddButton_Click(object sender, RoutedEventArgs e)
    {
        AddAccountRequested?.Invoke();
    }

    private void ReloadConfig_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        _controller.Client.ReloadConfig();
        _controller.ReloadFromEngine();
        ShowInfo(InfoBarSeverity.Success, "Configuration reloaded from disk.");
    }

    private void RunConfigCheck_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        try
        {
            CabiConfigCheckReport report = _controller.Client.CheckConfigStrict();
            if (report.Valid)
            {
                ShowInfo(InfoBarSeverity.Success, $"Configuration at {report.Path} is valid.");
            }
            else
            {
                string detail = string.IsNullOrWhiteSpace(report.Detail)
                    ? (report.Error ?? "Invalid configuration")
                    : $"{report.Error}: {report.Detail}";
                ShowInfo(InfoBarSeverity.Warning, detail);
            }
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void ImportGitify_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        string path = GitifyImportPathBox.Text.Trim();
        if (string.IsNullOrEmpty(path)) return;

        try
        {
            List<string> warnings = _controller.Client.ImportGitifyConfig(path);
            _controller.ReloadFromEngine();
            string summary = warnings.Count == 0
                ? "Gitify configuration imported cleanly."
                : $"Imported with notes: {string.Join("; ", warnings)}";
            ShowInfo(InfoBarSeverity.Success, summary);
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void ResetSettings_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        _controller.Client.ResetSettings();
        _controller.ReloadFromEngine();
        ShowInfo(InfoBarSeverity.Success, "Settings reset to defaults (accounts and filters preserved).");
    }

    private void ResetConfigFile_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        _controller.Client.ResetConfigFile();
        _controller.ReloadFromEngine();
        ShowInfo(InfoBarSeverity.Success, "Configuration file reset to factory defaults.");
    }

    private async void FullReset_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            RequestedTheme = ActualTheme,
            Title = _controller.Loc.Get("Confirm_FullResetTitle"),
            Content = _controller.Loc.Get("Confirm_FullResetBody"),
            PrimaryButtonText = "Full Reset",
            CloseButtonText = _controller.Loc.Get("Action_Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };

        ContentDialogResult res = await dialog.ShowAsync();
        if (res == ContentDialogResult.Primary)
        {
            await _controller.Client.FullResetAsync();
            _controller.ReloadFromEngine();
            ShowInfo(InfoBarSeverity.Informational, "All accounts, cache, and settings were cleared.");
        }
    }
}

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

    public void RefreshLocalizedView()
    {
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

    private void ApplyLocalization()
    {
        if (_controller is null) return;
        LocalizationService loc = _controller.Loc;

        string onText = loc.Get("Toggle_On");
        string offText = loc.Get("Toggle_Off");

        // Header & SelectorBar tabs
        SettingsHeaderText.Text = loc.Get("Settings_Title");
        GeneralTabItem.Text = loc.Get("Settings_General");
        NotificationsTabItem.Text = loc.Get("Settings_Notifications");
        FiltersTabItem.Text = loc.Get("Settings_Filters");
        AccountsTabItem.Text = loc.Get("Settings_Accounts");
        AdvancedTabItem.Text = loc.Get("Settings_Advanced");

        // General section
        SecAppearanceText.Text = loc.Get("Settings_Sec_Appearance");
        ThemeCardHeaderText.Text = loc.Get("Settings_Theme_Header");
        ThemeCardDescriptionText.Text = loc.Get("Settings_Theme_Desc");
        ThemeCardLabelSystem.Text = loc.Get("Theme_SystemShort");
        ThemeCardLabelLight.Text = loc.Get("Theme_Light");
        ThemeCardLabelDark.Text = loc.Get("Theme_Dark");
        ThemeCardLabelDarkDimmed.Text = loc.Get("Theme_DarkDimmed");
        ToolTipService.SetToolTip(ThemeButtonSystem, loc.Get("Theme_System"));
        ToolTipService.SetToolTip(ThemeButtonLight, loc.Get("Theme_Light"));
        ToolTipService.SetToolTip(ThemeButtonDark, loc.Get("Theme_Dark"));
        ToolTipService.SetToolTip(ThemeButtonDarkDimmed, loc.Get("Theme_DarkDimmed"));

        LanguageSettingsCard.Header = loc.Get("Settings_Lang_Header");
        LanguageSettingsCard.Description = loc.Get("Settings_Lang_Desc");
        LangSystemItem.Content = loc.Get("Lang_System");

        StartupSettingsCard.Header = loc.Get("Settings_Startup_Header");
        StartupSettingsCard.Description = loc.Get("Settings_Startup_Desc");

        SecInboxSyncText.Text = loc.Get("Settings_Sec_InboxSync");
        GroupBySettingsCard.Header = loc.Get("Settings_GroupBy_Header");
        GroupBySettingsCard.Description = loc.Get("Settings_GroupBy_Desc");
        GroupRepoComboItem.Content = loc.Get("Group_Repository");
        GroupDateComboItem.Content = loc.Get("Group_Date");
        GroupAccountComboItem.Content = loc.Get("Group_Account");
        GroupCategoryComboItem.Content = loc.Get("Group_Category");
        GroupUrgencyComboItem.Content = loc.Get("Group_Urgency");

        IntervalSettingsCard.Header = loc.Get("Settings_Interval_Header");
        IntervalSettingsCard.Description = loc.Get("Settings_Interval_Desc");

        OpenLinksSettingsCard.Header = loc.Get("Settings_OpenLinks_Header");
        OpenLinksSettingsCard.Description = loc.Get("Settings_OpenLinks_Desc");
        OpenLinksForegroundItem.Content = loc.Get("OpenLinks_Foreground");
        OpenLinksBackgroundItem.Content = loc.Get("OpenLinks_Background");

        SyncTriageExpander.Header = loc.Get("Settings_SyncTriage_Header");
        SyncTriageExpander.Description = loc.Get("Settings_SyncTriage_Desc");
        FetchAllCard.Header = loc.Get("Settings_FetchAll_Header");
        FetchAllCard.Description = loc.Get("Settings_FetchAll_Desc");
        DetailedEnrichmentCard.Header = loc.Get("Settings_Enrich_Header");
        DetailedEnrichmentCard.Description = loc.Get("Settings_Enrich_Desc");
        ParticipatingCard.Header = loc.Get("Settings_Participating_Header");
        ParticipatingCard.Description = loc.Get("Settings_Participating_Desc");
        FetchReadCard.Header = loc.Get("Settings_FetchRead_Header");
        FetchReadCard.Description = loc.Get("Settings_FetchRead_Desc");
        MarkDoneOnOpenCard.Header = loc.Get("Settings_MarkDoneOpen_Header");
        MarkDoneOnOpenCard.Description = loc.Get("Settings_MarkDoneOpen_Desc");
        MarkDoneOnUnsubCard.Header = loc.Get("Settings_MarkDoneUnsub_Header");
        MarkDoneOnUnsubCard.Description = loc.Get("Settings_MarkDoneUnsub_Desc");
        DelayStateCard.Header = loc.Get("Settings_DelayState_Header");
        DelayStateCard.Description = loc.Get("Settings_DelayState_Desc");
        WrapTitleCard.Header = loc.Get("Settings_WrapTitle_Header");
        WrapTitleCard.Description = loc.Get("Settings_WrapTitle_Desc");

        // About section
        SecAboutText.Text = loc.Get("Settings_Sec_About");
        AboutExpander.Header = loc.Get("Settings_About_Header");
        AboutExpander.Description = loc.Get("Settings_About_Desc");
        AboutVersionText.Text = loc.Get("Settings_About_Version");
        AboutCoreCard.Header = loc.Get("Settings_About_CoreHeader");
        AboutCoreCard.Description = loc.Get("Settings_About_CoreDesc");
        try
        {
            AboutCoreVersionText.Text = $"v{ForgeCueClient.ContractVersion}";
        }
        catch
        {
            AboutCoreVersionText.Text = "v0.6.0";
        }

        // Notifications section
        SecWinNotifText.Text = loc.Get("Settings_Sec_WinNotif");
        ShowToastsCard.Header = loc.Get("Settings_ShowToasts_Header");
        ShowToastsCard.Description = loc.Get("Settings_ShowToasts_Desc");
        SoundExpander.Header = loc.Get("Settings_Sound_Header");
        SoundExpander.Description = loc.Get("Settings_Sound_Desc");
        VolumeCard.Header = loc.Get("Settings_Volume_Header");
        TrayCountCard.Header = loc.Get("Settings_TrayCount_Header");
        TrayCountCard.Description = loc.Get("Settings_TrayCount_Desc");
        TrayAppearanceCard.Header = loc.Get("Settings_TrayAppearance_Header");
        TrayAppearanceCard.Description = loc.Get("Settings_TrayAppearance_Desc");
        TrayAutoItem.Content = loc.Get("TrayAppearance_Auto");
        TrayLightItem.Content = loc.Get("Theme_Light");
        TrayDarkItem.Content = loc.Get("Theme_Dark");
        HotKeyExpander.Header = loc.Get("Settings_HotKey_Header");
        HotKeyExpander.Description = loc.Get("Settings_HotKey_Desc");
        HotKeyAccelCard.Header = loc.Get("Settings_HotKeyAccel_Header");
        HotKeyAccelCard.Description = loc.Get("Settings_HotKeyAccel_Desc");
        ApplyHotKeyButton.Content = loc.Get("Action_Apply");
        KeepOnBlurCard.Header = loc.Get("Settings_KeepOnBlur_Header");
        KeepOnBlurCard.Description = loc.Get("Settings_KeepOnBlur_Desc");

        // Filters section
        SecFiltersText.Text = loc.Get("Settings_Sec_Filters");
        HideBotsCard.Header = loc.Get("Settings_HideBots_Header");
        HideBotsCard.Description = loc.Get("Settings_HideBots_Desc");
        IncludeTokensExpander.Header = loc.Get("Settings_IncludeTokens_Header");
        IncludeTokensExpander.Description = loc.Get("Settings_IncludeTokens_Desc");
        AddIncludeCard.Header = loc.Get("Settings_AddInclude_Header");
        IncludeTokenInput.PlaceholderText = loc.Get("Settings_AddInclude_Placeholder");
        AddIncludeButton.Content = loc.Get("Action_Add");
        ActiveIncludeCard.Header = loc.Get("Settings_ActiveInclude_Header");
        ExcludeTokensExpander.Header = loc.Get("Settings_ExcludeTokens_Header");
        ExcludeTokensExpander.Description = loc.Get("Settings_ExcludeTokens_Desc");
        AddExcludeCard.Header = loc.Get("Settings_AddExclude_Header");
        ExcludeTokenInput.PlaceholderText = loc.Get("Settings_AddExclude_Placeholder");
        AddExcludeButton.Content = loc.Get("Action_Add");
        ActiveExcludeCard.Header = loc.Get("Settings_ActiveExclude_Header");

        // Accounts section
        SecAccountsText.Text = loc.Get("Settings_Sec_Accounts");
        AccountsAddButtonText.Text = loc.Get("Nav_AddAccount");

        // Advanced section
        SecMaintenanceText.Text = loc.Get("Settings_Sec_Maintenance");
        ConfigFileCard.Header = loc.Get("Settings_ConfigFile_Header");
        ConfigFileCard.Description = loc.Get("Settings_ConfigFile_Desc");
        ReloadConfigButton.Content = loc.Get("Action_Reload");
        ConfigCheckCard.Header = loc.Get("Settings_ConfigCheck_Header");
        ConfigCheckCard.Description = loc.Get("Settings_ConfigCheck_Desc");
        RunConfigCheckButton.Content = loc.Get("Action_RunCheck");
        ImportGitifyCard.Header = loc.Get("Settings_ImportGitify_Header");
        ImportGitifyCard.Description = loc.Get("Settings_ImportGitify_Desc");
        ImportGitifyButton.Content = loc.Get("Action_Import");
        ResetForgeCueExpander.Header = loc.Get("Settings_Reset_Header");
        ResetForgeCueExpander.Description = loc.Get("Settings_Reset_Desc");
        ResetSettingsCard.Header = loc.Get("Settings_ResetSettings_Header");
        ResetSettingsCard.Description = loc.Get("Settings_ResetSettings_Desc");
        ResetSettingsButton.Content = loc.Get("Action_ResetSettings");
        ResetConfigFileCard.Header = loc.Get("Settings_ResetConfig_Header");
        ResetConfigFileCard.Description = loc.Get("Settings_ResetConfig_Desc");
        ResetConfigFileButton.Content = loc.Get("Action_ResetConfigFile");
        FullResetCard.Header = loc.Get("Settings_FullReset_Header");
        FullResetCard.Description = loc.Get("Settings_FullReset_Desc");
        FullResetButton.Content = loc.Get("Action_FullReset");

        // Explicit localized On/Off labels on EVERY ToggleSwitch (prevents host OS locale bleed!)
        ToggleSwitch[] allToggles =
        [
            LaunchAtLoginToggle,
            FetchAllToggle,
            DetailedEnrichmentToggle,
            ParticipatingToggle,
            FetchReadToggle,
            MarkDoneOnOpenToggle,
            MarkDoneOnUnsubscribeToggle,
            DelayStateToggle,
            WrapTitleToggle,
            ShowToastsToggle,
            PlaySoundToggle,
            TrayCountToggle,
            HotKeyEnabledToggle,
            KeepOnBlurToggle,
            HideBotsToggle,
        ];
        foreach (ToggleSwitch ts in allToggles)
        {
            ts.OnContent = onText;
            ts.OffContent = offText;
        }
    }

    private void PopulateAll()
    {
        if (_controller is null) return;
        _loading = true;
        try
        {
            ApplyLocalization();
            ForgeCueConfigDocument cfg = _controller.Config;

            UpdateThemeCardsSelection(cfg.Ui.Theme);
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

            UpdateSyncTriageSummary(cfg);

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

    private static void SelectComboByTag(ComboBox combo, string tag)
    {
        for (int i = 0; i < combo.Items.Count; i++)
        {
            if (combo.Items[i] is ComboBoxItem item &&
                string.Equals(item.Tag as string, tag, StringComparison.OrdinalIgnoreCase))
            {
                if (combo.SelectedIndex == i)
                {
                    combo.SelectedIndex = -1;
                }
                combo.SelectedIndex = i;
                return;
            }
        }

        if (combo.Items.Count > 0)
        {
            combo.SelectedIndex = -1;
            combo.SelectedIndex = 0;
        }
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
            btn.Click += (_, _) => RemoveToken(captured, isInclude);
            panel.Children.Add(btn);
        }
    }

    private void RenderAccountCards()
    {
        AccountsCardsPanel.Children.Clear();
        if (_controller is null) return;

        LocalizationService loc = _controller.Loc;
        string onText = loc.Get("Toggle_On");
        string offText = loc.Get("Toggle_Off");

        List<CabiAccount> accounts = _controller.Snapshot.Accounts;
        AccountsSummaryText.Text = accounts.Count == 0
            ? loc.Get("Settings_Accounts_Empty")
            : loc.Format("Settings_Accounts_Summary", accounts.Count, accounts.Select(a => a.Forge).Distinct().Count());

        foreach (CabiAccount acct in accounts)
        {
            CabiAccount captured = acct;
            string providerName = NotificationItemViewModel.FormatProviderName(acct.Forge);
            string primaryTag = acct.IsPrimary ? loc.Get("Settings_Account_PrimaryTag") : string.Empty;
            string cleanHost = FluentIconHelper.SanitizeHostnameForDisplay(acct.Hostname, acct.Forge);
            string scopeHint = string.Empty;
            if (acct.ScopeStatus.Applicable && (!acct.ScopeStatus.HasRequired || !acct.ScopeStatus.HasRecommended))
            {
                var missing = acct.ScopeStatus.MissingRequired.Concat(acct.ScopeStatus.MissingRecommended).ToList();
                string cliHint = acct.ScopeStatus.ExternallyManagedCli
                    ? $" — gh auth refresh -h {cleanHost} -s {string.Join(',', missing)}"
                    : string.Empty;
                scopeHint = $" · {string.Join(", ", missing)}{cliHint}";
            }

            var expander = new SettingsExpander
            {
                Header = $"{providerName} — @{acct.Login}{primaryTag}",
                Description = $"{cleanHost} · {acct.MethodCompact}{scopeHint}",
                HeaderIcon = FluentIconHelper.CreateProviderIconElement(acct.Forge, string.Empty),
                IsExpanded = accounts.Count <= 2,
            };

            // Delivery policy: Include in Badge
            var badgeToggle = new ToggleSwitch { IsOn = acct.IncludeInBadge, OnContent = onText, OffContent = offText };
            badgeToggle.Toggled += async (_, _) =>
            {
                if (_loading) return;
                await SaveDeliveryPolicyAsync(captured.Id, badgeToggle.IsOn, captured.NotifyOs, captured.MinNotifyUrgency);
            };
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_IncludeBadge"),
                Content = badgeToggle,
            });

            // Delivery policy: OS Notifications
            var notifyToggle = new ToggleSwitch { IsOn = acct.NotifyOs, OnContent = onText, OffContent = offText };
            notifyToggle.Toggled += async (_, _) =>
            {
                if (_loading) return;
                await SaveDeliveryPolicyAsync(captured.Id, captured.IncludeInBadge, notifyToggle.IsOn, captured.MinNotifyUrgency);
            };
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_ShowNotif"),
                Content = notifyToggle,
            });

            // Delivery policy: Minimum Urgency
            var urgencyCombo = new ComboBox { MinWidth = 160 };
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_Any"), Tag = "" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_LowPlus"), Tag = "low" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_NormalPlus"), Tag = "normal" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_HighPlus"), Tag = "high" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_UrgentOnly"), Tag = "urgent" });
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
                Header = loc.Get("Settings_Account_MinUrgency"),
                Content = urgencyCombo,
            });

            // Actions & Web Shortcuts row
            var actionPanel = new WrapPanel { HorizontalSpacing = 8, VerticalSpacing = 6 };

            if (!acct.IsPrimary)
            {
                var setPrimaryBtn = new Button { Content = loc.Get("Action_SetPrimary") };
                setPrimaryBtn.Click += async (_, _) =>
                {
                    await _controller.Client.SetPrimaryAccountAsync(captured.Id);
                    _controller.ReloadFromEngine();
                };
                actionPanel.Children.Add(setPrimaryBtn);
            }

            var refreshMetaBtn = new Button { Content = loc.Get("Action_RefreshMetadata") };
            refreshMetaBtn.Click += async (_, _) =>
            {
                try
                {
                    await _controller.Client.RefreshAccountMetadataAsync(captured.Id);
                    _controller.ReloadFromEngine();
                    ShowInfo(InfoBarSeverity.Success, loc.Get("Settings_Msg_MetaRefreshed"));
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            actionPanel.Children.Add(refreshMetaBtn);

            var resetPolicyBtn = new Button { Content = loc.Get("Action_ResetPolicy") };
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
                    var webNotifBtn = new Button { Content = loc.Get("Action_WebInbox") };
                    webNotifBtn.Click += (_, _) => AppStateController.OpenExternalUrl(urls.Notifications);
                    actionPanel.Children.Add(webNotifBtn);
                }
                if (!string.IsNullOrWhiteSpace(urls.Settings))
                {
                    var webSettingsBtn = new Button { Content = loc.Get("Action_TokenSettings") };
                    webSettingsBtn.Click += (_, _) => AppStateController.OpenExternalUrl(urls.Settings);
                    actionPanel.Children.Add(webSettingsBtn);
                }
            }
            catch
            {
                // Ignore if web URLs unavailable.
            }

            var removeBtn = new Button { Content = loc.Get("Action_Remove") };
            removeBtn.Click += async (_, _) =>
            {
                await _controller.Client.RemoveAccountAsync(captured.Id);
                _controller.ReloadFromEngine();
            };
            actionPanel.Children.Add(removeBtn);

            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_Actions"),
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

    private void UpdateThemeCardsSelection(string? themeSlug)
    {
        string normalized = (themeSlug ?? "SYSTEM").Trim().ToUpperInvariant() switch
        {
            "LIGHT" or "LIGHT_COLORBLIND" or "LIGHT_TRITANOPIA" => "LIGHT",
            "DARK" or "DARK_COLORBLIND" or "DARK_TRITANOPIA" => "DARK",
            "DARK_DIMMED" => "DARK_DIMMED",
            _ => "SYSTEM",
        };

        SetThemeCardActive(ThemeActiveRingSystem, ThemeCardLabelSystem, normalized == "SYSTEM");
        SetThemeCardActive(ThemeActiveRingLight, ThemeCardLabelLight, normalized == "LIGHT");
        SetThemeCardActive(ThemeActiveRingDark, ThemeCardLabelDark, normalized == "DARK");
        SetThemeCardActive(ThemeActiveRingDarkDimmed, ThemeCardLabelDarkDimmed, normalized == "DARK_DIMMED");
    }

    private static void SetThemeCardActive(Border ring, TextBlock label, bool isActive)
    {
        ring.Visibility = isActive ? Visibility.Visible : Visibility.Collapsed;
        label.FontWeight = isActive
            ? Microsoft.UI.Text.FontWeights.SemiBold
            : Microsoft.UI.Text.FontWeights.Normal;
    }

    private void ThemeCardButton_Click(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        if (sender is FrameworkElement { Tag: string themeSlug })
        {
            UpdateThemeCardsSelection(themeSlug);
            SaveCurrentConfig(cfg => cfg.Ui.Theme = themeSlug);
        }
    }

    private void GeneralSetting_Changed(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg =>
        {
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
        if (_controller is null) return;
        string raw = HotKeyTextBox.Text.Trim();
        SaveCurrentConfig(cfg => cfg.Platform.OpenShortcut = raw);
        ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_HotKeyUpdated", raw));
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
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_TokenAdded", canonical));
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
        ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_ConfigReloaded"));
    }

    private void RunConfigCheck_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        try
        {
            CabiConfigCheckReport report = _controller.Client.CheckConfigStrict();
            if (report.Valid)
            {
                ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_ConfigValid", report.Path));
            }
            else
            {
                string detail = string.IsNullOrWhiteSpace(report.Detail)
                    ? (report.Error ?? _controller.Loc.Get("Banner_ConfigWarningTitle"))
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
                ? _controller.Loc.Get("Settings_Msg_GitifyImported")
                : _controller.Loc.Format("Settings_Msg_GitifyImportedNotes", string.Join("; ", warnings));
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
        ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_SettingsReset"));
    }

    private void ResetConfigFile_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        _controller.Client.ResetConfigFile();
        _controller.ReloadFromEngine();
        ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_ConfigReset"));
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
            PrimaryButtonText = _controller.Loc.Get("Action_FullResetConfirm"),
            CloseButtonText = _controller.Loc.Get("Action_Cancel"),
            DefaultButton = ContentDialogButton.Close,
        };

        ContentDialogResult res = await dialog.ShowAsync();
        if (res == ContentDialogResult.Primary)
        {
            await _controller.Client.FullResetAsync();
            _controller.ReloadFromEngine();
            ShowInfo(InfoBarSeverity.Informational, _controller.Loc.Get("Settings_Msg_FullResetDone"));
        }
    }
}

using System.Text;
using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Dispatching;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.System;
using Windows.UI;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage : Page
{
    private AppStateController? _controller;
    private UpdateService? _updateService;
    private nint _ownerHwnd;
    private bool _loading;
    private string? _lastAppliedLanguage;
    private bool _languageItemsPopulated;
    private string? _lastAccountsSignature;
    private string? _lastIncludeTokensSignature;
    private string? _lastExcludeTokensSignature;
    private bool _darkDimmedApplied;

    public event Action? AddAccountRequested;
    public event Func<bool, int, bool>? TestNotificationRequested;

    public SettingsPage()
    {
        InitializeComponent();
    }

    public void BindOwnerWindow(nint hwnd)
    {
        _ownerHwnd = hwnd;
    }

    public void ApplyDarkDimmedSurface(bool isDarkDimmed)
    {
        bool effectiveDimmed = isDarkDimmed && !FluentIconHelper.IsHighContrast();
        if (effectiveDimmed == _darkDimmedApplied)
        {
            return;
        }

        _darkDimmedApplied = effectiveDimmed;
        if (effectiveDimmed)
        {
            foreach ((string key, Color color) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                Resources[key] = new SolidColorBrush(color);
            }
            // Expanded SettingsExpander ToggleButton falls back to ToggleButtonBackground in Checked state.
            Resources["ToggleButtonBackground"] = new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B));
            Resources["ToggleButtonBackgroundPointerOver"] = new SolidColorBrush(Color.FromArgb(255, 0x32, 0x39, 0x42));
            Resources["ToggleButtonBackgroundPressed"] = new SolidColorBrush(Color.FromArgb(255, 0x28, 0x2E, 0x36));
            Resources["ToggleButtonBackgroundChecked"] = new SolidColorBrush(Color.FromArgb(255, 0x2D, 0x33, 0x3B));
            Resources["ToggleButtonBackgroundCheckedPointerOver"] = new SolidColorBrush(Color.FromArgb(255, 0x32, 0x39, 0x42));
            Resources["ToggleButtonBackgroundCheckedPressed"] = new SolidColorBrush(Color.FromArgb(255, 0x28, 0x2E, 0x36));
        }
        else
        {
            foreach ((string key, _) in FluentIconHelper.DarkDimmedSurfaceResources)
            {
                Resources.Remove(key);
            }
            Resources.Remove("ToggleButtonBackground");
            Resources.Remove("ToggleButtonBackgroundPointerOver");
            Resources.Remove("ToggleButtonBackgroundPressed");
            Resources.Remove("ToggleButtonBackgroundChecked");
            Resources.Remove("ToggleButtonBackgroundCheckedPointerOver");
            Resources.Remove("ToggleButtonBackgroundCheckedPressed");
        }

        // Force SettingsCard / SettingsExpander ThemeResource re-evaluation when toggling DARK <-> DARK_DIMMED
        // on a cached SettingsPage whose RequestedTheme is already Dark.
        if (ActualTheme == ElementTheme.Dark)
        {
            ElementTheme prior = RequestedTheme;
            RequestedTheme = ElementTheme.Light;
            RequestedTheme = prior;
        }
    }

    public void BindController(AppStateController controller)
    {
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
        }

        _controller = controller;
        _controller.StateChanged += OnStateChanged;
        PopulateAll(forceRebuild: true);
    }

    public void BindUpdateService(UpdateService? updateService)
    {
        if (_updateService is not null)
        {
            _updateService.StateChanged -= OnUpdateServiceStateChanged;
        }

        _updateService = updateService;
        if (_updateService is not null)
        {
            _updateService.StateChanged -= OnUpdateServiceStateChanged;
            _updateService.StateChanged += OnUpdateServiceStateChanged;
        }

        UpdateUpdatesSectionUi();
    }

    public void UnbindController()
    {
        if (_updateService is not null)
        {
            _updateService.StateChanged -= OnUpdateServiceStateChanged;
            _updateService = null;
        }
        if (_controller is not null)
        {
            _controller.StateChanged -= OnStateChanged;
            _controller = null;
        }
    }

    public void RefreshLocalizedView()
    {
        PopulateAll(forceRebuild: true);
    }

    protected override void OnNavigatedTo(NavigationEventArgs e)
    {
        base.OnNavigatedTo(e);
        if (_updateService is not null)
        {
            _updateService.StateChanged -= OnUpdateServiceStateChanged;
            _updateService.StateChanged += OnUpdateServiceStateChanged;
        }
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
        if (_updateService is not null)
        {
            _updateService.StateChanged -= OnUpdateServiceStateChanged;
        }
    }

    private void OnStateChanged()
    {
        PopulateAll(forceRebuild: false);
    }

    private void OnUpdateServiceStateChanged()
    {
        UpdateUpdatesSectionUi();
        if (_updateService is not null && _updateService.HasError && !string.IsNullOrWhiteSpace(_updateService.StatusMessage))
        {
            ShowInfo(InfoBarSeverity.Error, _updateService.StatusMessage);
        }
    }

    private bool _suppressTabSelection;

    public void SelectTab(string tag)
    {
        SelectorBarItem? item = SettingsSelectorBar.Items
            .OfType<SelectorBarItem>()
            .FirstOrDefault(i => string.Equals(i.Tag as string, tag, StringComparison.OrdinalIgnoreCase));
        if (item is null) return;

        ApplyActiveTabVisibility(tag);
        SettingsSelectorBar.UpdateLayout();
        SettingsSelectorBar.SelectedItem = item;

        // WinUI 3 SelectorBar on NavigationCacheMode="Required" pages can retain the prior
        // selection pill transform when tab labels/visibility update before layout settles.
        DispatcherQueue?.TryEnqueue(() =>
        {
            if (SettingsSelectorBar.SelectedItem != item)
            {
                SettingsSelectorBar.SelectedItem = item;
                return;
            }
            _suppressTabSelection = true;
            try
            {
                SettingsSelectorBar.SelectedItem = null;
                SettingsSelectorBar.UpdateLayout();
                SettingsSelectorBar.SelectedItem = item;
                SettingsSelectorBar.UpdateLayout();
            }
            finally
            {
                _suppressTabSelection = false;
            }
        });
    }

    private void ApplyActiveTabVisibility(string tag)
    {
        string normalized = tag.ToLowerInvariant();
        GeneralSection.Visibility = normalized == "general" ? Visibility.Visible : Visibility.Collapsed;
        NotificationsSection.Visibility = normalized == "notifications" ? Visibility.Visible : Visibility.Collapsed;
        FiltersSection.Visibility = normalized == "filters" ? Visibility.Visible : Visibility.Collapsed;
        AccountsSection.Visibility = normalized == "accounts" ? Visibility.Visible : Visibility.Collapsed;
        AdvancedSection.Visibility = normalized == "advanced" ? Visibility.Visible : Visibility.Collapsed;
    }

    public void ConfigureDemoExpansion(string tab)
    {
        HotKeyExpander.IsExpanded = false;
        ResetForgeCueExpander.IsExpanded = false;
        SyncTriageExpander.IsExpanded = false;
        UpdatesExpander.IsExpanded = false;
        AboutExpander.IsExpanded = false;

        switch (tab.ToLowerInvariant())
        {
            case "notifications":
                HotKeyExpander.IsExpanded = true;
                break;
            case "accounts":
                bool firstExpanded = false;
                foreach (UIElement child in AccountsCardsPanel.Children)
                {
                    if (child is SettingsExpander exp)
                    {
                        exp.IsExpanded = !firstExpanded;
                        firstExpanded = true;
                    }
                }
                break;
            case "advanced":
                ResetForgeCueExpander.IsExpanded = true;
                break;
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

        // Updates section
        SecUpdatesText.Text = loc.Get("Settings_Sec_Updates");
        UpdatesExpander.Header = loc.Get("Settings_Updates_Header");
        UpdatesExpander.Description = loc.Get("Settings_Updates_Desc");
        UpdateChannelCard.Header = loc.Get("Settings_UpdateChannel_Header");
        UpdateChannelCard.Description = loc.Get("Settings_UpdateChannel_Desc");
        UpdatePolicyCard.Header = loc.Get("Settings_UpdatePolicy_Header");
        UpdatePolicyCard.Description = loc.Get("Settings_UpdatePolicy_Desc");
        UpdatePolicyDefaultItem.Content = loc.Get("UpdatePolicy_Default");
        UpdatePolicyEnabledItem.Content = loc.Get("UpdatePolicy_Enabled");
        UpdatePolicyDisabledItem.Content = loc.Get("UpdatePolicy_Disabled");
        UpdateNotifyCard.Header = loc.Get("Settings_UpdateNotify_Header");
        UpdateNotifyCard.Description = loc.Get("Settings_UpdateNotify_Desc");

        // About section
        SecAboutText.Text = loc.Get("Settings_Sec_About");
        AboutExpander.Header = loc.Get("Settings_About_Header");
        AboutExpander.Description = loc.Get("Settings_About_Desc");
        AboutVersionText.Text = loc.Format(
            "Settings_About_VersionFormat",
            _updateService?.CurrentVersion ?? UpdateService.ResolveAssemblyVersion());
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
        SoundSettingsCard.Header = loc.Get("Settings_Sound_Header");
        SoundSettingsCard.Description = loc.Get("Settings_Sound_Desc");
        TestNotificationCard.Header = loc.Get("Settings_TestNotif_Header");
        TestNotificationCard.Description = loc.Get("Settings_TestNotif_Desc");
        SendTestNotificationButton.Content = loc.Get("Action_SendTestNotification");
        TrayCountCard.Header = loc.Get("Settings_TrayCount_Header");
        TrayCountCard.Description = loc.Get("Settings_TrayCount_Desc");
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
        BrowseGitifyButton.Content = loc.Get("Action_Browse");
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
            UpdateNotifyToggle,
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

    private void PopulateAll(bool forceRebuild = false)
    {
        if (_controller is null) return;
        _loading = true;
        try
        {
            EnsureLanguageItemsPopulated();

            string currentLang = _controller.Loc.ActiveLanguage;
            bool languageChanged = !string.Equals(_lastAppliedLanguage, currentLang, StringComparison.Ordinal);
            if (forceRebuild || languageChanged)
            {
                ApplyLocalization();
                _lastAppliedLanguage = currentLang;
            }

            ForgeCueConfigDocument cfg = _controller.Config;

            UpdateThemeCardsSelection(cfg.Ui.Theme);
            SelectComboByTag(LanguageComboBox, cfg.Ui.Language ?? string.Empty, languageChanged);
            SelectComboByTag(GroupByComboBox, cfg.Ui.GroupBy, languageChanged);
            SelectComboByTag(OpenLinksComboBox, cfg.Platform.OpenLinks, languageChanged);
            SelectComboByTag(UpdatePolicyComboBox, cfg.Platform.AutomaticUpdates, languageChanged);
            UpdateNotifyToggle.IsOn = cfg.Platform.ShowUpdateNotifications;
            UpdateUpdatesSectionUi();

            LaunchAtLoginToggle.IsOn = StartupService.IsLaunchAtLoginEnabled();
            if (FetchIntervalBox.FocusState == FocusState.Unfocused)
            {
                FetchIntervalBox.Value = Math.Clamp(cfg.Settings.FetchIntervalMs / 60_000.0, 1.0, 60.0);
            }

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
            TrayCountToggle.IsOn = cfg.Platform.ShowNotificationsCountInTray;
            HotKeyEnabledToggle.IsOn = cfg.Platform.KeyboardShortcut;
            string displayShortcut = PowerAndNetworkService.FormatAcceleratorForDisplay(cfg.Platform.OpenShortcut);
            if (HotKeyTextBox.FocusState == FocusState.Unfocused &&
                !string.Equals(HotKeyTextBox.Text, displayShortcut, StringComparison.Ordinal))
            {
                HotKeyTextBox.Text = displayShortcut;
            }
            KeepOnBlurToggle.IsOn = cfg.Platform.KeepWindowOnBlur;

            HideBotsToggle.IsOn = cfg.Filters.HideBots;

            string incSig = $"{currentLang}|{string.Join('\u001F', cfg.Filters.IncludeSearchTokens)}";
            if (forceRebuild || !string.Equals(incSig, _lastIncludeTokensSignature, StringComparison.Ordinal))
            {
                RenderTokenChips(IncludeTokensPanel, cfg.Filters.IncludeSearchTokens, isInclude: true);
                _lastIncludeTokensSignature = incSig;
            }

            string excSig = $"{currentLang}|{string.Join('\u001F', cfg.Filters.ExcludeSearchTokens)}";
            if (forceRebuild || !string.Equals(excSig, _lastExcludeTokensSignature, StringComparison.Ordinal))
            {
                RenderTokenChips(ExcludeTokensPanel, cfg.Filters.ExcludeSearchTokens, isInclude: false);
                _lastExcludeTokensSignature = excSig;
            }

            string acctSig = BuildAccountsSignature(_controller.Snapshot.Accounts, currentLang);
            if (forceRebuild || !string.Equals(acctSig, _lastAccountsSignature, StringComparison.Ordinal))
            {
                RenderAccountCards();
                _lastAccountsSignature = acctSig;
            }

            try
            {
                ConfigPathText.Text = _controller.Client.GetConfigPath();
            }
            catch
            {
                ConfigPathText.Text = _controller.Loc.Get("Settings_ConfigInMemory");
            }
        }
        finally
        {
            _loading = false;
        }
    }

    private static string BuildAccountsSignature(List<CabiAccount> accounts, string lang)
    {
        var sb = new StringBuilder(accounts.Count * 96 + 16);
        sb.Append(lang).Append('|').Append(accounts.Count);
        foreach (CabiAccount a in accounts)
        {
            sb.Append('\u001E')
                .Append(a.Id).Append('|')
                .Append(a.Forge).Append('|')
                .Append(a.Login).Append('|')
                .Append(a.Hostname).Append('|')
                .Append(a.MethodCompact).Append('|')
                .Append(a.IsPrimary).Append('|')
                .Append(a.IncludeInBadge).Append('|')
                .Append(a.NotifyOs).Append('|')
                .Append(a.MinNotifyUrgency ?? string.Empty).Append('|')
                .Append(a.ScopeStatus.Applicable).Append('|')
                .Append(a.ScopeStatus.HasRequired).Append('|')
                .Append(a.ScopeStatus.HasRecommended).Append('|')
                .Append(a.ScopeStatus.ExternallyManagedCli).Append('|')
                .Append(string.Join(',', a.ScopeStatus.MissingRequired)).Append('|')
                .Append(string.Join(',', a.ScopeStatus.MissingRecommended));
        }
        return sb.ToString();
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

        foreach (string token in tokens)
        {
            string captured = token;
            string removeTooltip = _controller.Loc.Format("Settings_RemoveTokenTooltip", captured);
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
            ToolTipService.SetToolTip(btn, removeTooltip);
            AutomationProperties.SetName(btn, removeTooltip);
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
            string providerName = NotificationItemViewModel.FormatProviderName(acct.Forge, loc);
            string accountHandle = NotificationItemViewModel.FormatAccountHandle(acct);
            string primaryTag = acct.IsPrimary ? loc.Get("Settings_Account_PrimaryTag") : string.Empty;
            string cleanHost = FluentIconHelper.SanitizeHostnameForDisplay(acct.Hostname, acct.Forge);
            string scopeHint = string.Empty;
            if (acct.ScopeStatus.Applicable && (!acct.ScopeStatus.HasRequired || !acct.ScopeStatus.HasRecommended))
            {
                var missing = acct.ScopeStatus.MissingRequired.Concat(acct.ScopeStatus.MissingRecommended).ToList();
                string missingLabel = loc.Format("Settings_Account_MissingScopes", string.Join(", ", missing));
                string cliHint = acct.ScopeStatus.ExternallyManagedCli
                    ? $" — gh auth refresh -h {cleanHost} -s {string.Join(',', missing)}"
                    : string.Empty;
                scopeHint = $" · {missingLabel}{cliHint}";
            }

            string localizedMethod = LocalizeAuthMethod(acct.MethodSlug, acct.MethodCompact, loc);
            var expander = new SettingsExpander
            {
                Header = $"{providerName} — {accountHandle}{primaryTag}",
                Description = $"{cleanHost} · {localizedMethod}{scopeHint}",
                HeaderIcon = FluentIconHelper.CreateProviderIconElement(acct.Forge, string.Empty),
                IsExpanded = accounts.Count <= 2,
            };

            // Create all three delivery policy controls first so every handler reads live sibling state
            var badgeToggle = new ToggleSwitch { IsOn = acct.IncludeInBadge, OnContent = onText, OffContent = offText };
            var notifyToggle = new ToggleSwitch { IsOn = acct.NotifyOs, OnContent = onText, OffContent = offText };
            var urgencyCombo = new ComboBox { MinWidth = 160 };
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_Any"), Tag = "" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_LowPlus"), Tag = "low" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_NormalPlus"), Tag = "normal" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_HighPlus"), Tag = "high" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_UrgentOnly"), Tag = "urgent" });
            SelectComboByTag(urgencyCombo, acct.MinNotifyUrgency ?? string.Empty);

            async Task SaveAccountPolicyFromControlsAsync()
            {
                if (_loading) return;
                string? minU = (urgencyCombo.SelectedItem as ComboBoxItem)?.Tag as string;
                await SaveDeliveryPolicyAsync(
                    captured.Id,
                    badgeToggle.IsOn,
                    notifyToggle.IsOn,
                    string.IsNullOrWhiteSpace(minU) ? null : minU);
            }

            badgeToggle.Toggled += async (_, _) =>
            {
                try
                {
                    await SaveAccountPolicyFromControlsAsync();
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_IncludeBadge"),
                Content = badgeToggle,
            });

            notifyToggle.Toggled += async (_, _) =>
            {
                try
                {
                    await SaveAccountPolicyFromControlsAsync();
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_ShowNotif"),
                Content = notifyToggle,
            });

            urgencyCombo.SelectionChanged += async (_, _) =>
            {
                try
                {
                    await SaveAccountPolicyFromControlsAsync();
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_MinUrgency"),
                Content = urgencyCombo,
            });

            // Actions & Web Shortcuts row (full-width vertical layout below header so buttons never clip)
            var actionPanel = new WrapPanel
            {
                HorizontalSpacing = 8,
                VerticalSpacing = 6,
                Margin = new Thickness(0, 6, 0, 0),
            };

            if (!acct.IsPrimary)
            {
                var setPrimaryBtn = new Button { Content = loc.Get("Action_SetPrimary") };
                setPrimaryBtn.Click += async (_, _) =>
                {
                    try
                    {
                        if (_controller is null) return;
                        await _controller.Client.SetPrimaryAccountAsync(captured.Id);
                        _controller.ReloadFromEngine();
                    }
                    catch (Exception ex)
                    {
                        ShowInfo(InfoBarSeverity.Error, ex.Message);
                    }
                };
                actionPanel.Children.Add(setPrimaryBtn);
            }

            var refreshMetaBtn = new Button { Content = loc.Get("Action_RefreshMetadata") };
            refreshMetaBtn.Click += async (_, _) =>
            {
                try
                {
                    if (_controller is null) return;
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
                try
                {
                    if (_controller is null) return;
                    await _controller.Client.ResetAccountDeliveryPolicyAsync(captured.Id);
                    _controller.ReloadFromEngine();
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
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

            var removeBtn = new Button
            {
                Content = loc.Get("Action_Remove"),
                Style = (Style)Application.Current.Resources["DestructiveButtonStyle"],
            };
            removeBtn.Click += async (_, _) =>
            {
                try
                {
                    if (_controller is null || XamlRoot is null) return;
                    var confirmDialog = new ContentDialog
                    {
                        Title = _controller.Loc.Get("Confirm_RemoveAccountTitle"),
                        Content = _controller.Loc.Format("Confirm_RemoveAccountBody", $"{providerName} · {accountHandle}", cleanHost),
                        PrimaryButtonText = _controller.Loc.Get("Action_Remove"),
                        CloseButtonText = _controller.Loc.Get("Action_Cancel"),
                        DefaultButton = ContentDialogButton.Close,
                    };
                    _controller.PrepareDialog(confirmDialog, XamlRoot, ActualTheme, isDestructive: true);

                    ContentDialogResult? res = await _controller.TryShowContentDialogAsync(confirmDialog);
                    if (res == ContentDialogResult.Primary)
                    {
                        await _controller.Client.RemoveAccountAsync(captured.Id);
                        _controller.ReloadFromEngine();
                    }
                }
                catch (Exception ex)
                {
                    ShowInfo(InfoBarSeverity.Error, ex.Message);
                }
            };
            actionPanel.Children.Add(removeBtn);

            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_Actions"),
                ContentAlignment = ContentAlignment.Vertical,
                HorizontalContentAlignment = HorizontalAlignment.Stretch,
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

    private bool SaveCurrentConfig(Action<ForgeCueConfigDocument> mutate)
    {
        if (_controller is null || _loading) return false;
        try
        {
            ForgeCueConfigDocument cfg = _controller.Client.GetConfig();
            mutate(cfg);
            _controller.SaveConfig(cfg);
            return true;
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
            return false;
        }
    }

    private void ShowInfo(InfoBarSeverity severity, string message)
    {
        SettingsInfoBar.Severity = severity;
        SettingsInfoBar.Message = message;
        SettingsInfoBar.Visibility = Visibility.Visible;
        SettingsInfoBar.IsOpen = true;
    }

    private void SettingsInfoBar_Closed(InfoBar sender, InfoBarClosedEventArgs args)
    {
        SettingsInfoBar.Visibility = Visibility.Collapsed;
    }

    /* ---- Event Handlers ---- */

    private static string LocalizeAuthMethod(string? methodSlug, string fallback, LocalizationService loc)
    {
        string slug = (methodSlug ?? string.Empty).Trim().ToLowerInvariant();
        return slug switch
        {
            "personal_access_token" or "pat" or "token" or "api_token" => loc.Get("Auth_TokenPat"),
            "basic" or "basic_auth" => loc.Get("Auth_Basic"),
            "oauth" or "oauth_device" or "device_flow" => loc.Get("Auth_DeviceFlow"),
            "github_cli" or "gh_cli" or "cli" => loc.Get("Auth_GhCli"),
            "public" or "none" or "anonymous" => loc.Get("Auth_Public"),
            _ => string.IsNullOrWhiteSpace(fallback) ? slug : fallback,
        };
    }

    private void SettingsSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (_suppressTabSelection) return;
        string tag = (sender.SelectedItem as SelectorBarItem)?.Tag as string ?? "general";
        ApplyActiveTabVisibility(tag);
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

        SetThemeCardActive(ThemeActiveRingSystem, ThemePreviewBorderSystem, ThemeCardLabelSystem, normalized == "SYSTEM");
        SetThemeCardActive(ThemeActiveRingLight, ThemePreviewBorderLight, ThemeCardLabelLight, normalized == "LIGHT");
        SetThemeCardActive(ThemeActiveRingDark, ThemePreviewBorderDark, ThemeCardLabelDark, normalized == "DARK");
        SetThemeCardActive(ThemeActiveRingDarkDimmed, ThemePreviewBorderDarkDimmed, ThemeCardLabelDarkDimmed, normalized == "DARK_DIMMED");
    }

    private static void SetThemeCardActive(Border ring, Border previewBorder, TextBlock label, bool isActive)
    {
        ring.Visibility = isActive ? Visibility.Visible : Visibility.Collapsed;
        previewBorder.BorderThickness = isActive ? new Thickness(0) : new Thickness(1);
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

    private void UpdatePolicyComboBox_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading) return;
        if ((UpdatePolicyComboBox.SelectedItem as ComboBoxItem)?.Tag is string policy)
        {
            SaveCurrentConfig(cfg => cfg.Platform.AutomaticUpdates = policy);
        }
    }

    private void UpdateNotifyToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        SaveCurrentConfig(cfg => cfg.Platform.ShowUpdateNotifications = UpdateNotifyToggle.IsOn);
    }

    private async void UpdateActionButton_Click(object sender, RoutedEventArgs e)
    {
        if (_updateService is null || !_updateService.IsSelfUpdateSupported)
        {
            return;
        }

        try
        {
            if (_updateService.UpdateReadyToRestart)
            {
                _updateService.ApplyUpdatesAndRestart();
            }
            else if (!string.IsNullOrWhiteSpace(_updateService.AvailableVersion))
            {
                await _updateService.DownloadUpdatesAsync();
            }
            else
            {
                await _updateService.CheckForUpdatesAsync(userInitiated: true);
            }
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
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

        UpdatePolicyCard.IsEnabled = true;
        UpdatePolicyComboBox.IsEnabled = true;
        UpdateNotifyCard.IsEnabled = true;
        UpdateNotifyToggle.IsEnabled = true;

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
        bool saved = SaveCurrentConfig(cfg =>
        {
            cfg.Platform.ShowNotifications = ShowToastsToggle.IsOn;
            cfg.Platform.PlaySound = PlaySoundToggle.IsOn;
            cfg.Platform.ShowNotificationsCountInTray = TrayCountToggle.IsOn;
            cfg.Platform.KeyboardShortcut = HotKeyEnabledToggle.IsOn;
            cfg.Platform.KeepWindowOnBlur = KeepOnBlurToggle.IsOn;
        });

        if (saved && HotKeyEnabledToggle.IsOn && !_controller.LastHotKeyRegistrationSucceeded)
        {
            string display = PowerAndNetworkService.FormatAcceleratorForDisplay(_controller.Config.Platform.OpenShortcut);
            ShowInfo(
                InfoBarSeverity.Warning,
                _controller.Loc.Format("Settings_Msg_HotKeyRegisterFailed", display));
        }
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

    private void ApplyHotKey_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        string raw = HotKeyTextBox.Text.Trim();
        if (!PowerAndNetworkService.TryNormalizeAcceleratorForConfig(raw, out string canonical))
        {
            ShowInfo(InfoBarSeverity.Error, _controller.Loc.Get("Settings_Msg_HotKeyInvalid"));
            return;
        }

        string display = PowerAndNetworkService.FormatAcceleratorForDisplay(canonical);
        if (!SaveCurrentConfig(cfg => cfg.Platform.OpenShortcut = canonical))
        {
            return;
        }

        HotKeyTextBox.Text = display;

        if (HotKeyEnabledToggle.IsOn && !_controller.LastHotKeyRegistrationSucceeded)
        {
            ShowInfo(InfoBarSeverity.Warning, _controller.Loc.Format("Settings_Msg_HotKeyRegisterFailed", display));
            return;
        }

        ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_HotKeyUpdated", display));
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
            string canonical = _controller.Client.ValidateSearchToken(raw);
            bool saved = SaveCurrentConfig(cfg =>
            {
                List<string> list = isInclude ? cfg.Filters.IncludeSearchTokens : cfg.Filters.ExcludeSearchTokens;
                if (!list.Contains(canonical, StringComparer.OrdinalIgnoreCase))
                {
                    list.Add(canonical);
                }
            });
            if (!saved) return;
            input.Text = string.Empty;
            PopulateAll();
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Format("Settings_Msg_TokenAdded", canonical));
        }
        catch (ForgeCueException ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void RemoveToken(string token, bool isInclude)
    {
        if (SaveCurrentConfig(cfg =>
        {
            List<string> list = isInclude ? cfg.Filters.IncludeSearchTokens : cfg.Filters.ExcludeSearchTokens;
            list.RemoveAll(t => string.Equals(t, token, StringComparison.OrdinalIgnoreCase));
        }))
        {
            PopulateAll();
        }
    }

    private void AccountsAddButton_Click(object sender, RoutedEventArgs e)
    {
        AddAccountRequested?.Invoke();
    }

    private void ReloadConfig_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        try
        {
            _controller.Client.ReloadConfig();
            _controller.ReloadFromEngine();
            PopulateAll(forceRebuild: true);
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_ConfigReloaded"));
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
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

    private async void BrowseGitify_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || _ownerHwnd == 0) return;
        try
        {
            var picker = new FileOpenPicker
            {
                SuggestedStartLocation = PickerLocationId.DocumentsLibrary,
                ViewMode = PickerViewMode.List,
            };
            picker.FileTypeFilter.Add(".json");
            WinRT.Interop.InitializeWithWindow.Initialize(picker, _ownerHwnd);
            StorageFile? file = await picker.PickSingleFileAsync();
            if (file is not null && !string.IsNullOrWhiteSpace(file.Path))
            {
                GitifyImportPathBox.Text = file.Path;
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
            PopulateAll(forceRebuild: true);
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
        try
        {
            _controller.Client.ResetSettings();
            _controller.ReloadFromEngine();
            PopulateAll(forceRebuild: true);
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_SettingsReset"));
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private void ResetConfigFile_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null) return;
        try
        {
            _controller.Client.ResetConfigFile();
            _controller.ReloadFromEngine();
            PopulateAll(forceRebuild: true);
            ShowInfo(InfoBarSeverity.Success, _controller.Loc.Get("Settings_Msg_ConfigReset"));
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }

    private async void FullReset_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || XamlRoot is null) return;
        try
        {
            var dialog = new ContentDialog
            {
                Title = _controller.Loc.Get("Confirm_FullResetTitle"),
                Content = _controller.Loc.Get("Confirm_FullResetBody"),
                PrimaryButtonText = _controller.Loc.Get("Action_FullResetConfirm"),
                CloseButtonText = _controller.Loc.Get("Action_Cancel"),
                DefaultButton = ContentDialogButton.Close,
            };
            _controller.PrepareDialog(dialog, XamlRoot, ActualTheme, isDestructive: true);

            ContentDialogResult? res = await _controller.TryShowContentDialogAsync(dialog);
            if (res == ContentDialogResult.Primary)
            {
                await _controller.Client.FullResetAsync();
                _controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                ShowInfo(InfoBarSeverity.Informational, _controller.Loc.Get("Settings_Msg_FullResetDone"));
            }
        }
        catch (Exception ex)
        {
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        }
    }
}

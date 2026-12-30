using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Navigation;
using Windows.UI;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage : Page
{
    private AppStateController? _controller;
    private UpdateService? _updateService;
    private nint _ownerHwnd;
    private bool _loading;
    private bool _suppressTabSelection;
    private string? _lastAppliedLanguage;
    private bool _languageItemsPopulated;
    private string? _lastAccountsSignature;
    private string? _lastIncludeTokensSignature;
    private string? _lastExcludeTokensSignature;
    private bool _requestedDarkDimmed;
    private bool _darkDimmedApplied;
    private bool? _isTwoByTwoThemeGrid;

    public event Action? AddAccountRequested;
    public event Func<bool, int, bool>? TestNotificationRequested;

    public SettingsPage()
    {
        InitializeComponent();
        Loaded += (_, _) => UpdateResponsiveLayout();
        SizeChanged += SettingsPage_SizeChanged;
        ActualThemeChanged += SettingsPage_ActualThemeChanged;
    }

    private void SettingsPage_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        UpdateResponsiveLayout();
    }

    private void SettingsPage_ActualThemeChanged(FrameworkElement sender, object args)
    {
        ApplyDarkDimmedSurface(_requestedDarkDimmed, forceThemeReeval: false);
    }

    private void UpdateResponsiveLayout()
    {
        double w = ActualWidth;
        if (w <= 0) return;

        bool compactMargins = w < 720.0;
        SettingsHeaderGrid.Margin = compactMargins ? new Thickness(16, 16, 16, 0) : new Thickness(36, 24, 36, 0);
        SettingsInfoBarGrid.Margin = compactMargins ? new Thickness(16, 0, 16, 0) : new Thickness(36, 0, 36, 0);
        SettingsContentGrid.Margin = compactMargins ? new Thickness(16, 12, 16, 24) : new Thickness(36, 12, 36, 36);

        bool twoByTwo = w < 620.0;
        if (_isTwoByTwoThemeGrid != twoByTwo)
        {
            _isTwoByTwoThemeGrid = twoByTwo;
            ThemePreviewGrid.ColumnDefinitions.Clear();
            ThemePreviewGrid.RowDefinitions.Clear();

            int cols = twoByTwo ? 2 : 4;
            int rows = twoByTwo ? 2 : 1;
            for (int c = 0; c < cols; c++)
            {
                ThemePreviewGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }
            for (int r = 0; r < rows; r++)
            {
                ThemePreviewGrid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }

            ThemePreviewGrid.RowSpacing = twoByTwo ? 8 : 0;

            Grid.SetRow(ThemeButtonSystem, 0);
            Grid.SetColumn(ThemeButtonSystem, 0);
            Grid.SetRow(ThemeButtonLight, 0);
            Grid.SetColumn(ThemeButtonLight, 1);

            if (twoByTwo)
            {
                Grid.SetRow(ThemeButtonDark, 1);
                Grid.SetColumn(ThemeButtonDark, 0);
                Grid.SetRow(ThemeButtonDarkDimmed, 1);
                Grid.SetColumn(ThemeButtonDarkDimmed, 1);
            }
            else
            {
                Grid.SetRow(ThemeButtonDark, 0);
                Grid.SetColumn(ThemeButtonDark, 2);
                Grid.SetRow(ThemeButtonDarkDimmed, 0);
                Grid.SetColumn(ThemeButtonDarkDimmed, 3);
            }
        }
    }

    public void BindOwnerWindow(nint hwnd)
    {
        _ownerHwnd = hwnd;
    }

    public void ApplyDarkDimmedSurface(bool isDarkDimmed, bool forceThemeReeval = true)
    {
        _requestedDarkDimmed = isDarkDimmed;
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

        if (forceThemeReeval && ActualTheme == ElementTheme.Dark)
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

    public void ScrollToUpdates()
    {
        UpdatesExpander.IsExpanded = true;
        DispatcherQueue?.TryEnqueue(() =>
        {
            UpdatesExpander.UpdateLayout();
            UpdatesExpander.StartBringIntoView();
        });
    }

    private void SettingsSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (_suppressTabSelection) return;
        string tag = (sender.SelectedItem as SelectorBarItem)?.Tag as string ?? "general";
        ApplyActiveTabVisibility(tag);
    }

    private void ApplyActiveTabVisibility(string tag)
    {
        string normalized = tag.ToLowerInvariant();
        GeneralSection.Visibility = normalized == "general" ? Visibility.Visible : Visibility.Collapsed;
        NotificationsSection.Visibility = normalized == "notifications" ? Visibility.Visible : Visibility.Collapsed;
        FiltersSection.Visibility = normalized == "filters" ? Visibility.Visible : Visibility.Collapsed;
        AccountsSection.Visibility = normalized == "accounts" ? Visibility.Visible : Visibility.Collapsed;
        AdvancedSection.Visibility = normalized == "advanced" ? Visibility.Visible : Visibility.Collapsed;

        // Dismiss tab-local feedback and reset scroll position when switching Settings tabs.
        SettingsInfoBar.IsOpen = false;
        SettingsInfoBar.Visibility = Visibility.Collapsed;
        SettingsScrollViewer.ChangeView(null, 0, null, disableAnimation: true);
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

        SettingsHeaderText.Text = loc.Get("Settings_Title");
        GeneralTabItem.Text = loc.Get("Settings_General");
        NotificationsTabItem.Text = loc.Get("Settings_Notifications");
        FiltersTabItem.Text = loc.Get("Settings_Filters");
        AccountsTabItem.Text = loc.Get("Settings_Accounts");
        AdvancedTabItem.Text = loc.Get("Settings_Advanced");

        SecAppearanceText.Text = loc.Get("Settings_Sec_Appearance");
        ThemeCardHeaderText.Text = loc.Get("Settings_Theme_Header");
        ThemeCardDescriptionText.Text = loc.Get("Settings_Theme_Desc");
        string themeSys = loc.Get("Theme_System");
        string themeLight = loc.Get("Theme_Light");
        string themeDark = loc.Get("Theme_Dark");
        string themeDarkDimmed = loc.Get("Theme_DarkDimmed");
        ThemeCardLabelSystem.Text = loc.Get("Theme_SystemShort");
        ThemeCardLabelLight.Text = themeLight;
        ThemeCardLabelDark.Text = themeDark;
        ThemeCardLabelDarkDimmed.Text = themeDarkDimmed;
        ToolTipService.SetToolTip(ThemeButtonSystem, themeSys);
        ToolTipService.SetToolTip(ThemeButtonLight, themeLight);
        ToolTipService.SetToolTip(ThemeButtonDark, themeDark);
        ToolTipService.SetToolTip(ThemeButtonDarkDimmed, themeDarkDimmed);
        AutomationProperties.SetName(ThemeButtonSystem, themeSys);
        AutomationProperties.SetName(ThemeButtonLight, themeLight);
        AutomationProperties.SetName(ThemeButtonDark, themeDark);
        AutomationProperties.SetName(ThemeButtonDarkDimmed, themeDarkDimmed);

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
            AboutCoreVersionText.Text = "v0.7.0";
        }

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

        SecAccountsText.Text = loc.Get("Settings_Sec_Accounts");
        AccountsAddButtonText.Text = loc.Get("Nav_AddAccount");

        SecMaintenanceText.Text = loc.Get("Settings_Sec_Maintenance");
        ConfigFileCard.Header = loc.Get("Settings_ConfigFile_Header");
        ConfigFileCard.Description = loc.Get("Settings_ConfigFile_Desc");
        ReloadConfigButton.Content = loc.Get("Action_Reload");
        ConfigCheckCard.Header = loc.Get("Settings_ConfigCheck_Header");
        ConfigCheckCard.Description = loc.Get("Settings_ConfigCheck_Desc");
        RunConfigCheckButton.Content = loc.Get("Action_RunCheck");
        ImportGitifyCard.Header = loc.Get("Settings_ImportGitify_Header");
        ImportGitifyCard.Description = loc.Get("Settings_ImportGitify_Desc");
        GitifyImportPathBox.PlaceholderText = loc.Get("Settings_ImportGitify_Placeholder");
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

            string currentLang = _controller.Loc.ActiveLanguageCode;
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

            bool isReadOnly = _controller.Snapshot.ConfigStatus.ReadOnly;

            string incSig = $"{currentLang}|{isReadOnly}|{string.Join('\u001F', cfg.Filters.IncludeSearchTokens)}";
            if (forceRebuild || !string.Equals(incSig, _lastIncludeTokensSignature, StringComparison.Ordinal))
            {
                RenderTokenChips(IncludeTokensPanel, cfg.Filters.IncludeSearchTokens, isInclude: true);
                _lastIncludeTokensSignature = incSig;
            }

            string excSig = $"{currentLang}|{isReadOnly}|{string.Join('\u001F', cfg.Filters.ExcludeSearchTokens)}";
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

            ApplyReadOnlyConfigState(_controller.Snapshot.ConfigStatus);
        }
        finally
        {
            _loading = false;
        }
    }

    private void ApplyReadOnlyConfigState(CabiConfigStatus status)
    {
        if (_controller is null) return;
        LocalizationService loc = _controller.Loc;
        bool isReadOnly = status.ReadOnly;
        bool showWarning = isReadOnly || !status.Valid || status.NewerSchema;

        if (showWarning)
        {
            ReadOnlyConfigInfoBar.Severity = InfoBarSeverity.Warning;
            ReadOnlyConfigInfoBar.Title = isReadOnly
                ? loc.Get("Settings_ReadOnlyConfigTitle")
                : loc.Get("Banner_ConfigWarningTitle");
            ReadOnlyConfigInfoBar.Message = !string.IsNullOrWhiteSpace(status.Error)
                ? status.Error
                : (status.NewerSchema
                    ? loc.Get("Banner_ConfigNewerSchema")
                    : loc.Get("Settings_ReadOnlyConfigMessage"));
            ReadOnlyConfigInfoBar.Visibility = Visibility.Visible;
            ReadOnlyConfigInfoBar.IsOpen = true;
        }
        else
        {
            ReadOnlyConfigInfoBar.IsOpen = false;
            ReadOnlyConfigInfoBar.Visibility = Visibility.Collapsed;
        }

        bool editable = !isReadOnly;
        ThemeButtonSystem.IsEnabled = editable;
        ThemeButtonLight.IsEnabled = editable;
        ThemeButtonDark.IsEnabled = editable;
        ThemeButtonDarkDimmed.IsEnabled = editable;
        LanguageComboBox.IsEnabled = editable;
        GroupByComboBox.IsEnabled = editable;
        FetchIntervalBox.IsEnabled = editable;
        OpenLinksComboBox.IsEnabled = editable;

        FetchAllToggle.IsEnabled = editable;
        DetailedEnrichmentToggle.IsEnabled = editable;
        ParticipatingToggle.IsEnabled = editable;
        FetchReadToggle.IsEnabled = editable;
        MarkDoneOnOpenToggle.IsEnabled = editable;
        MarkDoneOnUnsubscribeToggle.IsEnabled = editable;
        DelayStateToggle.IsEnabled = editable;
        WrapTitleToggle.IsEnabled = editable;

        ShowToastsToggle.IsEnabled = editable;
        PlaySoundToggle.IsEnabled = editable;
        TrayCountToggle.IsEnabled = editable;
        KeepOnBlurToggle.IsEnabled = editable;
        HotKeyEnabledToggle.IsEnabled = editable;
        HotKeyTextBox.IsEnabled = editable;
        ApplyHotKeyButton.IsEnabled = editable;

        HideBotsToggle.IsEnabled = editable;
        IncludeTokenInput.IsEnabled = editable;
        AddIncludeButton.IsEnabled = editable;
        ExcludeTokenInput.IsEnabled = editable;
        AddExcludeButton.IsEnabled = editable;

        GitifyImportPathBox.IsEnabled = editable;
        BrowseGitifyButton.IsEnabled = editable;
        ResetSettingsButton.IsEnabled = editable;
        UpdateGitifyImportButtonState();
    }

    private void PatchConfigFireAndForget(object patch, Action? onSucceeded = null)
    {
        if (_controller is null || _loading) return;
        AppStateController controller = _controller;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            await controller.PatchConfigAsync(patch);
            onSucceeded?.Invoke();
        }, ex =>
        {
            PopulateAll(forceRebuild: false);
            ShowInfo(InfoBarSeverity.Error, ex.Message);
        });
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
}

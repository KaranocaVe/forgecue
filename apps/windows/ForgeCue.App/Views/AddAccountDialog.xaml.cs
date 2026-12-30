using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Windows.ApplicationModel.DataTransfer;
using Windows.System;

namespace ForgeCue.App.Views;

public sealed partial class AddAccountDialog : ContentDialog
{
    private readonly AppStateController _controller;
    private readonly List<CabiProviderDescriptor> _providers;
    private CabiProviderDescriptor? _selectedProvider;
    private string _activeAuthMode = "pat";
    private List<CabiGhCliAccount> _discoveredGhAccounts = [];
    private CancellationTokenSource? _activeCts;
    private ForgeCueDeviceFlowSession? _deviceSession;
    private string? _verificationUri;
    private bool _isOnStep2;
    private bool _populatingForm;
    private bool _isClosed;
    private int _providerColumns = 3;
    private int _copyCodeGeneration;
    private XamlRoot? _trackedXamlRoot;

    public CabiAccount? AddedAccount { get; private set; }

    public AddAccountDialog(AppStateController controller)
    {
        _controller = controller;
        _providers = controller.Providers.Count > 0
            ? controller.Providers
            : controller.Client.ListProviders();

        InitializeComponent();
        Loaded += AddAccountDialog_Loaded;
        ActualThemeChanged += AddAccountDialog_ActualThemeChanged;
        ApplyLocalization();
        ShowStep1();
    }

    private void AddAccountDialog_Loaded(object sender, RoutedEventArgs e)
    {
        AttachXamlRootWatcher();
        UpdateResponsiveLayout();
    }

    private void AttachXamlRootWatcher()
    {
        if (ReferenceEquals(_trackedXamlRoot, XamlRoot))
        {
            return;
        }

        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed -= XamlRoot_Changed;
        }

        _trackedXamlRoot = XamlRoot;
        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed += XamlRoot_Changed;
        }
    }

    private void XamlRoot_Changed(XamlRoot sender, XamlRootChangedEventArgs args)
    {
        UpdateResponsiveLayout();
    }

    internal void UpdateResponsiveLayout()
    {
        double hostWidth = XamlRoot?.Size.Width ?? 0;
        if (hostWidth <= 0)
        {
            hostWidth = 1240.0;
        }

        double hostHeight = XamlRoot?.Size.Height ?? 0;
        if (hostHeight <= 0)
        {
            hostHeight = 760.0;
        }

        double targetContentWidth = Math.Clamp(hostWidth - 96.0, 372.0, 660.0);
        DialogContentRoot.Width = targetContentWidth;

        Step2ScrollViewer.MaxHeight = Math.Max(220.0, hostHeight - 240.0);
        Step1ScrollViewer.MaxHeight = Math.Max(220.0, hostHeight - 300.0);

        int desiredColumns = targetContentWidth < 600.0 ? 2 : 3;
        if (desiredColumns != _providerColumns)
        {
            _providerColumns = desiredColumns;
            if (!_isOnStep2)
            {
                BuildProviderGrid(ProviderSearchBox.Text);
            }
        }
    }

    private bool ResolveIsDarkTheme()
    {
        if (ActualTheme == ElementTheme.Dark) return true;
        if (ActualTheme == ElementTheme.Light) return false;
        return _controller.IsDarkTheme;
    }

    private void AddAccountDialog_ActualThemeChanged(FrameworkElement sender, object args)
    {
        if (!_isOnStep2)
        {
            BuildProviderGrid(ProviderSearchBox.Text);
        }
        else if (_selectedProvider is not null)
        {
            UpdateStep2ProviderVisual(_selectedProvider);
        }
    }

    private void SetDialogInfoBar(bool isOpen, InfoBarSeverity severity = InfoBarSeverity.Error, string message = "")
    {
        if (isOpen)
        {
            DialogInfoBar.Severity = severity;
            DialogInfoBar.Message = message;
            DialogInfoBar.Visibility = Visibility.Visible;
            DialogInfoBar.IsOpen = true;
            DispatcherQueue?.TryEnqueue(() =>
            {
                if (!_isClosed && DialogInfoBar.Visibility == Visibility.Visible)
                {
                    DialogInfoBar.UpdateLayout();
                    DialogInfoBar.StartBringIntoView();
                }
            });
        }
        else
        {
            DialogInfoBar.IsOpen = false;
            DialogInfoBar.Visibility = Visibility.Collapsed;
        }
    }

    public void ApplyLocalization()
    {
        LocalizationService loc = _controller.Loc;
        Title = loc.Get("AddAccount_Title");
        CloseButtonText = loc.Get("Action_Cancel");
        bool hidePrimary = !_isOnStep2 || _activeAuthMode == "device_flow";
        PrimaryButtonText = hidePrimary ? string.Empty : loc.Get("Action_Connect");

        AddAccountSubtitleText.Text = loc.Get("AddAccount_Subtitle");
        ProviderSearchBox.PlaceholderText = loc.Get("AddAccount_SearchPlaceholder");
        BackButtonText.Text = loc.Get("Action_Back");

        HostnameTextBox.Header = loc.Get("Field_Hostname");
        UsernameTextBox.PlaceholderText = loc.Get("Field_UsernamePlaceholder");
        TokenPasswordBox.Header = loc.Get("Field_Token");
        TokenPasswordBox.PlaceholderText = loc.Get("Field_TokenPlaceholder");
        PublicInfoText.Text = loc.Get("AddAccount_PublicInfo");

        DeviceClientIdBox.Header = loc.Get("Field_DeviceClientId");
        DeviceFullScopesText.Text = loc.Get("Field_DeviceFullScopes");
        StartDeviceFlowButton.Content = loc.Get("Action_StartDeviceFlow");
        CancelDeviceFlowButton.Content = loc.Get("Action_CancelFlow");
        DeviceEnterCodeLabel.Text = loc.Get("AddAccount_DeviceEnterCode");
        CopyDeviceCodeButton.Content = loc.Get("Action_CopyCode");
        OpenDeviceUrlButton.Content = loc.Get("Action_OpenVerificationUrl");
        DiscoverGhCliButton.Content = loc.Get("Action_DiscoverGhCli");
        ConnectProgressText.Text = loc.Get("AddAccount_Connecting");
    }

    public void ShowStep1()
    {
        CancelActiveOperation();
        ResetDeviceFlowUi();
        ClearDiscoveredGhAccounts();
        _isOnStep2 = false;
        SetDialogInfoBar(false);
        Step1Panel.Visibility = Visibility.Visible;
        Step2ScrollViewer.Visibility = Visibility.Collapsed;
        PrimaryButtonText = string.Empty;
        IsPrimaryButtonEnabled = true;
        DefaultButton = ContentDialogButton.None;
        UpdateResponsiveLayout();
        BuildProviderGrid(ProviderSearchBox.Text);
    }

    public void ShowStep2(string providerId)
    {
        CabiProviderDescriptor? provider = _providers.FirstOrDefault(
            p => string.Equals(p.Id, providerId, StringComparison.OrdinalIgnoreCase))
            ?? _providers.FirstOrDefault();
        if (provider is not null)
        {
            EnterStep2(provider);
        }
    }

    private void BuildProviderGrid(string? searchFilter)
    {
        ProviderCategoriesPanel.Children.Clear();
        LocalizationService loc = _controller.Loc;
        bool isDark = ResolveIsDarkTheme();
        string filter = (searchFilter ?? string.Empty).Trim();

        // 3 balanced developer categories (eliminates sparse single-provider rows)
        (string TitleKey, Func<CabiProviderDescriptor, bool> Predicate)[] buckets =
        [
            ("AddAccount_Cat_GitForges", p => p.Category is "git_forge" or "code_review"),
            ("AddAccount_Cat_IssuesCommunity", p => p.Category is "issue_tracker" or "community"),
            ("AddAccount_Cat_AlertsFeeds", p => p.Category is "observability" or "push_relay" or "feed"),
        ];

        int totalRendered = 0;
        foreach ((string titleKey, Func<CabiProviderDescriptor, bool> predicate) in buckets)
        {
            List<CabiProviderDescriptor> matching = _providers
                .Where(predicate)
                .Where(p => MatchesSearch(p, filter, loc))
                .ToList();

            if (matching.Count == 0) continue;
            totalRendered += matching.Count;

            var section = new StackPanel { Spacing = 5 };
            section.Children.Add(new TextBlock
            {
                Text = loc.Get(titleKey),
                Style = (Style)Application.Current.Resources["SecondaryCaptionTextBlockStyle"],
                FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            });

            // Adaptive 2-column (narrow) or 3-column (wide) balanced Fluent tile grid
            int columns = Math.Max(2, _providerColumns);
            var grid = new Grid { ColumnSpacing = 6, RowSpacing = 6 };
            for (int c = 0; c < columns; c++)
            {
                grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
            }

            int rowCount = (matching.Count + columns - 1) / columns;
            for (int r = 0; r < rowCount; r++)
            {
                grid.RowDefinitions.Add(new RowDefinition { Height = GridLength.Auto });
            }

            for (int idx = 0; idx < matching.Count; idx++)
            {
                CabiProviderDescriptor provider = matching[idx];
                Button tile = CreateProviderTile(provider, loc, isDark);
                Grid.SetRow(tile, idx / columns);
                Grid.SetColumn(tile, idx % columns);
                grid.Children.Add(tile);
            }

            section.Children.Add(grid);
            ProviderCategoriesPanel.Children.Add(section);
        }

        if (totalRendered == 0)
        {
            ProviderCategoriesPanel.Children.Add(new TextBlock
            {
                Text = loc.Get("AddAccount_NoSearchResults"),
                Style = (Style)Application.Current.Resources["SecondaryBodyTextBlockStyle"],
                HorizontalAlignment = HorizontalAlignment.Center,
                Margin = new Thickness(0, 24, 0, 24),
            });
        }
    }

    private static bool MatchesSearch(CabiProviderDescriptor provider, string filter, LocalizationService loc)
    {
        if (string.IsNullOrEmpty(filter)) return true;
        string sub = loc.Get($"ProviderSub_{provider.Id}");
        return provider.DisplayName.Contains(filter, StringComparison.OrdinalIgnoreCase)
            || provider.Id.Contains(filter, StringComparison.OrdinalIgnoreCase)
            || provider.CategoryDisplayName.Contains(filter, StringComparison.OrdinalIgnoreCase)
            || sub.Contains(filter, StringComparison.OrdinalIgnoreCase);
    }

    private Button CreateProviderTile(CabiProviderDescriptor provider, LocalizationService loc, bool isDark)
    {
        CabiProviderDescriptor captured = provider;
        var (fg, bg) = FluentIconHelper.ResolveProviderTint(provider.Id, provider.Category, isDark);

        IconElement icon = FluentIconHelper.CreateProviderIconElement(provider.Id, provider.Category);
        icon.Foreground = fg;

        var squircle = new Border
        {
            Width = 32,
            Height = 32,
            CornerRadius = new CornerRadius(6),
            Background = bg,
            VerticalAlignment = VerticalAlignment.Center,
            Child = icon,
        };

        string subtitleKey = $"ProviderSub_{provider.Id}";
        string subtitle = loc.Get(subtitleKey);
        if (subtitle == subtitleKey)
        {
            subtitle = provider.CategoryDisplayName;
        }

        var textStack = new StackPanel
        {
            Spacing = 2,
            VerticalAlignment = VerticalAlignment.Center,
        };
        textStack.Children.Add(new TextBlock
        {
            Text = provider.DisplayName,
            FontSize = 13,
            FontWeight = Microsoft.UI.Text.FontWeights.SemiBold,
            TextWrapping = TextWrapping.NoWrap,
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
        });
        textStack.Children.Add(new TextBlock
        {
            Text = subtitle,
            Style = (Style)Application.Current.Resources["SingleLineSecondaryCaptionTextBlockStyle"],
            TextWrapping = TextWrapping.NoWrap,
            MaxLines = 1,
            TextTrimming = TextTrimming.CharacterEllipsis,
        });

        var contentGrid = new Grid { ColumnSpacing = 10 };
        contentGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        contentGrid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        Grid.SetColumn(squircle, 0);
        Grid.SetColumn(textStack, 1);
        contentGrid.Children.Add(squircle);
        contentGrid.Children.Add(textStack);

        var tile = new Button
        {
            Content = contentGrid,
            Style = (Style)Application.Current.Resources["ProviderTileButtonStyle"],
            Tag = provider.Id,
        };
        ToolTipService.SetToolTip(tile, $"{provider.DisplayName} — {subtitle}");
        AutomationProperties.SetName(tile, $"{provider.DisplayName}, {subtitle}");
        tile.Click += (_, _) => EnterStep2(captured);
        return tile;
    }

    private void EnterStep2(CabiProviderDescriptor provider)
    {
        CancelActiveOperation();
        ResetDeviceFlowUi();
        ClearDiscoveredGhAccounts();
        _selectedProvider = provider;
        _isOnStep2 = true;
        SetDialogInfoBar(false);

        LocalizationService loc = _controller.Loc;

        Step1Panel.Visibility = Visibility.Collapsed;
        Step2ScrollViewer.Visibility = Visibility.Visible;

        WizardBreadcrumbBar.ItemsSource = new List<string>
        {
            loc.Get("AddAccount_Step1Breadcrumb"),
            provider.DisplayName,
        };

        UpdateStep2ProviderVisual(provider);

        SelectedProviderTitle.Text = provider.DisplayName;
        string subKey = $"ProviderSub_{provider.Id}";
        string sub = loc.Get(subKey);
        SelectedProviderMeta.Text = sub == subKey ? provider.CategoryDisplayName : sub;

        // Capability & read-state semantics InfoBar
        if (provider.IsDestructiveDone)
        {
            ProviderSemanticsInfoBar.Severity = InfoBarSeverity.Warning;
            ProviderSemanticsInfoBar.Message = loc.Get("Semantics_DeleteRemoteWarn");
        }
        else if (string.Equals(provider.ReadStateOwnership, "local_watermark", StringComparison.OrdinalIgnoreCase))
        {
            ProviderSemanticsInfoBar.Severity = InfoBarSeverity.Informational;
            ProviderSemanticsInfoBar.Message = loc.Get("Semantics_LocalWatermarkInfo");
        }
        else if (string.Equals(provider.DoneSemantics, "archive_inbox", StringComparison.OrdinalIgnoreCase))
        {
            ProviderSemanticsInfoBar.Severity = InfoBarSeverity.Informational;
            ProviderSemanticsInfoBar.Message = string.Equals(provider.Id, "github", StringComparison.OrdinalIgnoreCase)
                ? loc.Get("Semantics_ArchiveInboxGitHubInfo")
                : loc.Get("Semantics_ArchiveInboxInfo");
        }
        else
        {
            ProviderSemanticsInfoBar.Severity = InfoBarSeverity.Informational;
            ProviderSemanticsInfoBar.Message = loc.Get("Semantics_MarkReadOnlyInfo");
        }
        ProviderSemanticsInfoBar.IsOpen = true;

        _populatingForm = true;
        try
        {
            HostnameTextBox.Text = provider.DefaultHostname ?? string.Empty;
            HostnameTextBox.PlaceholderText = provider.HostnamePlaceholder;
            HostnameTextBox.IsReadOnly = !provider.HostnameEditable;
            HostnameTextBox.IsEnabled = provider.HostnameEditable;
            UsernameTextBox.Text = string.Empty;
            TokenPasswordBox.Password = string.Empty;

            // Populate auth modes dynamically from provider descriptor
            AuthModeSelectorBar.Items.Clear();

            if (provider.CredentialRequirement == "optional")
            {
                AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = loc.Get("Auth_Public"), Tag = "public", IsSelected = true });
                AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = loc.Get("Auth_TokenOrBasic"), Tag = "pat" });
                _activeAuthMode = "public";
            }
            else
            {
                string label = provider.CredentialRequirement == "basic_required"
                    ? loc.Get("Auth_Basic")
                    : loc.Get("Auth_TokenPat");
                AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = label, Tag = "pat", IsSelected = true });
                _activeAuthMode = "pat";
            }

            if (provider.SupportsDeviceFlow)
            {
                AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = loc.Get("Auth_DeviceFlow"), Tag = "device_flow" });
            }

            if (provider.SupportsCliAuth)
            {
                AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = loc.Get("Auth_GhCli"), Tag = "gh_cli" });
            }

            Visibility authSwitcherVis = AuthModeSelectorBar.Items.Count > 1
                ? Visibility.Visible
                : Visibility.Collapsed;
            AuthModeSelectorBar.Visibility = authSwitcherVis;
            AuthModeScrollViewer.Visibility = authSwitcherVis;
        }
        finally
        {
            _populatingForm = false;
        }

        PrimaryButtonStyle = (Style)Application.Current.Resources["AccentButtonStyle"];
        UpdateResponsiveLayout();
        UpdateAuthFormVisibility();
    }

    private void UpdateStep2ProviderVisual(CabiProviderDescriptor provider)
    {
        bool isDark = ResolveIsDarkTheme();
        var (fg, bg) = FluentIconHelper.ResolveProviderTint(provider.Id, provider.Category, isDark);
        Step2ProviderSquircle.Background = bg;
        Step2ProviderIconHost.Children.Clear();
        IconElement icon = FluentIconHelper.CreateProviderIconElement(provider.Id, provider.Category);
        icon.Foreground = fg;
        Step2ProviderIconHost.Children.Add(icon);
    }

    private void ProviderSearchBox_TextChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args)
    {
        BuildProviderGrid(sender.Text);
    }

    private void BackToStep1_Click(object sender, RoutedEventArgs e)
    {
        ShowStep1();
    }

    private void WizardBreadcrumbBar_ItemClicked(BreadcrumbBar sender, BreadcrumbBarItemClickedEventArgs args)
    {
        if (args.Index == 0)
        {
            ShowStep1();
        }
    }

    private void AuthModeSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (_populatingForm) return;

        if (sender.SelectedItem is SelectorBarItem { Tag: string mode })
        {
            CancelActiveOperation();
            ResetDeviceFlowUi();
            _activeAuthMode = mode;
            UpdateAuthFormVisibility();
        }
    }

    private void HostnameTextBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (_populatingForm) return;
        ClearDiscoveredGhAccounts();
    }

    private void ClearDiscoveredGhAccounts()
    {
        _discoveredGhAccounts.Clear();
        GhCliAccountsList.Items.Clear();
    }

    private void ResetDeviceFlowUi()
    {
        _copyCodeGeneration++;
        _verificationUri = null;
        DeviceCodeCard.Visibility = Visibility.Collapsed;
        DeviceUserCodeText.Text = string.Empty;
        DeviceFlowStatusText.Text = string.Empty;
        DevicePollRing.IsActive = false;
        StartDeviceFlowButton.IsEnabled = true;
        CancelDeviceFlowButton.Visibility = Visibility.Collapsed;
        CopyDeviceCodeButton.Content = _controller.Loc.Get("Action_CopyCode");
    }

    private void SetConnectingBusy(bool busy)
    {
        ConnectProgressPanel.Visibility = busy ? Visibility.Visible : Visibility.Collapsed;
        ConnectProgressRing.IsActive = busy;
        BackToStep1Button.IsEnabled = !busy;
        WizardBreadcrumbBar.IsEnabled = !busy;
        AuthModeSelectorBar.IsEnabled = !busy;
        HostnameTextBox.IsEnabled = !busy && (_selectedProvider?.HostnameEditable ?? true);
        UsernameTextBox.IsEnabled = !busy;
        TokenPasswordBox.IsEnabled = !busy;
        DiscoverGhCliButton.IsEnabled = !busy;
        GhCliAccountsList.IsEnabled = !busy;
    }

    private void UpdateAuthFormVisibility()
    {
        if (_selectedProvider is null) return;
        LocalizationService loc = _controller.Loc;
        SetDialogInfoBar(false);

        TokenAuthPanel.Visibility = _activeAuthMode == "pat" ? Visibility.Visible : Visibility.Collapsed;
        PublicInfoText.Visibility = _activeAuthMode == "public" ? Visibility.Visible : Visibility.Collapsed;
        DeviceFlowPanel.Visibility = _activeAuthMode == "device_flow" ? Visibility.Visible : Visibility.Collapsed;
        GhCliPanel.Visibility = _activeAuthMode == "gh_cli" ? Visibility.Visible : Visibility.Collapsed;

        bool needsUsername = _selectedProvider.CredentialRequirement is "basic_required" or "token_with_optional_username" or "optional";
        UsernameTextBox.Visibility = needsUsername ? Visibility.Visible : Visibility.Collapsed;
        UsernameTextBox.Header = _selectedProvider.CredentialRequirement == "basic_required"
            ? loc.Get("Field_UsernameReq")
            : loc.Get("Field_Username");

        bool hidePrimary = !_isOnStep2 || _activeAuthMode == "device_flow";
        PrimaryButtonText = hidePrimary ? string.Empty : loc.Get("Action_Connect");
        IsPrimaryButtonEnabled = !hidePrimary;
        DefaultButton = hidePrimary ? ContentDialogButton.None : ContentDialogButton.Primary;
    }

    private void ContentDialog_PrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        if (!_isOnStep2 || _selectedProvider is null)
        {
            args.Cancel = true;
            return;
        }

        ContentDialogButtonClickDeferral deferral = args.GetDeferral();
        SetDialogInfoBar(false);
        IsPrimaryButtonEnabled = false;
        SetConnectingBusy(true);

        AsyncHelper.SafeFireAndForget(
            () => ExecuteConnectPrimaryAsync(args),
            ex =>
            {
                args.Cancel = true;
                SetDialogInfoBar(true, InfoBarSeverity.Error, _controller.LocalizeException(ex));
            },
            onFinally: () =>
            {
                SetConnectingBusy(false);
                IsPrimaryButtonEnabled = _isOnStep2 && _activeAuthMode != "device_flow";
                deferral.Complete();
            });
    }

    private async Task ExecuteConnectPrimaryAsync(ContentDialogButtonClickEventArgs args)
    {
        if (_selectedProvider is null)
        {
            args.Cancel = true;
            return;
        }

        try
        {
            CancelActiveOperation();
            _activeCts = new CancellationTokenSource();
            string host = HostnameTextBox.Text.Trim();
            if (string.IsNullOrWhiteSpace(host))
            {
                host = _selectedProvider.DefaultHostname?.Trim() ?? string.Empty;
            }

            if (string.IsNullOrWhiteSpace(host))
            {
                args.Cancel = true;
                SetDialogInfoBar(true, InfoBarSeverity.Warning, _controller.Loc.Get("AddAccount_HostnameRequired"));
                return;
            }

            if (_activeAuthMode == "public")
            {
                AddedAccount = await _controller.Client.AddAccountPublicAsync(new AddAccountPublicRequest
                {
                    Forge = _selectedProvider.Id,
                    Hostname = host,
                }, _activeCts.Token);
            }
            else if (_activeAuthMode == "gh_cli")
            {
                int idx = GhCliAccountsList.SelectedIndex;
                CabiGhCliAccount? chosen = idx >= 0 && idx < _discoveredGhAccounts.Count
                    ? _discoveredGhAccounts[idx]
                    : null;

                AddedAccount = await _controller.Client.AddAccountGitHubCliAsync(new AddAccountGhCliRequest
                {
                    Hostname = host,
                    IdentityKind = chosen?.Kind,
                    CliLogin = chosen?.Login,
                }, _activeCts.Token);
            }
            else
            {
                if (_selectedProvider.CredentialRequirement == "basic_required" &&
                    string.IsNullOrWhiteSpace(UsernameTextBox.Text))
                {
                    args.Cancel = true;
                    SetDialogInfoBar(true, InfoBarSeverity.Warning, _controller.Loc.Get("AddAccount_UsernameRequired"));
                    return;
                }

                if (string.IsNullOrWhiteSpace(TokenPasswordBox.Password))
                {
                    args.Cancel = true;
                    SetDialogInfoBar(true, InfoBarSeverity.Warning, _controller.Loc.Get("AddAccount_TokenRequired"));
                    return;
                }

                string? user = string.IsNullOrWhiteSpace(UsernameTextBox.Text)
                    ? null
                    : UsernameTextBox.Text.Trim();
                AddedAccount = await _controller.Client.AddAccountPatAsync(new AddAccountPatRequest
                {
                    Forge = _selectedProvider.Id,
                    Hostname = host,
                    Token = TokenPasswordBox.Password,
                    Username = user,
                }, _activeCts.Token);
            }

            _controller.ReloadFromEngine();
        }
        catch (OperationCanceledException)
        {
            args.Cancel = true;
        }
    }

    private void DeviceClientIdBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key == VirtualKey.Enter && StartDeviceFlowButton.IsEnabled)
        {
            e.Handled = true;
            TriggerStartDeviceFlow();
        }
    }

    private void StartDeviceFlow_Click(object sender, RoutedEventArgs e)
    {
        TriggerStartDeviceFlow();
    }

    private void TriggerStartDeviceFlow()
    {
        LocalizationService loc = _controller.Loc;
        SetDialogInfoBar(false);
        string host = HostnameTextBox.Text.Trim();
        if (string.IsNullOrWhiteSpace(host))
        {
            host = !string.IsNullOrWhiteSpace(_selectedProvider?.DefaultHostname)
                ? _selectedProvider.DefaultHostname.Trim()
                : "github.com";
        }
        string clientId = DeviceClientIdBox.Text.Trim();
        if (string.IsNullOrWhiteSpace(clientId))
        {
            SetDialogInfoBar(true, InfoBarSeverity.Warning, loc.Get("AddAccount_DeviceNeedClientId"));
            return;
        }

        AsyncHelper.SafeFireAndForget(
            () => RunDeviceFlowAsync(host, clientId),
            ex => SetDialogInfoBar(true, InfoBarSeverity.Error, _controller.LocalizeException(ex)));
    }

    private async Task RunDeviceFlowAsync(string host, string clientId)
    {
        LocalizationService loc = _controller.Loc;
        CancelActiveOperation();
        var localCts = new CancellationTokenSource();
        _activeCts = localCts;
        CancellationToken ct = localCts.Token;
        ForgeCueDeviceFlowSession? session = null;

        StartDeviceFlowButton.IsEnabled = false;
        CancelDeviceFlowButton.Visibility = Visibility.Visible;

        try
        {
            session = await _controller.Client.StartGitHubDeviceFlowAsync(new StartDeviceFlowRequest
            {
                Hostname = host,
                ClientId = clientId,
                FullScopes = DeviceFullScopesCheck.IsChecked == true,
            }, ct);

            if (ct.IsCancellationRequested)
            {
                session.Dispose();
                session = null;
                DeviceFlowStatusText.Text = loc.Get("AddAccount_DeviceCancelled");
                return;
            }

            _deviceSession = session;
            _verificationUri = session.Info.VerificationUri;
            DeviceUserCodeText.Text = session.Info.UserCode;
            DeviceCodeCard.Visibility = Visibility.Visible;
            DevicePollRing.IsActive = true;
            DeviceFlowStatusText.Text = loc.Format("AddAccount_DeviceWaiting", _verificationUri);
            DispatcherQueue?.TryEnqueue(() =>
            {
                if (!_isClosed && DeviceCodeCard.Visibility == Visibility.Visible)
                {
                    DeviceCodeCard.UpdateLayout();
                    DeviceCodeCard.StartBringIntoView();
                }
            });

            ulong intervalSecs = Math.Max(1UL, session.Info.IntervalSecs);
            while (!ct.IsCancellationRequested)
            {
                await Task.Delay(TimeSpan.FromSeconds(intervalSecs), ct);
                CabiDeviceFlowPollResult poll = await _controller.Client.PollGitHubDeviceFlowAsync(
                    session,
                    isCustomApp: true,
                    cancellationToken: ct);

                if (poll.Authorized && poll.Account is not null)
                {
                    AddedAccount = poll.Account;
                    _controller.ReloadFromEngine();
                    Hide();
                    return;
                }

                intervalSecs = Math.Max(1UL, poll.NextIntervalSecs);
            }
        }
        catch (OperationCanceledException)
        {
            DeviceFlowStatusText.Text = loc.Get("AddAccount_DeviceCancelled");
        }
        finally
        {
            if (ReferenceEquals(_deviceSession, session))
            {
                _deviceSession = null;
            }
            session?.Dispose();

            if (ReferenceEquals(_activeCts, localCts))
            {
                _activeCts = null;
            }
            try { localCts.Dispose(); } catch { }

            DevicePollRing.IsActive = false;
            StartDeviceFlowButton.IsEnabled = true;
            CancelDeviceFlowButton.Visibility = Visibility.Collapsed;
        }
    }

    private void CancelDeviceFlow_Click(object sender, RoutedEventArgs e)
    {
        CancelActiveOperation();
    }

    private void CopyDeviceCode_Click(object sender, RoutedEventArgs e)
    {
        if (string.IsNullOrWhiteSpace(DeviceUserCodeText.Text))
        {
            return;
        }

        var pkg = new DataPackage();
        pkg.SetText(DeviceUserCodeText.Text);
        Clipboard.SetContent(pkg);

        int generation = ++_copyCodeGeneration;
        var copiedContent = new StackPanel
        {
            Orientation = Orientation.Horizontal,
            Spacing = 6,
            Children =
            {
                new FontIcon { Glyph = FluentIconHelper.GlyphCheckMark, FontSize = 12, VerticalAlignment = VerticalAlignment.Center },
                new TextBlock { Text = _controller.Loc.Get("Action_Copied"), VerticalAlignment = VerticalAlignment.Center },
            },
        };
        CopyDeviceCodeButton.Content = copiedContent;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            await Task.Delay(1500);
            if (!_isClosed && generation == _copyCodeGeneration)
            {
                CopyDeviceCodeButton.Content = _controller.Loc.Get("Action_CopyCode");
            }
        });
    }

    private void OpenDeviceUrl_Click(object sender, RoutedEventArgs e)
    {
        AppStateController.OpenExternalUrl(_verificationUri);
    }

    private void DiscoverGhCli_Click(object sender, RoutedEventArgs e)
    {
        AsyncHelper.SafeFireAndForget(
            DiscoverGhCliCoreAsync,
            ex => SetDialogInfoBar(true, InfoBarSeverity.Error, _controller.LocalizeException(ex)));
    }

    private async Task DiscoverGhCliCoreAsync()
    {
        LocalizationService loc = _controller.Loc;
        SetDialogInfoBar(false);
        DiscoverGhCliButton.IsEnabled = false;
        GhCliProgressRing.IsActive = true;
        try
        {
            CancelActiveOperation();
            _activeCts = new CancellationTokenSource();
            string host = string.IsNullOrWhiteSpace(HostnameTextBox.Text) ? "github.com" : HostnameTextBox.Text.Trim();
            _discoveredGhAccounts = await _controller.Client.DiscoverGitHubCliAccountsAsync(host, _activeCts.Token);

            GhCliAccountsList.Items.Clear();
            string activeSuffix = loc.Get("AddAccount_GhCliActiveSuffix");
            foreach (CabiGhCliAccount acct in _discoveredGhAccounts)
            {
                string label = acct.Kind == "environment"
                    ? loc.Format("AddAccount_GhCliEnvToken", acct.TokenSource ?? "GH_TOKEN")
                    : $"@{acct.Login}{(acct.Active ? activeSuffix : string.Empty)}";
                GhCliAccountsList.Items.Add(label);
            }

            if (GhCliAccountsList.Items.Count > 0)
            {
                GhCliAccountsList.SelectedIndex = 0;
            }
            else
            {
                SetDialogInfoBar(true, InfoBarSeverity.Informational, loc.Format("AddAccount_GhCliNone", host));
            }
        }
        finally
        {
            GhCliProgressRing.IsActive = false;
            DiscoverGhCliButton.IsEnabled = true;
        }
    }

    private void ContentDialog_Closing(ContentDialog sender, ContentDialogClosingEventArgs args)
    {
        _isClosed = true;
        _copyCodeGeneration++;
        Loaded -= AddAccountDialog_Loaded;
        ActualThemeChanged -= AddAccountDialog_ActualThemeChanged;
        if (_trackedXamlRoot is not null)
        {
            _trackedXamlRoot.Changed -= XamlRoot_Changed;
            _trackedXamlRoot = null;
        }
        CancelActiveOperation();
    }

    private void CancelActiveOperation()
    {
        CancellationTokenSource? cts = _activeCts;
        _activeCts = null;
        if (cts is not null)
        {
            try { cts.Cancel(); } catch { }
            try { cts.Dispose(); } catch { }
        }

        ForgeCueDeviceFlowSession? sess = _deviceSession;
        _deviceSession = null;
        sess?.Dispose();
    }
}

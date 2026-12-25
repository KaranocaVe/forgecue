using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.ApplicationModel.DataTransfer;

namespace ForgeCue.App.Views;

public sealed partial class AddAccountDialog : ContentDialog
{
    private readonly AppStateController _controller;
    private readonly List<CabiProviderDescriptor> _providers;
    private readonly Dictionary<string, Button> _providerButtons = new(StringComparer.Ordinal);
    private CabiProviderDescriptor? _selectedProvider;
    private string _activeAuthMode = "pat";
    private List<CabiGhCliAccount> _discoveredGhAccounts = [];
    private CancellationTokenSource? _activeCts;
    private ForgeCueDeviceFlowSession? _deviceSession;
    private string? _verificationUri;

    public CabiAccount? AddedAccount { get; private set; }

    public AddAccountDialog(AppStateController controller)
    {
        _controller = controller;
        _providers = controller.Providers.Count > 0
            ? controller.Providers
            : controller.Client.ListProviders();

        InitializeComponent();
        BuildProviderGrid();

        CabiProviderDescriptor? initial = _providers.FirstOrDefault(p => p.Id == "github") ?? _providers.FirstOrDefault();
        if (initial is not null)
        {
            SelectProvider(initial);
        }
    }

    private void BuildProviderGrid()
    {
        ProviderCategoriesPanel.Children.Clear();
        _providerButtons.Clear();

        IEnumerable<IGrouping<string, CabiProviderDescriptor>> groups = _providers
            .GroupBy(p => p.CategoryDisplayName);

        foreach (IGrouping<string, CabiProviderDescriptor> group in groups)
        {
            var section = new StackPanel { Spacing = 3 };
            section.Children.Add(new TextBlock
            {
                Text = group.Key,
                Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
                Opacity = 0.75,
            });

            var wrap = new WrapPanel { HorizontalSpacing = 5, VerticalSpacing = 4 };
            foreach (CabiProviderDescriptor provider in group)
            {
                CabiProviderDescriptor captured = provider;
                var btn = new Button
                {
                    Content = provider.DisplayName,
                    Padding = new Thickness(9, 3, 9, 3),
                    FontSize = 12.5,
                    CornerRadius = new CornerRadius(5),
                    Tag = provider.Id,
                };
                btn.Click += (_, _) => SelectProvider(captured);
                _providerButtons[provider.Id] = btn;
                wrap.Children.Add(btn);
            }

            section.Children.Add(wrap);
            ProviderCategoriesPanel.Children.Add(section);
        }
    }

    private void SelectProvider(CabiProviderDescriptor provider)
    {
        CancelActiveOperation();
        _selectedProvider = provider;
        DialogInfoBar.IsOpen = false;

        foreach (KeyValuePair<string, Button> kv in _providerButtons)
        {
            if (kv.Key == provider.Id)
            {
                kv.Value.Style = (Style)Application.Current.Resources["AccentButtonStyle"];
            }
            else
            {
                kv.Value.ClearValue(FrameworkElement.StyleProperty);
            }
        }

        SelectedProviderTitle.Text = provider.DisplayName;
        SelectedProviderMeta.Text = $"{provider.CategoryDisplayName} · Read state: {provider.ReadStateOwnership}";
        ProviderSemanticsText.Text = provider.DoneSemantics switch
        {
            "delete_remote" => "Destructive Delete",
            "local_dismiss" => "Local Dismiss",
            "archive_inbox" => "Remote Archive",
            _ => "Mark Read Only",
        };

        HostnameTextBox.Text = provider.DefaultHostname ?? string.Empty;
        HostnameTextBox.PlaceholderText = provider.HostnamePlaceholder;
        HostnameTextBox.IsReadOnly = !provider.HostnameEditable;

        // Populate auth modes dynamically from provider descriptor
        AuthModeSelectorBar.Items.Clear();

        if (provider.CredentialRequirement == "optional")
        {
            AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = "Public (No Auth)", Tag = "public", IsSelected = true });
            AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = "Token / Basic Auth", Tag = "pat" });
            _activeAuthMode = "public";
        }
        else
        {
            string label = provider.CredentialRequirement == "basic_required"
                ? "Basic Auth"
                : "Token / PAT";
            AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = label, Tag = "pat", IsSelected = true });
            _activeAuthMode = "pat";
        }

        if (provider.SupportsDeviceFlow)
        {
            AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = "OAuth Device Flow", Tag = "device_flow" });
        }

        if (provider.SupportsCliAuth)
        {
            AuthModeSelectorBar.Items.Add(new SelectorBarItem { Text = "GitHub CLI (gh)", Tag = "gh_cli" });
        }

        AuthModeSelectorBar.Visibility = AuthModeSelectorBar.Items.Count > 1
            ? Visibility.Visible
            : Visibility.Collapsed;

        UpdateAuthFormVisibility();
    }

    private void AuthModeSelectorBar_SelectionChanged(SelectorBar sender, SelectorBarSelectionChangedEventArgs args)
    {
        if (sender.SelectedItem is SelectorBarItem { Tag: string mode })
        {
            _activeAuthMode = mode;
            UpdateAuthFormVisibility();
        }
    }

    private void UpdateAuthFormVisibility()
    {
        if (_selectedProvider is null) return;
        DialogInfoBar.IsOpen = false;

        TokenAuthPanel.Visibility = _activeAuthMode == "pat" ? Visibility.Visible : Visibility.Collapsed;
        PublicInfoText.Visibility = _activeAuthMode == "public" ? Visibility.Visible : Visibility.Collapsed;
        DeviceFlowPanel.Visibility = _activeAuthMode == "device_flow" ? Visibility.Visible : Visibility.Collapsed;
        GhCliPanel.Visibility = _activeAuthMode == "gh_cli" ? Visibility.Visible : Visibility.Collapsed;

        bool needsUsername = _selectedProvider.CredentialRequirement is "basic_required" or "token_with_optional_username" or "optional";
        UsernameTextBox.Visibility = needsUsername ? Visibility.Visible : Visibility.Collapsed;
        UsernameTextBox.Header = _selectedProvider.CredentialRequirement == "basic_required"
            ? "Username or Email (required)"
            : "Username (optional)";

        IsPrimaryButtonEnabled = _activeAuthMode != "device_flow";
    }

    private async void ContentDialog_PrimaryButtonClick(ContentDialog sender, ContentDialogButtonClickEventArgs args)
    {
        if (_selectedProvider is null)
        {
            args.Cancel = true;
            return;
        }

        ContentDialogButtonClickDeferral deferral = args.GetDeferral();
        DialogInfoBar.IsOpen = false;
        IsPrimaryButtonEnabled = false;

        try
        {
            CancelActiveOperation();
            _activeCts = new CancellationTokenSource();
            string host = HostnameTextBox.Text.Trim();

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
        catch (Exception ex)
        {
            args.Cancel = true;
            DialogInfoBar.Severity = InfoBarSeverity.Error;
            DialogInfoBar.Message = ex.Message;
            DialogInfoBar.IsOpen = true;
        }
        finally
        {
            IsPrimaryButtonEnabled = _activeAuthMode != "device_flow";
            deferral.Complete();
        }
    }

    private async void StartDeviceFlow_Click(object sender, RoutedEventArgs e)
    {
        DialogInfoBar.IsOpen = false;
        string host = HostnameTextBox.Text.Trim();
        string clientId = DeviceClientIdBox.Text.Trim();
        if (string.IsNullOrWhiteSpace(clientId))
        {
            DialogInfoBar.Severity = InfoBarSeverity.Warning;
            DialogInfoBar.Message = "Enter a GitHub OAuth App Client ID to start Device Flow.";
            DialogInfoBar.IsOpen = true;
            return;
        }

        CancelActiveOperation();
        _activeCts = new CancellationTokenSource();
        CancellationToken ct = _activeCts.Token;

        StartDeviceFlowButton.IsEnabled = false;
        CancelDeviceFlowButton.Visibility = Visibility.Visible;

        try
        {
            _deviceSession = await _controller.Client.StartGitHubDeviceFlowAsync(new StartDeviceFlowRequest
            {
                Hostname = host,
                ClientId = clientId,
                FullScopes = DeviceFullScopesCheck.IsChecked == true,
            }, ct);

            _verificationUri = _deviceSession.Info.VerificationUri;
            DeviceUserCodeText.Text = _deviceSession.Info.UserCode;
            DeviceCodeCard.Visibility = Visibility.Visible;
            DevicePollRing.IsActive = true;
            DeviceFlowStatusText.Text = $"Waiting for browser authorization at {_verificationUri}…";

            ulong intervalSecs = Math.Max(1UL, _deviceSession.Info.IntervalSecs);
            while (!ct.IsCancellationRequested)
            {
                await Task.Delay(TimeSpan.FromSeconds(intervalSecs), ct);
                CabiDeviceFlowPollResult poll = await _controller.Client.PollGitHubDeviceFlowAsync(
                    _deviceSession,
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
            DeviceFlowStatusText.Text = "Device flow cancelled.";
        }
        catch (Exception ex)
        {
            DialogInfoBar.Severity = InfoBarSeverity.Error;
            DialogInfoBar.Message = ex.Message;
            DialogInfoBar.IsOpen = true;
        }
        finally
        {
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
        if (!string.IsNullOrWhiteSpace(DeviceUserCodeText.Text))
        {
            var pkg = new DataPackage();
            pkg.SetText(DeviceUserCodeText.Text);
            Clipboard.SetContent(pkg);
        }
    }

    private void OpenDeviceUrl_Click(object sender, RoutedEventArgs e)
    {
        AppStateController.OpenExternalUrl(_verificationUri);
    }

    private async void DiscoverGhCli_Click(object sender, RoutedEventArgs e)
    {
        DialogInfoBar.IsOpen = false;
        DiscoverGhCliButton.IsEnabled = false;
        GhCliProgressRing.IsActive = true;
        try
        {
            CancelActiveOperation();
            _activeCts = new CancellationTokenSource();
            string host = string.IsNullOrWhiteSpace(HostnameTextBox.Text) ? "github.com" : HostnameTextBox.Text.Trim();
            _discoveredGhAccounts = await _controller.Client.DiscoverGitHubCliAccountsAsync(host, _activeCts.Token);

            GhCliAccountsList.Items.Clear();
            foreach (CabiGhCliAccount acct in _discoveredGhAccounts)
            {
                string label = acct.Kind == "environment"
                    ? $"Environment Token ({acct.TokenSource ?? "GH_TOKEN"})"
                    : $"@{acct.Login}{(acct.Active ? " (active)" : string.Empty)}";
                GhCliAccountsList.Items.Add(label);
            }

            if (GhCliAccountsList.Items.Count > 0)
            {
                GhCliAccountsList.SelectedIndex = 0;
            }
            else
            {
                DialogInfoBar.Severity = InfoBarSeverity.Informational;
                DialogInfoBar.Message = $"No authenticated gh CLI accounts found for {host}.";
                DialogInfoBar.IsOpen = true;
            }
        }
        catch (Exception ex)
        {
            DialogInfoBar.Severity = InfoBarSeverity.Error;
            DialogInfoBar.Message = ex.Message;
            DialogInfoBar.IsOpen = true;
        }
        finally
        {
            GhCliProgressRing.IsActive = false;
            DiscoverGhCliButton.IsEnabled = true;
        }
    }

    private void ContentDialog_Closing(ContentDialog sender, ContentDialogClosingEventArgs args)
    {
        CancelActiveOperation();
    }

    private void CancelActiveOperation()
    {
        try { _activeCts?.Cancel(); } catch { }
        _activeCts?.Dispose();
        _activeCts = null;

        _deviceSession?.Dispose();
        _deviceSession = null;
    }
}

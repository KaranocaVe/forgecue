using System.Text;
using CommunityToolkit.WinUI.Controls;
using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage
{
    private readonly HashSet<string> _expandedAccountIds = new(StringComparer.Ordinal);
    private readonly HashSet<string> _seenAccountIds = new(StringComparer.Ordinal);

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

    private void RenderAccountCards()
    {
        AccountsCardsPanel.Children.Clear();
        if (_controller is null) return;

        LocalizationService loc = _controller.Loc;
        string onText = loc.Get("Toggle_On");
        string offText = loc.Get("Toggle_Off");

        List<CabiAccount> accounts = _controller.Snapshot.Accounts;
        HashSet<string> activeIds = accounts.Select(static a => a.Id).ToHashSet(StringComparer.Ordinal);
        _expandedAccountIds.IntersectWith(activeIds);
        _seenAccountIds.IntersectWith(activeIds);

        if (accounts.Count == 0)
        {
            AccountsSummaryText.Text = loc.Get("Settings_Accounts_Empty");
        }
        else
        {
            int providerCount = accounts.Select(static a => a.Forge).Distinct(StringComparer.OrdinalIgnoreCase).Count();
            string sourcesPart = loc.GetPlural("Settings_Accounts_SourceCount", (long)accounts.Count, accounts.Count);
            string providersPart = loc.GetPlural("Settings_Accounts_ProviderCount", (long)providerCount, providerCount);
            AccountsSummaryText.Text = loc.Format("Settings_Accounts_SummaryFormat", sourcesPart, providersPart);
        }

        foreach (CabiAccount acct in accounts)
        {
            CabiAccount captured = acct;
            string providerName = _controller.GetProviderDisplayName(acct.Forge);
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

            if (_seenAccountIds.Add(acct.Id) && accounts.Count <= 2)
            {
                _expandedAccountIds.Add(acct.Id);
            }

            string localizedMethod = LocalizeAuthMethod(acct.MethodSlug, acct.MethodCompact, loc);
            var expander = new SettingsExpander
            {
                Header = $"{providerName} — {accountHandle}{primaryTag}",
                Description = $"{cleanHost} · {localizedMethod}{scopeHint}",
                HeaderIcon = FluentIconHelper.CreateProviderIconElement(acct.Forge, string.Empty),
                IsExpanded = _expandedAccountIds.Contains(acct.Id),
            };
            expander.Expanded += (_, _) => _expandedAccountIds.Add(captured.Id);
            expander.Collapsed += (_, _) => _expandedAccountIds.Remove(captured.Id);

            // Create all three delivery policy controls first so every handler reads live sibling state.
            var badgeToggle = new ToggleSwitch { IsOn = acct.IncludeInBadge, OnContent = onText, OffContent = offText };
            var notifyToggle = new ToggleSwitch { IsOn = acct.NotifyOs, OnContent = onText, OffContent = offText };
            var urgencyCombo = new ComboBox { MinWidth = 160 };
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_Any"), Tag = "" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_LowPlus"), Tag = "low" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_NormalPlus"), Tag = "normal" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_HighPlus"), Tag = "high" });
            urgencyCombo.Items.Add(new ComboBoxItem { Content = loc.Get("Urgency_UrgentOnly"), Tag = "urgent" });
            SelectComboByTag(urgencyCombo, acct.MinNotifyUrgency ?? string.Empty);

            void TriggerSaveAccountPolicy()
            {
                if (_loading) return;
                string? minU = (urgencyCombo.SelectedItem as ComboBoxItem)?.Tag as string;
                AsyncHelper.SafeFireAndForget(
                    () => SaveDeliveryPolicyAsync(
                        captured.Id,
                        badgeToggle.IsOn,
                        notifyToggle.IsOn,
                        string.IsNullOrWhiteSpace(minU) ? null : minU),
                    ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
            }

            badgeToggle.Toggled += (_, _) => TriggerSaveAccountPolicy();
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_IncludeBadge"),
                Content = badgeToggle,
            });

            notifyToggle.Toggled += (_, _) => TriggerSaveAccountPolicy();
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_ShowNotif"),
                Content = notifyToggle,
            });

            urgencyCombo.SelectionChanged += (_, _) => TriggerSaveAccountPolicy();
            expander.Items.Add(new SettingsCard
            {
                Header = loc.Get("Settings_Account_MinUrgency"),
                Content = urgencyCombo,
            });

            var actionPanel = new WrapPanel
            {
                HorizontalSpacing = 8,
                VerticalSpacing = 6,
                Margin = new Thickness(0, 6, 0, 0),
            };

            if (!acct.IsPrimary)
            {
                var setPrimaryBtn = new Button { Content = loc.Get("Action_SetPrimary") };
                setPrimaryBtn.Click += (_, _) => AsyncHelper.SafeFireAndForget(async () =>
                {
                    if (_controller is null) return;
                    await _controller.Client.SetPrimaryAccountAsync(captured.Id);
                    _controller.ReloadFromEngine();
                }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
                actionPanel.Children.Add(setPrimaryBtn);
            }

            var refreshMetaBtn = new Button { Content = loc.Get("Action_RefreshMetadata") };
            refreshMetaBtn.Click += (_, _) => AsyncHelper.SafeFireAndForget(async () =>
            {
                if (_controller is null) return;
                await _controller.Client.RefreshAccountMetadataAsync(captured.Id);
                _controller.ReloadFromEngine();
                ShowInfo(InfoBarSeverity.Success, loc.Get("Settings_Msg_MetaRefreshed"));
            }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
            actionPanel.Children.Add(refreshMetaBtn);

            var resetPolicyBtn = new Button { Content = loc.Get("Action_ResetPolicy") };
            resetPolicyBtn.Click += (_, _) => AsyncHelper.SafeFireAndForget(async () =>
            {
                if (_controller is null) return;
                await _controller.Client.ResetAccountDeliveryPolicyAsync(captured.Id);
                _controller.ReloadFromEngine();
            }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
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
                if (!string.IsNullOrWhiteSpace(urls.PatSettings))
                {
                    var webSettingsBtn = new Button { Content = loc.Get("Action_TokenSettings") };
                    webSettingsBtn.Click += (_, _) => AppStateController.OpenExternalUrl(urls.PatSettings);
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
            removeBtn.Click += (_, _) => AsyncHelper.SafeFireAndForget(async () =>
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
                DialogService.PrepareDialog(
                    confirmDialog,
                    XamlRoot,
                    ActualTheme,
                    _controller.IsDarkTheme,
                    _controller.IsDarkDimmed,
                    isDestructive: true);

                ContentDialogResult? res = await DialogService.TryShowContentDialogAsync(confirmDialog);
                if (res == ContentDialogResult.Primary)
                {
                    await _controller.Client.RemoveAccountAsync(captured.Id);
                    _controller.ReloadFromEngine();
                }
            }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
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
        await _controller.Client.SetAccountDeliveryPolicyAsync(new SetDeliveryPolicyRequest
        {
            AccountId = accountId,
            IncludeInBadge = includeInBadge,
            NotifyOs = notifyOs,
            MinNotifyUrgency = minNotifyUrgency,
        });
        _controller.ReloadFromEngine();
    }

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

    private void AccountsAddButton_Click(object sender, RoutedEventArgs e)
    {
        AddAccountRequested?.Invoke();
    }
}

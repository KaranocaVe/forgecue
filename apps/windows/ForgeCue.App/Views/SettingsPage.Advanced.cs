using ForgeCue.App.Services;
using ForgeCue.App.ViewModels;
using ForgeCue.Core;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Storage;
using Windows.Storage.Pickers;

namespace ForgeCue.App.Views;

public sealed partial class SettingsPage
{
    private void ReloadConfig_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not AppStateController controller) return;
        ReloadConfigButton.IsEnabled = false;
        AsyncHelper.SafeFireAndForget(
            async () =>
            {
                await controller.Client.ReloadConfigAsync();
                controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                ShowInfo(InfoBarSeverity.Success, controller.Loc.Get("Settings_Msg_ConfigReloaded"));
            },
            ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message),
            onFinally: () => ReloadConfigButton.IsEnabled = true);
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
            ShowInfo(InfoBarSeverity.Error, _controller.LocalizeException(ex));
        }
    }

    private void GitifyImportPathBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        UpdateGitifyImportButtonState();
    }

    private void UpdateGitifyImportButtonState()
    {
        bool editable = _controller is null || !_controller.Snapshot.ConfigStatus.ReadOnly;
        ImportGitifyButton.IsEnabled = editable && !string.IsNullOrWhiteSpace(GitifyImportPathBox.Text);
    }

    private void BrowseGitify_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || _ownerHwnd == 0) return;

        AsyncHelper.SafeFireAndForget(async () =>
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
        }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
    }

    private void ImportGitify_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is not AppStateController controller) return;
        string path = GitifyImportPathBox.Text.Trim();
        if (string.IsNullOrEmpty(path)) return;

        ImportGitifyButton.IsEnabled = false;
        AsyncHelper.SafeFireAndForget(
            async () =>
            {
                List<string> warnings = await controller.Client.ImportGitifyConfigAsync(path);
                controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                string summary = warnings.Count == 0
                    ? controller.Loc.Get("Settings_Msg_GitifyImported")
                    : controller.Loc.Format("Settings_Msg_GitifyImportedNotes", string.Join("; ", warnings));
                ShowInfo(InfoBarSeverity.Success, summary);
            },
            ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message),
            onFinally: UpdateGitifyImportButtonState);
    }

    private void ResetSettings_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || XamlRoot is null) return;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            if (_controller is null || XamlRoot is null) return;
            var dialog = new ContentDialog
            {
                Title = _controller.Loc.Get("Confirm_ResetSettingsTitle"),
                Content = _controller.Loc.Get("Confirm_ResetSettingsBody"),
                PrimaryButtonText = _controller.Loc.Get("Action_ResetSettings"),
                CloseButtonText = _controller.Loc.Get("Action_Cancel"),
                DefaultButton = ContentDialogButton.Close,
            };
            DialogService.PrepareDialog(
                dialog,
                XamlRoot,
                ActualTheme,
                _controller.IsDarkTheme,
                _controller.IsDarkDimmed,
                isDestructive: true);

            ContentDialogResult? res = await DialogService.TryShowContentDialogAsync(dialog);
            if (res == ContentDialogResult.Primary && _controller is AppStateController controller)
            {
                await controller.Client.ResetSettingsAsync();
                controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                ShowInfo(InfoBarSeverity.Success, controller.Loc.Get("Settings_Msg_SettingsReset"));
            }
        }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
    }

    private void ResetConfigFile_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || XamlRoot is null) return;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            if (_controller is null || XamlRoot is null) return;
            var dialog = new ContentDialog
            {
                Title = _controller.Loc.Get("Confirm_ResetConfigFileTitle"),
                Content = _controller.Loc.Get("Confirm_ResetConfigFileBody"),
                PrimaryButtonText = _controller.Loc.Get("Action_ResetConfigFile"),
                CloseButtonText = _controller.Loc.Get("Action_Cancel"),
                DefaultButton = ContentDialogButton.Close,
            };
            DialogService.PrepareDialog(
                dialog,
                XamlRoot,
                ActualTheme,
                _controller.IsDarkTheme,
                _controller.IsDarkDimmed,
                isDestructive: true);

            ContentDialogResult? res = await DialogService.TryShowContentDialogAsync(dialog);
            if (res == ContentDialogResult.Primary && _controller is AppStateController controller)
            {
                await controller.Client.ResetConfigFileAsync();
                controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                ShowInfo(InfoBarSeverity.Success, controller.Loc.Get("Settings_Msg_ConfigReset"));
            }
        }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
    }

    private void FullReset_Click(object sender, RoutedEventArgs e)
    {
        if (_controller is null || XamlRoot is null) return;

        AsyncHelper.SafeFireAndForget(async () =>
        {
            if (_controller is null || XamlRoot is null) return;
            var dialog = new ContentDialog
            {
                Title = _controller.Loc.Get("Confirm_FullResetTitle"),
                Content = _controller.Loc.Get("Confirm_FullResetBody"),
                PrimaryButtonText = _controller.Loc.Get("Action_FullResetConfirm"),
                CloseButtonText = _controller.Loc.Get("Action_Cancel"),
                DefaultButton = ContentDialogButton.Close,
            };
            DialogService.PrepareDialog(
                dialog,
                XamlRoot,
                ActualTheme,
                _controller.IsDarkTheme,
                _controller.IsDarkDimmed,
                isDestructive: true);

            ContentDialogResult? res = await DialogService.TryShowContentDialogAsync(dialog);
            if (res == ContentDialogResult.Primary && _controller is AppStateController controller)
            {
                await controller.Client.FullResetAsync();
                controller.ReloadFromEngine();
                PopulateAll(forceRebuild: true);
                ShowInfo(InfoBarSeverity.Informational, controller.Loc.Get("Settings_Msg_FullResetDone"));
            }
        }, ex => ShowInfo(InfoBarSeverity.Error, _controller?.LocalizeException(ex) ?? ex.Message));
    }
}

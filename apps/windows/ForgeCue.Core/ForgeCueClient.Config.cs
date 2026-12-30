using System.Text.Json;

namespace ForgeCue.Core;

public sealed partial class ForgeCueClient
{
    public string GetConfigJson()
    {
        return WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_get_config(engine)));
    }

    public ForgeCueConfigDocument GetConfig()
    {
        string raw = GetConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string UpdateConfigJson(string configJson)
    {
        ArgumentNullException.ThrowIfNull(configJson);
        return WithEngineReadLock(engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_update_config(engine, configJson)));
    }

    public ForgeCueConfigDocument UpdateConfig(ForgeCueConfigDocument config)
    {
        ArgumentNullException.ThrowIfNull(config);
        string payload = JsonSerializer.Serialize(config, ForgeCueJson.WriteOptions);
        string updated = UpdateConfigJson(payload);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(updated, ForgeCueJson.ReadOptions)
            ?? config;
    }

    public Task<string> UpdateConfigJsonAsync(string configJson)
    {
        ArgumentNullException.ThrowIfNull(configJson);
        unsafe
        {
            return InvokeRawJsonAsync(
                (engine, cb, ud) => NativeMethods.forgecue_engine_update_config_json_async(engine, configJson, cb, ud));
        }
    }

    public async Task<ForgeCueConfigDocument> UpdateConfigAsync(ForgeCueConfigDocument config)
    {
        ArgumentNullException.ThrowIfNull(config);
        string payload = JsonSerializer.Serialize(config, ForgeCueJson.WriteOptions);
        string updated = await UpdateConfigJsonAsync(payload).ConfigureAwait(false);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(updated, ForgeCueJson.ReadOptions)
            ?? config;
    }

    public string PatchConfigJson(string patchJson)
    {
        ArgumentNullException.ThrowIfNull(patchJson);
        return WithEngineReadLock(engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_patch_config_json(engine, patchJson)));
    }

    public ForgeCueConfigDocument PatchConfig(object patch)
    {
        ArgumentNullException.ThrowIfNull(patch);
        string patchJson = JsonSerializer.Serialize(patch, ForgeCueJson.PatchWriteOptions);
        string updated = PatchConfigJson(patchJson);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(updated, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public Task<string> PatchConfigJsonAsync(string patchJson)
    {
        ArgumentNullException.ThrowIfNull(patchJson);
        unsafe
        {
            return InvokeRawJsonAsync(
                (engine, cb, ud) => NativeMethods.forgecue_engine_patch_config_json_async(engine, patchJson, cb, ud));
        }
    }

    public async Task<ForgeCueConfigDocument> PatchConfigAsync(object patch)
    {
        ArgumentNullException.ThrowIfNull(patch);
        string patchJson = JsonSerializer.Serialize(patch, ForgeCueJson.PatchWriteOptions);
        string updated = await PatchConfigJsonAsync(patchJson).ConfigureAwait(false);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(updated, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string ReloadConfigJson()
    {
        return WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reload_config(engine)));
    }

    public ForgeCueConfigDocument ReloadConfig()
    {
        string raw = ReloadConfigJson();
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public Task<string> ReloadConfigJsonAsync()
    {
        unsafe
        {
            return InvokeRawJsonAsync(
                static (engine, cb, ud) => NativeMethods.forgecue_engine_reload_config_async(engine, cb, ud));
        }
    }

    public async Task<ForgeCueConfigDocument> ReloadConfigAsync()
    {
        string raw = await ReloadConfigJsonAsync().ConfigureAwait(false);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public string GetConfigPath()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<string>(NativeMethods.forgecue_engine_config_path(engine)));
    }

    public CabiConfigCheckReport CheckConfigStrict()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiConfigCheckReport>(NativeMethods.forgecue_engine_config_check(engine)));
    }

    public string GetConfigSchemaJson()
    {
        return WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_config_schema_json(engine)));
    }

    public List<string> GetLocalAccountFilters()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<string>>(
                NativeMethods.forgecue_engine_local_account_filters(engine)));
    }

    public Task SetLocalAccountFiltersAsync(IReadOnlyList<string> accountIds)
    {
        string json = JsonSerializer.Serialize(accountIds, ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cb, ud) => NativeMethods.forgecue_engine_set_local_account_filters(engine, json, cb, ud));
        }
    }

    public string ValidateSearchToken(string rawToken)
    {
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<string>(
                NativeMethods.forgecue_engine_validate_search_token(engine, rawToken)));
    }

    public List<string> ImportGitifyConfig(string path)
    {
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<string>>(
                NativeMethods.forgecue_engine_import_gitify_config(engine, path)));
    }

    public Task<List<string>> ImportGitifyConfigAsync(string path)
    {
        ArgumentNullException.ThrowIfNull(path);
        unsafe
        {
            return InvokeJsonAsync<List<string>>(
                (engine, cb, ud) => NativeMethods.forgecue_engine_import_gitify_config_async(engine, path, cb, ud));
        }
    }

    public void ResetSettings()
    {
        WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_settings(engine)));
    }

    public Task<string> ResetSettingsJsonAsync()
    {
        unsafe
        {
            return InvokeRawJsonAsync(
                static (engine, cb, ud) => NativeMethods.forgecue_engine_reset_settings_async(engine, cb, ud));
        }
    }

    public async Task<ForgeCueConfigDocument> ResetSettingsAsync()
    {
        string raw = await ResetSettingsJsonAsync().ConfigureAwait(false);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public void ResetConfigFile()
    {
        WithEngineReadLock(static engine =>
            ConsumeRawJsonResult(NativeMethods.forgecue_engine_reset_config_file(engine)));
    }

    public Task<string> ResetConfigFileJsonAsync()
    {
        unsafe
        {
            return InvokeRawJsonAsync(
                static (engine, cb, ud) => NativeMethods.forgecue_engine_reset_config_file_async(engine, cb, ud));
        }
    }

    public async Task<ForgeCueConfigDocument> ResetConfigFileAsync()
    {
        string raw = await ResetConfigFileJsonAsync().ConfigureAwait(false);
        return JsonSerializer.Deserialize<ForgeCueConfigDocument>(raw, ForgeCueJson.ReadOptions)
            ?? new ForgeCueConfigDocument();
    }

    public Task FullResetAsync()
    {
        unsafe
        {
            return InvokeVoidAsync((engine, cb, ud) => NativeMethods.forgecue_engine_full_reset(engine, cb, ud));
        }
    }
}

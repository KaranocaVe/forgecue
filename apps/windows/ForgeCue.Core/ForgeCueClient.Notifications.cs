using System.Text.Json;

namespace ForgeCue.Core;

public sealed partial class ForgeCueClient
{
    public CabiNotification? GetNotification(string accountId, string notificationId)
    {
        ArgumentNullException.ThrowIfNull(accountId);
        ArgumentNullException.ThrowIfNull(notificationId);
        return WithEngineReadLock(engine =>
            ConsumeNullableJsonResult<CabiNotification>(
                NativeMethods.forgecue_engine_get_notification(engine, accountId, notificationId)));
    }

    public List<CabiNotification> QueryNotifications(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiNotification>>(
                NativeMethods.forgecue_engine_query_notifications(engine, json)));
    }

    public List<CabiRepositoryGroup> QueryGroupedNotifications(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiRepositoryGroup>>(
                NativeMethods.forgecue_engine_query_grouped_notifications(engine, json)));
    }

    public List<CabiNotificationGroup> QueryGroups(CabiQueryParams? query = null)
    {
        string? json = query is null ? null : JsonSerializer.Serialize(query, ForgeCueJson.WriteOptions);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<List<CabiNotificationGroup>>(
                NativeMethods.forgecue_engine_query_groups(engine, json)));
    }

    public List<CabiContainerSummary> GetContainerSummaries()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<List<CabiContainerSummary>>(
                NativeMethods.forgecue_engine_container_summaries(engine)));
    }

    public CabiFacetCounts GetFacetCounts()
    {
        return WithEngineReadLock(static engine =>
            ConsumeJsonResult<CabiFacetCounts>(
                NativeMethods.forgecue_engine_facet_counts(engine)));
    }

    /// <summary>
    /// Computes filter facet counts optionally restricted by unread state:
    /// <see langword="null"/> for all notifications, <see langword="false"/> for read only,
    /// <see langword="true"/> for unread only.
    /// </summary>
    public CabiFacetCounts GetFacetCountsFiltered(bool? unreadOnly)
    {
        int mode = unreadOnly is null ? -1 : (unreadOnly.Value ? 1 : 0);
        return WithEngineReadLock(engine =>
            ConsumeJsonResult<CabiFacetCounts>(
                NativeMethods.forgecue_engine_facet_counts_filtered(engine, mode)));
    }

    public Task<CabiStateSnapshot> RefreshAsync(
        bool force = false,
        CancellationToken cancellationToken = default)
    {
        int forceFlag = force ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<CabiStateSnapshot>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_refresh(engine, forceFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task RefreshAccountAsync(
        string accountId,
        bool force = false,
        CancellationToken cancellationToken = default)
    {
        ArgumentNullException.ThrowIfNull(accountId);
        int forceFlag = force ? 1 : 0;
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_refresh_account_async(
                    engine, accountId, forceFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsReadAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_read(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAsDoneAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_as_done(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> ResolveNotificationsAsync(
        string accountId,
        IReadOnlyList<string> notificationIds,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new NotificationIdsRequest { AccountId = accountId, NotificationIds = notificationIds },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notifications(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkRepositoryAsync(
        string accountId,
        string repositoryFullName,
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
        string json = JsonSerializer.Serialize(
            new MarkRepositoryRequest
            {
                AccountId = accountId,
                RepositoryFullName = repositoryFullName,
                AsDone = asDone,
            },
            ForgeCueJson.WriteOptions);
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_repository(engine, json, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<CabiBulkActionReport> MarkAllAsync(
        bool asDone = false,
        CancellationToken cancellationToken = default)
    {
        int asDoneFlag = asDone ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<CabiBulkActionReport>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_mark_all(engine, asDoneFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task UnsubscribeAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeVoidAsync(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_unsubscribe(
                    engine, accountId, notificationId, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<string> ResolveNotificationUrlAsync(
        string accountId,
        string notificationId,
        bool shareable = false,
        CancellationToken cancellationToken = default)
    {
        int shareableFlag = shareable ? 1 : 0;
        unsafe
        {
            return InvokeJsonAsync<string>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_resolve_notification_url(
                    engine, accountId, notificationId, shareableFlag, cancel, cb, ud),
                cancellationToken);
        }
    }

    public Task<string> OpenNotificationAsync(
        string accountId,
        string notificationId,
        CancellationToken cancellationToken = default)
    {
        unsafe
        {
            return InvokeJsonAsync<string>(
                (engine, cancel, cb, ud) => NativeMethods.forgecue_engine_open_notification(
                    engine, accountId, notificationId, cancel, cb, ud),
                cancellationToken);
        }
    }
}

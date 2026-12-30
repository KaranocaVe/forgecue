#include "AccountListModel.h"

#include "CabiHelpers.h"
#include "platform/I18nHelper.h"

#include <QSet>

#include <iterator>
#include <utility>

namespace forgecue {

namespace {

QStringList toStringList(const QJsonArray &arr) {
    QStringList out;
    out.reserve(arr.size());
    for (const auto &v : arr) {
        if (v.isString()) {
            out.append(v.toString());
        }
    }
    return out;
}

QString formatAccountError(
    const QString &kind,
    const QString &rawMessage,
    bool ssoRequired,
    const I18nHelper *i18n
) {
    const QString effectiveKind = ssoRequired ? QStringLiteral("sso_required") : kind;
    if (i18n != nullptr) {
        return i18n->localizeError(effectiveKind, rawMessage);
    }
    return rawMessage;
}

QList<int> diffChangedRoles(const AccountRow &a, const AccountRow &b) {
    QList<int> changed;
    auto check = [&changed](const auto &lhs, const auto &rhs, int role) {
        if (lhs != rhs) {
            changed.append(role);
        }
    };

    check(a.id, b.id, AccountListModel::IdRole);
    check(a.forge, b.forge, AccountListModel::ForgeRole);
    check(a.method, b.method, AccountListModel::MethodRole);
    check(a.methodCompact, b.methodCompact, AccountListModel::MethodCompactRole);
    check(a.methodSlug, b.methodSlug, AccountListModel::MethodSlugRole);
    check(a.platform, b.platform, AccountListModel::PlatformRole);
    check(a.hostname, b.hostname, AccountListModel::HostnameRole);
    check(a.version, b.version, AccountListModel::VersionRole);
    check(a.userId, b.userId, AccountListModel::UserIdRole);
    check(a.login, b.login, AccountListModel::LoginRole);
    check(a.displayName, b.displayName, AccountListModel::DisplayNameRole);
    check(a.displayHandle, b.displayHandle, AccountListModel::DisplayHandleRole);
    check(a.avatarUrl, b.avatarUrl, AccountListModel::AvatarUrlRole);
    check(a.scopes, b.scopes, AccountListModel::ScopesRole);
    check(a.isPrimary, b.isPrimary, AccountListModel::IsPrimaryRole);
    check(a.includeInBadge, b.includeInBadge, AccountListModel::IncludeInBadgeRole);
    check(a.notifyOs, b.notifyOs, AccountListModel::NotifyOsRole);
    check(a.minNotifyUrgency, b.minNotifyUrgency, AccountListModel::MinNotifyUrgencyRole);
    check(a.doneSemantics, b.doneSemantics, AccountListModel::DoneSemanticsRole);
    check(a.isDestructiveDone, b.isDestructiveDone, AccountListModel::IsDestructiveDoneRole);
    check(a.isSafeForAutoDone, b.isSafeForAutoDone, AccountListModel::IsSafeForAutoDoneRole);
    check(a.markAsDone, b.markAsDone, AccountListModel::MarkAsDoneRole);
    check(a.remoteResolve, b.remoteResolve, AccountListModel::RemoteResolveRole);
    check(a.unsubscribeThread, b.unsubscribeThread, AccountListModel::UnsubscribeThreadRole);
    check(a.readStateOwnership, b.readStateOwnership, AccountListModel::ReadStateOwnershipRole);
    check(a.oauthScopes, b.oauthScopes, AccountListModel::OAuthScopesRole);
    check(a.detailedEnrichment, b.detailedEnrichment, AccountListModel::DetailedEnrichmentRole);
    check(a.participatingFilter, b.participatingFilter, AccountListModel::ParticipatingFilterRole);
    check(a.scopeApplicable, b.scopeApplicable, AccountListModel::ScopeApplicableRole);
    check(a.scopeHasRequired, b.scopeHasRequired, AccountListModel::ScopeHasRequiredRole);
    check(a.scopeHasRecommended, b.scopeHasRecommended, AccountListModel::ScopeHasRecommendedRole);
    check(a.scopeExternallyManagedCli, b.scopeExternallyManagedCli, AccountListModel::ScopeExternallyManagedCliRole);
    check(a.scopeMissingRequired, b.scopeMissingRequired, AccountListModel::ScopeMissingRequiredRole);
    check(a.scopeMissingRecommended, b.scopeMissingRecommended, AccountListModel::ScopeMissingRecommendedRole);
    check(a.unreadCount, b.unreadCount, AccountListModel::UnreadCountRole);
    check(a.totalCount, b.totalCount, AccountListModel::TotalCountRole);
    check(a.hasError, b.hasError, AccountListModel::HasErrorRole);
    check(a.errorMessage, b.errorMessage, AccountListModel::ErrorMessageRole);
    check(a.ssoRequired, b.ssoRequired, AccountListModel::SsoRequiredRole);
    check(a.syncedAtIso, b.syncedAtIso, AccountListModel::SyncedAtIsoRole);

    return changed;
}

} // namespace

QVariantMap AccountRow::toVariantMap() const {
    QVariantMap row;
    row.insert(QStringLiteral("id"), id);
    row.insert(QStringLiteral("forge"), forge);
    row.insert(QStringLiteral("method"), method);
    row.insert(QStringLiteral("methodCompact"), methodCompact);
    row.insert(QStringLiteral("methodSlug"), methodSlug);
    row.insert(QStringLiteral("platform"), platform);
    row.insert(QStringLiteral("hostname"), hostname);
    row.insert(QStringLiteral("version"), version);
    row.insert(QStringLiteral("userId"), userId);
    row.insert(QStringLiteral("login"), login);
    row.insert(QStringLiteral("displayName"), displayName);
    row.insert(QStringLiteral("displayHandle"), displayHandle);
    row.insert(QStringLiteral("avatarUrl"), avatarUrl);
    row.insert(QStringLiteral("scopes"), scopes);
    row.insert(QStringLiteral("isPrimary"), isPrimary);
    row.insert(QStringLiteral("includeInBadge"), includeInBadge);
    row.insert(QStringLiteral("notifyOs"), notifyOs);
    row.insert(QStringLiteral("minNotifyUrgency"), minNotifyUrgency);
    row.insert(QStringLiteral("doneSemantics"), doneSemantics);
    row.insert(QStringLiteral("isDestructiveDone"), isDestructiveDone);
    row.insert(QStringLiteral("isSafeForAutoDone"), isSafeForAutoDone);
    row.insert(QStringLiteral("markAsDone"), markAsDone);
    row.insert(QStringLiteral("remoteResolve"), remoteResolve);
    row.insert(QStringLiteral("unsubscribeThread"), unsubscribeThread);
    row.insert(QStringLiteral("readStateOwnership"), readStateOwnership);
    row.insert(QStringLiteral("oauthScopes"), oauthScopes);
    row.insert(QStringLiteral("detailedEnrichment"), detailedEnrichment);
    row.insert(QStringLiteral("participatingFilter"), participatingFilter);
    row.insert(QStringLiteral("scopeApplicable"), scopeApplicable);
    row.insert(QStringLiteral("scopeHasRequired"), scopeHasRequired);
    row.insert(QStringLiteral("scopeHasRecommended"), scopeHasRecommended);
    row.insert(QStringLiteral("scopeExternallyManagedCli"), scopeExternallyManagedCli);
    row.insert(QStringLiteral("scopeMissingRequired"), scopeMissingRequired);
    row.insert(QStringLiteral("scopeMissingRecommended"), scopeMissingRecommended);
    row.insert(QStringLiteral("unreadCount"), unreadCount);
    row.insert(QStringLiteral("totalCount"), totalCount);
    row.insert(QStringLiteral("hasError"), hasError);
    row.insert(QStringLiteral("errorMessage"), errorMessage);
    row.insert(QStringLiteral("ssoRequired"), ssoRequired);
    row.insert(QStringLiteral("syncedAtIso"), syncedAtIso);
    return row;
}

AccountListModel::AccountListModel(QObject *parent)
    : QAbstractListModel(parent) {}

void AccountListModel::setI18nHelper(I18nHelper *i18n) {
    if (m_i18n == i18n) {
        return;
    }
    m_i18n = i18n;
    relocalizeErrors();
}

void AccountListModel::relocalizeErrors() {
    for (std::size_t i = 0; i < m_accounts.size(); ++i) {
        auto &row = m_accounts[i];
        if (!row.hasError) {
            continue;
        }
        const QString updated = formatAccountError(
            row.errorKind,
            row.rawErrorMessage,
            row.ssoRequired,
            m_i18n.data()
        );
        if (row.errorMessage != updated) {
            row.errorMessage = updated;
            const QModelIndex modelIdx = index(static_cast<int>(i));
            Q_EMIT dataChanged(modelIdx, modelIdx, {ErrorMessageRole});
        }
    }
}

int AccountListModel::rowCount(const QModelIndex &parent) const {
    if (parent.isValid()) {
        return 0;
    }
    return static_cast<int>(m_accounts.size());
}

QVariant AccountListModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= static_cast<int>(m_accounts.size())) {
        return {};
    }
    const auto &row = m_accounts[static_cast<std::size_t>(index.row())];
    switch (role) {
    case IdRole: return row.id;
    case ForgeRole: return row.forge;
    case MethodRole: return row.method;
    case MethodCompactRole: return row.methodCompact;
    case MethodSlugRole: return row.methodSlug;
    case PlatformRole: return row.platform;
    case HostnameRole: return row.hostname;
    case VersionRole: return row.version;
    case UserIdRole: return row.userId;
    case LoginRole: return row.login;
    case DisplayNameRole: return row.displayName;
    case DisplayHandleRole: return row.displayHandle;
    case AvatarUrlRole: return row.avatarUrl;
    case ScopesRole: return row.scopes;
    case IsPrimaryRole: return row.isPrimary;
    case IncludeInBadgeRole: return row.includeInBadge;
    case NotifyOsRole: return row.notifyOs;
    case MinNotifyUrgencyRole: return row.minNotifyUrgency;
    case DoneSemanticsRole: return row.doneSemantics;
    case IsDestructiveDoneRole: return row.isDestructiveDone;
    case IsSafeForAutoDoneRole: return row.isSafeForAutoDone;
    case MarkAsDoneRole: return row.markAsDone;
    case RemoteResolveRole: return row.remoteResolve;
    case UnsubscribeThreadRole: return row.unsubscribeThread;
    case ReadStateOwnershipRole: return row.readStateOwnership;
    case OAuthScopesRole: return row.oauthScopes;
    case DetailedEnrichmentRole: return row.detailedEnrichment;
    case ParticipatingFilterRole: return row.participatingFilter;
    case ScopeApplicableRole: return row.scopeApplicable;
    case ScopeHasRequiredRole: return row.scopeHasRequired;
    case ScopeHasRecommendedRole: return row.scopeHasRecommended;
    case ScopeExternallyManagedCliRole: return row.scopeExternallyManagedCli;
    case ScopeMissingRequiredRole: return row.scopeMissingRequired;
    case ScopeMissingRecommendedRole: return row.scopeMissingRecommended;
    case UnreadCountRole: return row.unreadCount;
    case TotalCountRole: return row.totalCount;
    case HasErrorRole: return row.hasError;
    case ErrorMessageRole: return row.errorMessage;
    case SsoRequiredRole: return row.ssoRequired;
    case SyncedAtIsoRole: return row.syncedAtIso;
    default: return {};
    }
}

QHash<int, QByteArray> AccountListModel::roleNames() const {
    static const QHash<int, QByteArray> kRoles = {
        {IdRole, "id"},
        {ForgeRole, "forge"},
        {MethodRole, "method"},
        {MethodCompactRole, "methodCompact"},
        {MethodSlugRole, "methodSlug"},
        {PlatformRole, "platform"},
        {HostnameRole, "hostname"},
        {VersionRole, "version"},
        {UserIdRole, "userId"},
        {LoginRole, "login"},
        {DisplayNameRole, "displayName"},
        {DisplayHandleRole, "displayHandle"},
        {AvatarUrlRole, "avatarUrl"},
        {ScopesRole, "scopes"},
        {IsPrimaryRole, "isPrimary"},
        {IncludeInBadgeRole, "includeInBadge"},
        {NotifyOsRole, "notifyOs"},
        {MinNotifyUrgencyRole, "minNotifyUrgency"},
        {DoneSemanticsRole, "doneSemantics"},
        {IsDestructiveDoneRole, "isDestructiveDone"},
        {IsSafeForAutoDoneRole, "isSafeForAutoDone"},
        {MarkAsDoneRole, "markAsDone"},
        {RemoteResolveRole, "remoteResolve"},
        {UnsubscribeThreadRole, "unsubscribeThread"},
        {ReadStateOwnershipRole, "readStateOwnership"},
        {OAuthScopesRole, "oauthScopes"},
        {DetailedEnrichmentRole, "detailedEnrichment"},
        {ParticipatingFilterRole, "participatingFilter"},
        {ScopeApplicableRole, "scopeApplicable"},
        {ScopeHasRequiredRole, "scopeHasRequired"},
        {ScopeHasRecommendedRole, "scopeHasRecommended"},
        {ScopeExternallyManagedCliRole, "scopeExternallyManagedCli"},
        {ScopeMissingRequiredRole, "scopeMissingRequired"},
        {ScopeMissingRecommendedRole, "scopeMissingRecommended"},
        {UnreadCountRole, "unreadCount"},
        {TotalCountRole, "totalCount"},
        {HasErrorRole, "hasError"},
        {ErrorMessageRole, "errorMessage"},
        {SsoRequiredRole, "ssoRequired"},
        {SyncedAtIsoRole, "syncedAtIso"},
    };
    return kRoles;
}

void AccountListModel::replaceFromSnapshot(const QJsonObject &snapshotJson) {
    QHash<QString, int> unreadByAccount;
    const auto perUnread = snapshotJson.value(QStringLiteral("perAccountUnread")).toArray();
    for (const auto &entryVal : perUnread) {
        const auto entry = entryVal.toObject();
        unreadByAccount.insert(
            entry.value(QStringLiteral("key")).toString(),
            entry.value(QStringLiteral("count")).toInt(0)
        );
    }

    struct BucketState {
        int total = 0;
        bool hasError = false;
        QString errorKind;
        QString rawErrorMessage;
        bool ssoRequired = false;
        QString syncedAtIso;
    };
    QHash<QString, BucketState> bucketByAccount;
    const auto buckets = snapshotJson.value(QStringLiteral("accountNotifications")).toArray();
    for (const auto &bVal : buckets) {
        const auto b = bVal.toObject();
        BucketState st;
        st.total = b.value(QStringLiteral("notifications")).toArray().size();
        st.ssoRequired = b.value(QStringLiteral("ssoRequired")).toBool(false);
        st.syncedAtIso = b.value(QStringLiteral("syncedAtIso")).toString();
        const auto errVal = b.value(QStringLiteral("error"));
        if (errVal.isObject()) {
            const auto errObj = errVal.toObject();
            st.hasError = true;
            st.errorKind = errObj.value(QStringLiteral("kind")).toString();
            st.rawErrorMessage = errObj.value(QStringLiteral("message")).toString();
            if (errObj.value(QStringLiteral("ssoRequired")).toBool(false)) {
                st.ssoRequired = true;
            }
        }
        bucketByAccount.insert(b.value(QStringLiteral("accountId")).toString(), st);
    }

    const auto accountsArr = snapshotJson.value(QStringLiteral("accounts")).toArray();
    std::vector<AccountRow> next;
    next.reserve(static_cast<std::size_t>(accountsArr.size()));
    QSet<QString> seenIds;
    seenIds.reserve(accountsArr.size());

    for (const auto &aVal : accountsArr) {
        if (!aVal.isObject()) {
            continue;
        }
        const auto a = aVal.toObject();
        const QString id = a.value(QStringLiteral("id")).toString();
        if (id.isEmpty() || seenIds.contains(id)) {
            continue;
        }
        seenIds.insert(id);

        const auto caps = a.value(QStringLiteral("capabilities")).toObject();
        const auto scopes = a.value(QStringLiteral("scopeStatus")).toObject();
        const auto bucket = bucketByAccount.value(id);

        AccountRow row;
        row.id = id;
        row.forge = a.value(QStringLiteral("forge")).toString();
        row.method = a.value(QStringLiteral("method")).toString();
        row.methodCompact = a.value(QStringLiteral("methodCompact")).toString();
        row.methodSlug = a.value(QStringLiteral("methodSlug")).toString();
        row.platform = a.value(QStringLiteral("platform")).toString();
        row.hostname = a.value(QStringLiteral("hostname")).toString();
        row.version = a.value(QStringLiteral("version")).toString();
        row.userId = a.value(QStringLiteral("userId")).toString();
        row.login = a.value(QStringLiteral("login")).toString();
        row.displayName = a.value(QStringLiteral("displayName")).toString();
        row.displayHandle = a.value(QStringLiteral("displayHandle")).toString();
        if (row.displayHandle.isEmpty()) {
            row.displayHandle = !row.login.isEmpty() ? row.login : row.hostname;
        }
        row.avatarUrl = a.value(QStringLiteral("avatarUrl")).toString();
        row.scopes = toStringList(a.value(QStringLiteral("scopes")).toArray());
        row.isPrimary = a.value(QStringLiteral("isPrimary")).toBool(false);
        row.includeInBadge = a.value(QStringLiteral("includeInBadge")).toBool(true);
        row.notifyOs = a.value(QStringLiteral("notifyOs")).toBool(true);
        row.minNotifyUrgency = a.value(QStringLiteral("minNotifyUrgency")).toString();

        row.doneSemantics = caps.value(QStringLiteral("doneSemantics")).toString(QStringLiteral("none"));
        row.isDestructiveDone = caps.value(QStringLiteral("isDestructiveDone")).toBool(false);
        row.isSafeForAutoDone = caps.value(QStringLiteral("isSafeForAutoDone")).toBool(false);
        row.markAsDone = caps.value(QStringLiteral("markAsDone")).toBool(false);
        row.remoteResolve = caps.value(QStringLiteral("remoteResolve")).toBool(false);
        row.unsubscribeThread = caps.value(QStringLiteral("unsubscribeThread")).toBool(false);
        row.readStateOwnership = caps.value(QStringLiteral("readStateOwnership")).toString(QStringLiteral("server"));
        row.oauthScopes = caps.value(QStringLiteral("oauthScopes")).toBool(false);
        row.detailedEnrichment = caps.value(QStringLiteral("detailedEnrichment")).toBool(false);
        row.participatingFilter = caps.value(QStringLiteral("participatingFilter")).toBool(false);

        row.scopeApplicable = scopes.value(QStringLiteral("applicable")).toBool(false);
        row.scopeHasRequired = scopes.value(QStringLiteral("hasRequired")).toBool(true);
        row.scopeHasRecommended = scopes.value(QStringLiteral("hasRecommended")).toBool(true);
        row.scopeExternallyManagedCli = scopes.value(QStringLiteral("externallyManagedCli")).toBool(false);
        row.scopeMissingRequired = toStringList(scopes.value(QStringLiteral("missingRequired")).toArray());
        row.scopeMissingRecommended = toStringList(scopes.value(QStringLiteral("missingRecommended")).toArray());

        row.unreadCount = unreadByAccount.value(id, 0);
        row.totalCount = bucket.total;
        row.hasError = bucket.hasError;
        row.errorKind = bucket.errorKind;
        row.rawErrorMessage = bucket.rawErrorMessage;
        row.ssoRequired = bucket.ssoRequired;
        row.errorMessage = bucket.hasError
            ? formatAccountError(bucket.errorKind, bucket.rawErrorMessage, bucket.ssoRequired, m_i18n.data())
            : QString();
        row.syncedAtIso = bucket.syncedAtIso;

        next.push_back(std::move(row));
    }

    const int oldCount = static_cast<int>(m_accounts.size());

    // Step 1: Remove obsolete accounts in contiguous ranges from back to front.
    int idx = static_cast<int>(m_accounts.size()) - 1;
    while (idx >= 0) {
        if (seenIds.contains(m_accounts[static_cast<std::size_t>(idx)].id)) {
            --idx;
            continue;
        }
        const int removeLast = idx;
        while (idx > 0 && !seenIds.contains(m_accounts[static_cast<std::size_t>(idx - 1)].id)) {
            --idx;
        }
        const int removeFirst = idx;
        beginRemoveRows(QModelIndex(), removeFirst, removeLast);
        m_accounts.erase(m_accounts.begin() + removeFirst, m_accounts.begin() + removeLast + 1);
        endRemoveRows();
        --idx;
    }

    // Step 2: Reorder surviving rows, insert new rows in contiguous batches, and emit
    // granular dataChanged for any modified fields (preserving sidebar & Settings scroll/selection).
    QSet<QString> survivingIds;
    survivingIds.reserve(static_cast<int>(m_accounts.size()));
    for (const auto &row : m_accounts) {
        survivingIds.insert(row.id);
    }

    const int targetCount = static_cast<int>(next.size());
    int targetIdx = 0;
    while (targetIdx < targetCount) {
        const QString &desiredId = next[static_cast<std::size_t>(targetIdx)].id;

        if (targetIdx < static_cast<int>(m_accounts.size())
            && m_accounts[static_cast<std::size_t>(targetIdx)].id == desiredId) {
            const QList<int> changed = diffChangedRoles(
                m_accounts[static_cast<std::size_t>(targetIdx)],
                next[static_cast<std::size_t>(targetIdx)]
            );
            if (!changed.isEmpty()) {
                m_accounts[static_cast<std::size_t>(targetIdx)] =
                    std::move(next[static_cast<std::size_t>(targetIdx)]);
                const QModelIndex modelIdx = index(targetIdx);
                Q_EMIT dataChanged(modelIdx, modelIdx, changed);
            }
            ++targetIdx;
            continue;
        }

        if (survivingIds.contains(desiredId)) {
            int existingIdx = -1;
            for (int search = targetIdx + 1; search < static_cast<int>(m_accounts.size()); ++search) {
                if (m_accounts[static_cast<std::size_t>(search)].id == desiredId) {
                    existingIdx = search;
                    break;
                }
            }
            if (existingIdx > targetIdx) {
                const bool moved = beginMoveRows(
                    QModelIndex(),
                    existingIdx,
                    existingIdx,
                    QModelIndex(),
                    targetIdx
                );
                Q_ASSERT(moved);
                Q_UNUSED(moved);
                AccountRow movedRow = std::move(m_accounts[static_cast<std::size_t>(existingIdx)]);
                m_accounts.erase(m_accounts.begin() + existingIdx);
                m_accounts.insert(m_accounts.begin() + targetIdx, std::move(movedRow));
                endMoveRows();

                const QList<int> changed = diffChangedRoles(
                    m_accounts[static_cast<std::size_t>(targetIdx)],
                    next[static_cast<std::size_t>(targetIdx)]
                );
                if (!changed.isEmpty()) {
                    m_accounts[static_cast<std::size_t>(targetIdx)] =
                        std::move(next[static_cast<std::size_t>(targetIdx)]);
                    const QModelIndex modelIdx = index(targetIdx);
                    Q_EMIT dataChanged(modelIdx, modelIdx, changed);
                }
                ++targetIdx;
                continue;
            }
        }

        int batchEnd = targetIdx;
        while (batchEnd + 1 < targetCount) {
            const QString &nextId = next[static_cast<std::size_t>(batchEnd + 1)].id;
            if (survivingIds.contains(nextId)) {
                break;
            }
            ++batchEnd;
        }

        beginInsertRows(QModelIndex(), targetIdx, batchEnd);
        m_accounts.insert(
            m_accounts.begin() + targetIdx,
            std::make_move_iterator(next.begin() + targetIdx),
            std::make_move_iterator(next.begin() + batchEnd + 1)
        );
        endInsertRows();
        targetIdx = batchEnd + 1;
    }

    if (static_cast<int>(m_accounts.size()) != oldCount) {
        Q_EMIT countChanged();
    }
}

QHash<QString, AccountCapabilityOverlay> AccountListModel::capabilityOverlays() const {
    QHash<QString, AccountCapabilityOverlay> map;
    map.reserve(static_cast<int>(m_accounts.size()));
    for (const auto &row : m_accounts) {
        AccountCapabilityOverlay ov;
        ov.login = row.login;
        ov.displayHandle = row.displayHandle;
        ov.platform = row.platform;
        ov.doneSemantics = row.doneSemantics;
        ov.isDestructiveDone = row.isDestructiveDone;
        ov.isSafeForAutoDone = row.isSafeForAutoDone;
        ov.readStateOwnership = row.readStateOwnership;
        ov.markAsDone = row.markAsDone;
        ov.remoteResolve = row.remoteResolve;
        ov.unsubscribeThread = row.unsubscribeThread;
        map.insert(row.id, ov);
    }
    return map;
}

QVariantMap AccountListModel::get(int index) const {
    if (index < 0 || index >= static_cast<int>(m_accounts.size())) {
        return {};
    }
    return m_accounts[static_cast<std::size_t>(index)].toVariantMap();
}

QVariantMap AccountListModel::findById(const QString &accountId) const {
    for (const auto &row : m_accounts) {
        if (row.id == accountId) {
            return row.toVariantMap();
        }
    }
    return {};
}

} // namespace forgecue

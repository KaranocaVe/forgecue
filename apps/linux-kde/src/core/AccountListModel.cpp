#include "AccountListModel.h"

#include <QStringList>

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

} // namespace

AccountListModel::AccountListModel(QObject *parent)
    : QAbstractListModel(parent) {}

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
    const auto names = roleNames();
    const auto it = names.constFind(role);
    if (it == names.constEnd()) {
        return {};
    }
    return row.value(QString::fromUtf8(it.value()));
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
        QString errorMessage;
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
            st.hasError = true;
            st.errorMessage = errVal.toObject().value(QStringLiteral("message")).toString();
        }
        bucketByAccount.insert(b.value(QStringLiteral("accountId")).toString(), st);
    }

    const auto accountsArr = snapshotJson.value(QStringLiteral("accounts")).toArray();
    std::vector<QVariantMap> next;
    next.reserve(static_cast<std::size_t>(accountsArr.size()));

    for (const auto &aVal : accountsArr) {
        if (!aVal.isObject()) {
            continue;
        }
        const auto a = aVal.toObject();
        const QString id = a.value(QStringLiteral("id")).toString();
        const auto caps = a.value(QStringLiteral("capabilities")).toObject();
        const auto scopes = a.value(QStringLiteral("scopeStatus")).toObject();
        const auto bucket = bucketByAccount.value(id);

        QVariantMap row;
        row.insert(QStringLiteral("id"), id);
        row.insert(QStringLiteral("forge"), a.value(QStringLiteral("forge")).toString());
        row.insert(QStringLiteral("method"), a.value(QStringLiteral("method")).toString());
        row.insert(QStringLiteral("methodCompact"), a.value(QStringLiteral("methodCompact")).toString());
        row.insert(QStringLiteral("methodSlug"), a.value(QStringLiteral("methodSlug")).toString());
        row.insert(QStringLiteral("platform"), a.value(QStringLiteral("platform")).toString());
        row.insert(QStringLiteral("hostname"), a.value(QStringLiteral("hostname")).toString());
        row.insert(QStringLiteral("version"), a.value(QStringLiteral("version")).toString());
        row.insert(QStringLiteral("userId"), a.value(QStringLiteral("userId")).toString());
        row.insert(QStringLiteral("login"), a.value(QStringLiteral("login")).toString());
        row.insert(QStringLiteral("displayName"), a.value(QStringLiteral("displayName")).toString());
        row.insert(QStringLiteral("avatarUrl"), a.value(QStringLiteral("avatarUrl")).toString());
        row.insert(QStringLiteral("scopes"), toStringList(a.value(QStringLiteral("scopes")).toArray()));
        row.insert(QStringLiteral("isPrimary"), a.value(QStringLiteral("isPrimary")).toBool(false));
        row.insert(QStringLiteral("includeInBadge"), a.value(QStringLiteral("includeInBadge")).toBool(true));
        row.insert(QStringLiteral("notifyOs"), a.value(QStringLiteral("notifyOs")).toBool(true));
        row.insert(QStringLiteral("minNotifyUrgency"), a.value(QStringLiteral("minNotifyUrgency")).toString());

        row.insert(QStringLiteral("doneSemantics"), caps.value(QStringLiteral("doneSemantics")).toString(QStringLiteral("none")));
        row.insert(QStringLiteral("isDestructiveDone"), caps.value(QStringLiteral("isDestructiveDone")).toBool(false));
        row.insert(QStringLiteral("isSafeForAutoDone"), caps.value(QStringLiteral("isSafeForAutoDone")).toBool(false));
        row.insert(QStringLiteral("markAsDone"), caps.value(QStringLiteral("markAsDone")).toBool(false));
        row.insert(QStringLiteral("remoteResolve"), caps.value(QStringLiteral("remoteResolve")).toBool(false));
        row.insert(QStringLiteral("unsubscribeThread"), caps.value(QStringLiteral("unsubscribeThread")).toBool(false));
        row.insert(QStringLiteral("readStateOwnership"), caps.value(QStringLiteral("readStateOwnership")).toString(QStringLiteral("server")));
        row.insert(QStringLiteral("oauthScopes"), caps.value(QStringLiteral("oauthScopes")).toBool(false));
        row.insert(QStringLiteral("detailedEnrichment"), caps.value(QStringLiteral("detailedEnrichment")).toBool(false));
        row.insert(QStringLiteral("participatingFilter"), caps.value(QStringLiteral("participatingFilter")).toBool(false));

        row.insert(QStringLiteral("scopeApplicable"), scopes.value(QStringLiteral("applicable")).toBool(false));
        row.insert(QStringLiteral("scopeHasRequired"), scopes.value(QStringLiteral("hasRequired")).toBool(true));
        row.insert(QStringLiteral("scopeHasRecommended"), scopes.value(QStringLiteral("hasRecommended")).toBool(true));
        row.insert(QStringLiteral("scopeExternallyManagedCli"), scopes.value(QStringLiteral("externallyManagedCli")).toBool(false));
        row.insert(QStringLiteral("scopeMissingRequired"), toStringList(scopes.value(QStringLiteral("missingRequired")).toArray()));
        row.insert(QStringLiteral("scopeMissingRecommended"), toStringList(scopes.value(QStringLiteral("missingRecommended")).toArray()));

        row.insert(QStringLiteral("unreadCount"), unreadByAccount.value(id, 0));
        row.insert(QStringLiteral("totalCount"), bucket.total);
        row.insert(QStringLiteral("hasError"), bucket.hasError);
        row.insert(QStringLiteral("errorMessage"), bucket.errorMessage);
        row.insert(QStringLiteral("ssoRequired"), bucket.ssoRequired);
        row.insert(QStringLiteral("syncedAtIso"), bucket.syncedAtIso);

        next.push_back(std::move(row));
    }

    beginResetModel();
    m_accounts = std::move(next);
    endResetModel();
    Q_EMIT countChanged();
}

QHash<QString, AccountCapabilityOverlay> AccountListModel::capabilityOverlays() const {
    QHash<QString, AccountCapabilityOverlay> map;
    for (const auto &row : m_accounts) {
        AccountCapabilityOverlay ov;
        ov.login = row.value(QStringLiteral("login")).toString();
        ov.platform = row.value(QStringLiteral("platform")).toString();
        ov.doneSemantics = row.value(QStringLiteral("doneSemantics")).toString();
        ov.isDestructiveDone = row.value(QStringLiteral("isDestructiveDone")).toBool();
        ov.isSafeForAutoDone = row.value(QStringLiteral("isSafeForAutoDone")).toBool();
        ov.readStateOwnership = row.value(QStringLiteral("readStateOwnership")).toString();
        ov.markAsDone = row.value(QStringLiteral("markAsDone")).toBool();
        ov.remoteResolve = row.value(QStringLiteral("remoteResolve")).toBool();
        ov.unsubscribeThread = row.value(QStringLiteral("unsubscribeThread")).toBool();
        map.insert(row.value(QStringLiteral("id")).toString(), ov);
    }
    return map;
}

QVariantMap AccountListModel::get(int index) const {
    if (index < 0 || index >= static_cast<int>(m_accounts.size())) {
        return {};
    }
    return m_accounts[static_cast<std::size_t>(index)];
}

QVariantMap AccountListModel::findById(const QString &accountId) const {
    for (const auto &row : m_accounts) {
        if (row.value(QStringLiteral("id")).toString() == accountId) {
            return row;
        }
    }
    return {};
}

} // namespace forgecue

#pragma once

#include "NotificationListModel.h"

#include <QAbstractListModel>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class AccountListModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Roles {
        IdRole = Qt::UserRole + 1,
        ForgeRole,
        MethodRole,
        MethodCompactRole,
        MethodSlugRole,
        PlatformRole,
        HostnameRole,
        VersionRole,
        UserIdRole,
        LoginRole,
        DisplayNameRole,
        AvatarUrlRole,
        ScopesRole,
        IsPrimaryRole,
        IncludeInBadgeRole,
        NotifyOsRole,
        MinNotifyUrgencyRole,
        // Capabilities
        DoneSemanticsRole,
        IsDestructiveDoneRole,
        IsSafeForAutoDoneRole,
        MarkAsDoneRole,
        RemoteResolveRole,
        UnsubscribeThreadRole,
        ReadStateOwnershipRole,
        OAuthScopesRole,
        DetailedEnrichmentRole,
        ParticipatingFilterRole,
        // Scope status
        ScopeApplicableRole,
        ScopeHasRequiredRole,
        ScopeHasRecommendedRole,
        ScopeExternallyManagedCliRole,
        ScopeMissingRequiredRole,
        ScopeMissingRecommendedRole,
        // Live runtime metrics from snapshot
        UnreadCountRole,
        TotalCountRole,
        HasErrorRole,
        ErrorMessageRole,
        SsoRequiredRole,
        SyncedAtIsoRole,
    };
    Q_ENUM(Roles)

    explicit AccountListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    void replaceFromSnapshot(const QJsonObject &snapshotJson);
    QHash<QString, AccountCapabilityOverlay> capabilityOverlays() const;

    Q_INVOKABLE QVariantMap get(int index) const;
    Q_INVOKABLE QVariantMap findById(const QString &accountId) const;

Q_SIGNALS:
    void countChanged();

private:
    std::vector<QVariantMap> m_accounts;
};

} // namespace forgecue

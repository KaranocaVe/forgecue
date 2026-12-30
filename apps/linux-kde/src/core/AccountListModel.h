#pragma once

#include "NotificationListModel.h"

#include <QAbstractListModel>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class I18nHelper;

struct AccountRow {
    QString id;
    QString forge;
    QString method;
    QString methodCompact;
    QString methodSlug;
    QString platform;
    QString hostname;
    QString version;
    QString userId;
    QString login;
    QString displayName;
    QString displayHandle;
    QString avatarUrl;
    QStringList scopes;
    bool isPrimary = false;
    bool includeInBadge = true;
    bool notifyOs = true;
    QString minNotifyUrgency;

    // Capabilities
    QString doneSemantics = QStringLiteral("none");
    bool isDestructiveDone = false;
    bool isSafeForAutoDone = false;
    bool markAsDone = false;
    bool remoteResolve = false;
    bool unsubscribeThread = false;
    QString readStateOwnership = QStringLiteral("server");
    bool oauthScopes = false;
    bool detailedEnrichment = false;
    bool participatingFilter = false;

    // Scope status
    bool scopeApplicable = false;
    bool scopeHasRequired = true;
    bool scopeHasRecommended = true;
    bool scopeExternallyManagedCli = false;
    QStringList scopeMissingRequired;
    QStringList scopeMissingRecommended;

    // Live runtime metrics from snapshot
    int unreadCount = 0;
    int totalCount = 0;
    bool hasError = false;
    QString errorKind;
    QString rawErrorMessage;
    QString errorMessage;
    bool ssoRequired = false;
    QString syncedAtIso;

    QVariantMap toVariantMap() const;
};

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
        DisplayHandleRole,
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

    void setI18nHelper(I18nHelper *i18n);
    void relocalizeErrors();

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
    QPointer<I18nHelper> m_i18n;
    std::vector<AccountRow> m_accounts;
};

} // namespace forgecue

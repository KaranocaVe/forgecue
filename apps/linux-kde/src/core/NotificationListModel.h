#pragma once

#include <QAbstractListModel>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class I18nHelper;

struct AccountCapabilityOverlay {
    QString login;
    QString platform;
    QString doneSemantics;
    QString readStateOwnership;
    bool isDestructiveDone = false;
    bool isSafeForAutoDone = false;
    bool markAsDone = false;
    bool remoteResolve = false;
    bool unsubscribeThread = false;
};

struct NotificationGroupMeta {
    QString key;
    QString groupBy;
    QString title;
    QString subtitle;
    QString accountId;
    QString repoFullName;
    QString htmlUrl;
    QString doneSemantics;
    int unreadCount = 0;
    int totalCount = 0;
    int safeDoneCount = 0;
    bool allSafeDoneLocalDismiss = false;
};

class NotificationListModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    Q_PROPERTY(int groupRevision READ groupRevision NOTIFY groupMetadataChanged)

public:
    enum Roles {
        IdRole = Qt::UserRole + 1,
        CompositeKeyRole,
        AccountIdRole,
        ForgeRole,
        SourceCategoryRole,
        ContainerKindRole,
        UrgencyRole,
        ExcerptRole,
        UnreadRole,
        UpdatedAtIsoRole,
        UpdatedAtEpochMsRole,
        RelativeTimeRole,
        ReasonRole,
        TitleRole,
        SubjectTypeRole,
        IdentifierRole,
        StateRole,
        HtmlUrlRole,
        RepoNameRole,
        RepoFullNameRole,
        RepoHtmlUrlRole,
        RepoOwnerLoginRole,
        RepoOwnerAvatarUrlRole,
        DisplayContainerNameRole,
        ActorLoginRole,
        ActorNameRole,
        ActorAvatarUrlRole,
        ActorIsBotRole,
        DisplayActorLabelRole,
        CommentCountRole,
        ReactionsCountRole,
        ReactionsRole,
        LabelsRole,
        LabelCountRole,
        MilestoneTitleRole,
        MilestoneOpenRole,
        ChecksStatusRole,
        ChecksPassedRole,
        ChecksFailedRole,
        ChecksTotalRole,
        ReviewDecisionRole,
        ReviewRequestedRole,
        ReviewersRole,
        IssueTypeNameRole,
        IssueStatusNameRole,
        IssueStatusKindRole,
        IssueFieldsRole,
        ParentIssueNumberRole,
        ParentIssueUrlRole,
        SubIssuesCompletedRole,
        SubIssuesTotalRole,
        LinkedIssuesCountRole,
        IsStackedRole,
        StackPositionRole,
        StackDepthRole,
        EnrichedRole,
        // Group roles for ListView.section
        GroupKeyRole,
        GroupByRole,
        GroupTitleRole,
        GroupSubtitleRole,
        GroupUnreadCountRole,
        GroupAccountIdRole,
        GroupRepoFullNameRole,
        GroupHtmlUrlRole,
        // Joined account capability roles
        DoneSemanticsRole,
        IsDestructiveDoneRole,
        IsSafeForAutoDoneRole,
        CanMarkDoneRole,
        CanResolveRole,
        CanUnsubscribeRole,
        ReadStateOwnershipRole,
        AccountLoginRole,
        AccountPlatformRole,
    };
    Q_ENUM(Roles)

    explicit NotificationListModel(QObject *parent = nullptr);

    void setI18nHelper(I18nHelper *i18n);
    void refreshRelativeTimes();

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    int groupRevision() const { return m_groupRevision; }

    void replaceFromGroups(
        const QJsonArray &groupsJson,
        const QHash<QString, AccountCapabilityOverlay> &accountOverlays
    );
    void clear();

    Q_INVOKABLE QVariantMap get(int index) const;
    Q_INVOKABLE QVariantMap findByCompositeKey(const QString &compositeKey) const;
    Q_INVOKABLE int indexOfCompositeKey(const QString &compositeKey) const;
    Q_INVOKABLE QVariantMap groupInfoForKey(const QString &groupKey) const;
    Q_INVOKABLE QVariantMap groupInfoForTitle(const QString &groupTitle) const;
    Q_INVOKABLE QVariantList unreadItemsForGroup(const QString &groupKey) const;
    Q_INVOKABLE QVariantList safeDoneItemsForGroup(const QString &groupKey) const;

    static QString formatRelativeTime(qint64 epochMs, const I18nHelper *i18n = nullptr);

Q_SIGNALS:
    void countChanged();
    void groupMetadataChanged();

private:
    static QVariantMap groupMetaToMap(const NotificationGroupMeta &meta);

    QPointer<I18nHelper> m_i18n;
    std::vector<QVariantMap> m_items;
    QHash<QString, NotificationGroupMeta> m_groupsByKey;
    int m_groupRevision = 0;
};

} // namespace forgecue

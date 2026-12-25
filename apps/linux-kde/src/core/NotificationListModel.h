#pragma once

#include <QAbstractListModel>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

#include <vector>

namespace forgecue {

struct AccountCapabilityOverlay {
    QString login;
    QString platform;
    QString doneSemantics;
    QString readStateOwnership;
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
};

class NotificationListModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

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
        ActorLoginRole,
        ActorNameRole,
        ActorAvatarUrlRole,
        ActorIsBotRole,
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
        CanMarkDoneRole,
        CanResolveRole,
        CanUnsubscribeRole,
        ReadStateOwnershipRole,
        AccountLoginRole,
        AccountPlatformRole,
    };
    Q_ENUM(Roles)

    explicit NotificationListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    void replaceFromGroups(
        const QJsonArray &groupsJson,
        const QHash<QString, AccountCapabilityOverlay> &accountOverlays
    );
    void clear();

    Q_INVOKABLE QVariantMap get(int index) const;
    Q_INVOKABLE QVariantMap findByCompositeKey(const QString &compositeKey) const;
    Q_INVOKABLE int indexOfCompositeKey(const QString &compositeKey) const;
    Q_INVOKABLE QVariantMap groupInfoForTitle(const QString &groupTitle) const;

    static QString formatRelativeTime(qint64 epochMs);

Q_SIGNALS:
    void countChanged();

private:
    std::vector<QVariantMap> m_items;
    QHash<QString, NotificationGroupMeta> m_groupsByTitle;
};

} // namespace forgecue

#pragma once

#include <QAbstractListModel>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class I18nHelper;

struct AccountCapabilityOverlay {
    QString login;
    QString displayHandle;
    QString platform;
    QString doneSemantics = QStringLiteral("none");
    QString readStateOwnership = QStringLiteral("server");
    bool isDestructiveDone = false;
    bool isSafeForAutoDone = false;
    bool markAsDone = false;
    bool remoteResolve = false;
    bool unsubscribeThread = false;
};

struct NotificationEligibility {
    bool canMarkRead = false;
    bool canMarkDone = false;
    bool isDestructiveDone = false;
    bool isSafeForAutoDone = false;
    QString doneSemantics = QStringLiteral("none");
    bool canResolve = false;
    bool canUnsubscribe = false;

    bool operator==(const NotificationEligibility &) const = default;
    QVariantMap toVariantMap() const;
};

struct NotificationRow {
    QString id;
    QString compositeKey;
    QString accountId;
    QString forge;
    QString sourceCategory;
    QString containerKind;
    QString urgency;
    QString excerpt;
    bool unread = false;
    QString updatedAtIso;
    qint64 updatedAtEpochMs = 0;
    QString relativeTime;
    QString reason;
    QString title;
    QString subjectType;
    QString identifier;
    QString state;
    QString htmlUrl;
    QString repoName;
    QString repoFullName;
    QString repoHtmlUrl;
    QString repoOwnerLogin;
    QString repoOwnerAvatarUrl;
    QString displayContainerName;
    QString actorLogin;
    QString actorName;
    QString actorAvatarUrl;
    bool actorIsBot = false;
    QString displayActorLabel;
    int commentCount = -1;
    int reactionsCount = 0;
    QVariantList reactions;
    QVariantList labels;
    int labelCount = 0;
    QString milestoneTitle;
    bool milestoneOpen = true;
    QString checksStatus;
    int checksPassed = 0;
    int checksFailed = 0;
    int checksTotal = 0;
    QString reviewDecision;
    QStringList reviewRequested;
    QVariantList reviewers;
    QString issueTypeName;
    QString issueStatusName;
    QString issueStatusKind;
    QVariantList issueFields;
    qint64 parentIssueNumber = 0;
    QString parentIssueUrl;
    int subIssuesCompleted = -1;
    int subIssuesTotal = -1;
    int linkedIssuesCount = 0;
    bool isStacked = false;
    int stackPosition = 0;
    int stackDepth = 0;
    bool enriched = false;

    // Group metadata
    QString groupKey;
    QString groupBy;
    QString groupTitle;
    QString groupSubtitle;
    int groupUnreadCount = 0;
    QString groupAccountId;
    QString groupRepoFullName;
    QString groupHtmlUrl;

    // Bridge 0.8.0 canonical eligibility, tones & local in-flight state
    NotificationEligibility eligibility;
    QString stateTone = QStringLiteral("neutral");
    QString urgencyTone = QStringLiteral("neutral");
    bool isInFlight = false;

    // Account overlay metadata
    QString readStateOwnership = QStringLiteral("server");
    QString accountLogin;
    QString accountDisplayHandle;
    QString accountPlatform;

    QVariantMap toVariantMap() const;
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
        // Canonical Bridge 0.8.0 eligibility, semantic tones & in-flight state
        CanMarkReadRole,
        DoneSemanticsRole,
        IsDestructiveDoneRole,
        IsSafeForAutoDoneRole,
        CanMarkDoneRole,
        CanResolveRole,
        CanUnsubscribeRole,
        EligibilityRole,
        StateToneRole,
        UrgencyToneRole,
        IsInFlightRole,
        // Joined account overlay metadata
        ReadStateOwnershipRole,
        AccountLoginRole,
        AccountDisplayHandleRole,
        AccountPlatformRole,
    };
    Q_ENUM(Roles)

    explicit NotificationListModel(QObject *parent = nullptr);

    void setI18nHelper(I18nHelper *i18n);
    void refreshRelativeTimes();
    void setInFlightKeys(const QSet<QString> &inFlightKeys);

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
    std::vector<NotificationRow> m_items;
    QSet<QString> m_inFlightKeys;
    QHash<QString, NotificationGroupMeta> m_groupsByKey;
    int m_groupRevision = 0;
};

} // namespace forgecue

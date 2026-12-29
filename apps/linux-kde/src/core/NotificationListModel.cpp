#include "NotificationListModel.h"

#include "platform/I18nHelper.h"

#include <QDateTime>
#include <QJsonValue>
#include <QLocale>
#include <QSet>

#include <iterator>
#include <utility>

namespace forgecue {

namespace {

QVariantList jsonArrayToVariantList(const QJsonArray &arr) {
    QVariantList list;
    list.reserve(arr.size());
    for (const auto &v : arr) {
        list.append(v.toVariant());
    }
    return list;
}

QStringList jsonArrayToStringList(const QJsonArray &arr) {
    QStringList list;
    list.reserve(arr.size());
    for (const auto &v : arr) {
        if (v.isString()) {
            list.append(v.toString());
        }
    }
    return list;
}

QVariantMap buildRow(
    const QJsonObject &n,
    const NotificationGroupMeta &group,
    const QHash<QString, AccountCapabilityOverlay> &overlays,
    const I18nHelper *i18n
) {
    QVariantMap row;
    const QString accountId = n.value(QStringLiteral("accountId")).toString();
    const qint64 epochMs = n.value(QStringLiteral("updatedAtEpochMs")).toInteger(0);

    row.insert(QStringLiteral("id"), n.value(QStringLiteral("id")).toString());
    row.insert(QStringLiteral("compositeKey"), n.value(QStringLiteral("compositeKey")).toString());
    row.insert(QStringLiteral("accountId"), accountId);
    row.insert(QStringLiteral("forge"), n.value(QStringLiteral("forge")).toString());
    row.insert(QStringLiteral("sourceCategory"), n.value(QStringLiteral("sourceCategory")).toString());
    row.insert(QStringLiteral("containerKind"), n.value(QStringLiteral("containerKind")).toString());
    row.insert(QStringLiteral("urgency"), n.value(QStringLiteral("urgency")).toString());
    row.insert(QStringLiteral("excerpt"), n.value(QStringLiteral("excerpt")).toString());
    row.insert(QStringLiteral("unread"), n.value(QStringLiteral("unread")).toBool(false));
    row.insert(QStringLiteral("updatedAtIso"), n.value(QStringLiteral("updatedAtIso")).toString());
    row.insert(QStringLiteral("updatedAtEpochMs"), epochMs);
    row.insert(QStringLiteral("relativeTime"), NotificationListModel::formatRelativeTime(epochMs, i18n));
    row.insert(QStringLiteral("reason"), n.value(QStringLiteral("reason")).toString());
    row.insert(QStringLiteral("title"), n.value(QStringLiteral("title")).toString());
    row.insert(QStringLiteral("subjectType"), n.value(QStringLiteral("subjectType")).toString());
    row.insert(QStringLiteral("identifier"), n.value(QStringLiteral("identifier")).toString());
    row.insert(QStringLiteral("state"), n.value(QStringLiteral("state")).toString());
    row.insert(QStringLiteral("htmlUrl"), n.value(QStringLiteral("htmlUrl")).toString());
    row.insert(QStringLiteral("repoName"), n.value(QStringLiteral("repoName")).toString());
    row.insert(QStringLiteral("repoFullName"), n.value(QStringLiteral("repoFullName")).toString());
    row.insert(QStringLiteral("repoHtmlUrl"), n.value(QStringLiteral("repoHtmlUrl")).toString());
    row.insert(QStringLiteral("repoOwnerLogin"), n.value(QStringLiteral("repoOwnerLogin")).toString());
    row.insert(QStringLiteral("repoOwnerAvatarUrl"), n.value(QStringLiteral("repoOwnerAvatarUrl")).toString());
    row.insert(QStringLiteral("displayContainerName"), n.value(QStringLiteral("displayContainerName")).toString());
    row.insert(QStringLiteral("actorLogin"), n.value(QStringLiteral("actorLogin")).toString());
    row.insert(QStringLiteral("actorName"), n.value(QStringLiteral("actorName")).toString());
    row.insert(QStringLiteral("actorAvatarUrl"), n.value(QStringLiteral("actorAvatarUrl")).toString());
    row.insert(QStringLiteral("actorIsBot"), n.value(QStringLiteral("actorIsBot")).toBool(false));
    row.insert(QStringLiteral("displayActorLabel"), n.value(QStringLiteral("displayActorLabel")).toString());
    row.insert(QStringLiteral("commentCount"), n.value(QStringLiteral("commentCount")).toInt(-1));
    row.insert(QStringLiteral("reactionsCount"), n.value(QStringLiteral("reactionsCount")).toInt(0));
    row.insert(QStringLiteral("reactions"), jsonArrayToVariantList(n.value(QStringLiteral("reactions")).toArray()));
    row.insert(QStringLiteral("labels"), jsonArrayToVariantList(n.value(QStringLiteral("labels")).toArray()));
    row.insert(QStringLiteral("labelCount"), n.value(QStringLiteral("labelCount")).toInt(0));
    row.insert(QStringLiteral("milestoneTitle"), n.value(QStringLiteral("milestoneTitle")).toString());
    row.insert(QStringLiteral("milestoneOpen"), n.value(QStringLiteral("milestoneOpen")).toBool(true));
    row.insert(QStringLiteral("checksStatus"), n.value(QStringLiteral("checksStatus")).toString());
    row.insert(QStringLiteral("checksPassed"), n.value(QStringLiteral("checksPassed")).toInt(0));
    row.insert(QStringLiteral("checksFailed"), n.value(QStringLiteral("checksFailed")).toInt(0));
    row.insert(QStringLiteral("checksTotal"), n.value(QStringLiteral("checksTotal")).toInt(0));
    row.insert(QStringLiteral("reviewDecision"), n.value(QStringLiteral("reviewDecision")).toString());
    row.insert(QStringLiteral("reviewRequested"), jsonArrayToStringList(n.value(QStringLiteral("reviewRequested")).toArray()));
    row.insert(QStringLiteral("reviewers"), jsonArrayToVariantList(n.value(QStringLiteral("reviewers")).toArray()));
    row.insert(QStringLiteral("issueTypeName"), n.value(QStringLiteral("issueTypeName")).toString());
    row.insert(QStringLiteral("issueStatusName"), n.value(QStringLiteral("issueStatusName")).toString());
    row.insert(QStringLiteral("issueStatusKind"), n.value(QStringLiteral("issueStatusKind")).toString());
    row.insert(QStringLiteral("issueFields"), jsonArrayToVariantList(n.value(QStringLiteral("issueFields")).toArray()));
    row.insert(QStringLiteral("parentIssueNumber"), n.value(QStringLiteral("parentIssueNumber")).toInteger(0));
    row.insert(QStringLiteral("parentIssueUrl"), n.value(QStringLiteral("parentIssueUrl")).toString());
    row.insert(QStringLiteral("subIssuesCompleted"), n.value(QStringLiteral("subIssuesCompleted")).toInt(-1));
    row.insert(QStringLiteral("subIssuesTotal"), n.value(QStringLiteral("subIssuesTotal")).toInt(-1));
    row.insert(QStringLiteral("linkedIssuesCount"), n.value(QStringLiteral("linkedIssuesCount")).toInt(0));
    row.insert(QStringLiteral("isStacked"), n.value(QStringLiteral("isStacked")).toBool(false));
    row.insert(QStringLiteral("stackPosition"), n.value(QStringLiteral("stackPosition")).toInt(0));
    row.insert(QStringLiteral("stackDepth"), n.value(QStringLiteral("stackDepth")).toInt(0));
    row.insert(QStringLiteral("enriched"), n.value(QStringLiteral("enriched")).toBool(false));

    // Group metadata
    row.insert(QStringLiteral("groupKey"), group.key);
    row.insert(QStringLiteral("groupBy"), group.groupBy);
    row.insert(QStringLiteral("groupTitle"), group.title);
    row.insert(QStringLiteral("groupSubtitle"), group.subtitle);
    row.insert(QStringLiteral("groupUnreadCount"), group.unreadCount);
    row.insert(QStringLiteral("groupAccountId"), group.accountId);
    row.insert(QStringLiteral("groupRepoFullName"), group.repoFullName);
    row.insert(QStringLiteral("groupHtmlUrl"), group.htmlUrl);

    // Account capabilities overlay (strictly Core capability booleans)
    const auto it = overlays.constFind(accountId);
    if (it != overlays.constEnd()) {
        row.insert(QStringLiteral("doneSemantics"), it->doneSemantics);
        row.insert(QStringLiteral("isDestructiveDone"), it->isDestructiveDone);
        row.insert(QStringLiteral("isSafeForAutoDone"), it->isSafeForAutoDone);
        row.insert(QStringLiteral("canMarkDone"), it->markAsDone);
        row.insert(QStringLiteral("canResolve"), it->remoteResolve);
        row.insert(QStringLiteral("canUnsubscribe"), it->unsubscribeThread);
        row.insert(QStringLiteral("readStateOwnership"), it->readStateOwnership);
        row.insert(QStringLiteral("accountLogin"), it->login);
        row.insert(QStringLiteral("accountPlatform"), it->platform);
    } else {
        row.insert(QStringLiteral("doneSemantics"), QStringLiteral("none"));
        row.insert(QStringLiteral("isDestructiveDone"), false);
        row.insert(QStringLiteral("isSafeForAutoDone"), false);
        row.insert(QStringLiteral("canMarkDone"), false);
        row.insert(QStringLiteral("canResolve"), false);
        row.insert(QStringLiteral("canUnsubscribe"), false);
        row.insert(QStringLiteral("readStateOwnership"), QStringLiteral("server"));
        row.insert(QStringLiteral("accountLogin"), QString());
        row.insert(QStringLiteral("accountPlatform"), QString());
    }

    return row;
}

QList<int> diffChangedRoles(
    const QVariantMap &oldRow,
    const QVariantMap &newRow,
    const QHash<int, QByteArray> &roles
) {
    QList<int> changed;
    for (auto it = roles.cbegin(); it != roles.cend(); ++it) {
        const QString key = QString::fromUtf8(it.value());
        if (oldRow.value(key) != newRow.value(key)) {
            changed.append(it.key());
        }
    }
    return changed;
}

QString rowKey(const QVariantMap &row) {
    return row.value(QStringLiteral("compositeKey")).toString();
}

} // namespace

NotificationListModel::NotificationListModel(QObject *parent)
    : QAbstractListModel(parent) {}

void NotificationListModel::setI18nHelper(I18nHelper *i18n) {
    if (m_i18n == i18n) {
        return;
    }
    m_i18n = i18n;
    refreshRelativeTimes();
}

void NotificationListModel::refreshRelativeTimes() {
    if (m_items.empty()) {
        return;
    }
    for (auto &row : m_items) {
        const qint64 epochMs = row.value(QStringLiteral("updatedAtEpochMs")).toLongLong();
        row.insert(QStringLiteral("relativeTime"), formatRelativeTime(epochMs, m_i18n.data()));
    }
    Q_EMIT dataChanged(
        index(0),
        index(static_cast<int>(m_items.size()) - 1),
        {RelativeTimeRole}
    );
}

int NotificationListModel::rowCount(const QModelIndex &parent) const {
    if (parent.isValid()) {
        return 0;
    }
    return static_cast<int>(m_items.size());
}

QVariant NotificationListModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= static_cast<int>(m_items.size())) {
        return {};
    }
    const auto &row = m_items[static_cast<std::size_t>(index.row())];
    const auto names = roleNames();
    const auto it = names.constFind(role);
    if (it == names.constEnd()) {
        return {};
    }
    return row.value(QString::fromUtf8(it.value()));
}

QHash<int, QByteArray> NotificationListModel::roleNames() const {
    static const QHash<int, QByteArray> kRoles = {
        {IdRole, "id"},
        {CompositeKeyRole, "compositeKey"},
        {AccountIdRole, "accountId"},
        {ForgeRole, "forge"},
        {SourceCategoryRole, "sourceCategory"},
        {ContainerKindRole, "containerKind"},
        {UrgencyRole, "urgency"},
        {ExcerptRole, "excerpt"},
        {UnreadRole, "unread"},
        {UpdatedAtIsoRole, "updatedAtIso"},
        {UpdatedAtEpochMsRole, "updatedAtEpochMs"},
        {RelativeTimeRole, "relativeTime"},
        {ReasonRole, "reason"},
        {TitleRole, "title"},
        {SubjectTypeRole, "subjectType"},
        {IdentifierRole, "identifier"},
        {StateRole, "state"},
        {HtmlUrlRole, "htmlUrl"},
        {RepoNameRole, "repoName"},
        {RepoFullNameRole, "repoFullName"},
        {RepoHtmlUrlRole, "repoHtmlUrl"},
        {RepoOwnerLoginRole, "repoOwnerLogin"},
        {RepoOwnerAvatarUrlRole, "repoOwnerAvatarUrl"},
        {DisplayContainerNameRole, "displayContainerName"},
        {ActorLoginRole, "actorLogin"},
        {ActorNameRole, "actorName"},
        {ActorAvatarUrlRole, "actorAvatarUrl"},
        {ActorIsBotRole, "actorIsBot"},
        {DisplayActorLabelRole, "displayActorLabel"},
        {CommentCountRole, "commentCount"},
        {ReactionsCountRole, "reactionsCount"},
        {ReactionsRole, "reactions"},
        {LabelsRole, "labels"},
        {LabelCountRole, "labelCount"},
        {MilestoneTitleRole, "milestoneTitle"},
        {MilestoneOpenRole, "milestoneOpen"},
        {ChecksStatusRole, "checksStatus"},
        {ChecksPassedRole, "checksPassed"},
        {ChecksFailedRole, "checksFailed"},
        {ChecksTotalRole, "checksTotal"},
        {ReviewDecisionRole, "reviewDecision"},
        {ReviewRequestedRole, "reviewRequested"},
        {ReviewersRole, "reviewers"},
        {IssueTypeNameRole, "issueTypeName"},
        {IssueStatusNameRole, "issueStatusName"},
        {IssueStatusKindRole, "issueStatusKind"},
        {IssueFieldsRole, "issueFields"},
        {ParentIssueNumberRole, "parentIssueNumber"},
        {ParentIssueUrlRole, "parentIssueUrl"},
        {SubIssuesCompletedRole, "subIssuesCompleted"},
        {SubIssuesTotalRole, "subIssuesTotal"},
        {LinkedIssuesCountRole, "linkedIssuesCount"},
        {IsStackedRole, "isStacked"},
        {StackPositionRole, "stackPosition"},
        {StackDepthRole, "stackDepth"},
        {EnrichedRole, "enriched"},
        {GroupKeyRole, "groupKey"},
        {GroupByRole, "groupBy"},
        {GroupTitleRole, "groupTitle"},
        {GroupSubtitleRole, "groupSubtitle"},
        {GroupUnreadCountRole, "groupUnreadCount"},
        {GroupAccountIdRole, "groupAccountId"},
        {GroupRepoFullNameRole, "groupRepoFullName"},
        {GroupHtmlUrlRole, "groupHtmlUrl"},
        {DoneSemanticsRole, "doneSemantics"},
        {IsDestructiveDoneRole, "isDestructiveDone"},
        {IsSafeForAutoDoneRole, "isSafeForAutoDone"},
        {CanMarkDoneRole, "canMarkDone"},
        {CanResolveRole, "canResolve"},
        {CanUnsubscribeRole, "canUnsubscribe"},
        {ReadStateOwnershipRole, "readStateOwnership"},
        {AccountLoginRole, "accountLogin"},
        {AccountPlatformRole, "accountPlatform"},
    };
    return kRoles;
}

void NotificationListModel::replaceFromGroups(
    const QJsonArray &groupsJson,
    const QHash<QString, AccountCapabilityOverlay> &accountOverlays
) {
    std::vector<QVariantMap> nextItems;
    QHash<QString, NotificationGroupMeta> nextGroupsByKey;
    QSet<QString> seenKeys;

    for (const auto &gVal : groupsJson) {
        if (!gVal.isObject()) {
            continue;
        }
        const auto gObj = gVal.toObject();
        const auto notifs = gObj.value(QStringLiteral("notifications")).toArray();

        NotificationGroupMeta meta;
        meta.key = gObj.value(QStringLiteral("key")).toString();
        meta.groupBy = gObj.value(QStringLiteral("groupBy")).toString();
        meta.title = gObj.value(QStringLiteral("title")).toString();
        meta.subtitle = gObj.value(QStringLiteral("subtitle")).toString();
        meta.accountId = gObj.value(QStringLiteral("accountId")).toString();
        meta.htmlUrl = gObj.value(QStringLiteral("htmlUrl")).toString();
        meta.unreadCount = 0;
        meta.totalCount = 0;
        meta.safeDoneCount = 0;
        meta.allSafeDoneLocalDismiss = false;

        if (meta.groupBy == QStringLiteral("REPOSITORY") && !notifs.isEmpty()) {
            meta.repoFullName = notifs.first().toObject().value(QStringLiteral("repoFullName")).toString();
            if (meta.accountId.isEmpty()) {
                meta.accountId = notifs.first().toObject().value(QStringLiteral("accountId")).toString();
            }
            const auto ovIt = accountOverlays.constFind(meta.accountId);
            if (ovIt != accountOverlays.constEnd()) {
                meta.doneSemantics = ovIt->doneSemantics;
            }
        }
        if (meta.key.isEmpty()) {
            meta.key = QStringLiteral("%1:%2:%3").arg(meta.groupBy, meta.accountId, meta.title);
        }

        int localDismissCount = 0;
        const std::size_t groupStart = nextItems.size();
        for (const auto &nVal : notifs) {
            if (!nVal.isObject()) {
                continue;
            }
            QVariantMap row = buildRow(nVal.toObject(), meta, accountOverlays, m_i18n.data());
            const QString key = rowKey(row);
            if (key.isEmpty() || seenKeys.contains(key)) {
                continue;
            }
            seenKeys.insert(key);

            meta.totalCount++;
            if (row.value(QStringLiteral("unread")).toBool()) {
                meta.unreadCount++;
            }
            if (row.value(QStringLiteral("isSafeForAutoDone")).toBool()) {
                meta.safeDoneCount++;
                if (row.value(QStringLiteral("doneSemantics")).toString() == QStringLiteral("local_dismiss")) {
                    localDismissCount++;
                }
            }
            nextItems.push_back(std::move(row));
        }

        meta.allSafeDoneLocalDismiss = (meta.safeDoneCount > 0 && localDismissCount == meta.safeDoneCount);
        for (std::size_t i = groupStart; i < nextItems.size(); ++i) {
            nextItems[i].insert(QStringLiteral("groupUnreadCount"), meta.unreadCount);
        }

        nextGroupsByKey.insert(meta.key, meta);
    }

    const int oldCount = static_cast<int>(m_items.size());
    const auto roles = roleNames();

    // Merge upcoming group metadata before row mutations so live section delegates
    // never read empty metadata mid-transition.
    for (auto it = nextGroupsByKey.cbegin(); it != nextGroupsByKey.cend(); ++it) {
        m_groupsByKey.insert(it.key(), it.value());
    }

    // Step 1: Remove obsolete rows in contiguous ranges from back to front.
    int idx = static_cast<int>(m_items.size()) - 1;
    while (idx >= 0) {
        if (seenKeys.contains(rowKey(m_items[static_cast<std::size_t>(idx)]))) {
            --idx;
            continue;
        }
        const int removeLast = idx;
        while (idx > 0 && !seenKeys.contains(rowKey(m_items[static_cast<std::size_t>(idx - 1)]))) {
            --idx;
        }
        const int removeFirst = idx;
        beginRemoveRows(QModelIndex(), removeFirst, removeLast);
        m_items.erase(m_items.begin() + removeFirst, m_items.begin() + removeLast + 1);
        endRemoveRows();
        --idx;
    }

    // Step 2: Reorder surviving rows, insert new rows in contiguous batches, and emit
    // granular dataChanged for any modified role values.
    QSet<QString> survivingKeys;
    survivingKeys.reserve(static_cast<int>(m_items.size()));
    for (const auto &row : m_items) {
        survivingKeys.insert(rowKey(row));
    }

    const int targetCount = static_cast<int>(nextItems.size());
    int targetIdx = 0;
    while (targetIdx < targetCount) {
        const QString desiredKey = rowKey(nextItems[static_cast<std::size_t>(targetIdx)]);

        if (targetIdx < static_cast<int>(m_items.size())
            && rowKey(m_items[static_cast<std::size_t>(targetIdx)]) == desiredKey) {
            const QList<int> changed = diffChangedRoles(
                m_items[static_cast<std::size_t>(targetIdx)],
                nextItems[static_cast<std::size_t>(targetIdx)],
                roles
            );
            if (!changed.isEmpty()) {
                m_items[static_cast<std::size_t>(targetIdx)] =
                    std::move(nextItems[static_cast<std::size_t>(targetIdx)]);
                const QModelIndex modelIdx = index(targetIdx);
                Q_EMIT dataChanged(modelIdx, modelIdx, changed);
            }
            ++targetIdx;
            continue;
        }

        if (survivingKeys.contains(desiredKey)) {
            int existingIdx = -1;
            for (int search = targetIdx + 1; search < static_cast<int>(m_items.size()); ++search) {
                if (rowKey(m_items[static_cast<std::size_t>(search)]) == desiredKey) {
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
                QVariantMap movedRow = std::move(m_items[static_cast<std::size_t>(existingIdx)]);
                m_items.erase(m_items.begin() + existingIdx);
                m_items.insert(m_items.begin() + targetIdx, std::move(movedRow));
                endMoveRows();

                const QList<int> changed = diffChangedRoles(
                    m_items[static_cast<std::size_t>(targetIdx)],
                    nextItems[static_cast<std::size_t>(targetIdx)],
                    roles
                );
                if (!changed.isEmpty()) {
                    m_items[static_cast<std::size_t>(targetIdx)] =
                        std::move(nextItems[static_cast<std::size_t>(targetIdx)]);
                    const QModelIndex modelIdx = index(targetIdx);
                    Q_EMIT dataChanged(modelIdx, modelIdx, changed);
                }
                ++targetIdx;
                continue;
            }
        }

        // Batch consecutive brand-new items at targetIdx.
        int batchEnd = targetIdx;
        while (batchEnd + 1 < targetCount) {
            const QString nextKey = rowKey(nextItems[static_cast<std::size_t>(batchEnd + 1)]);
            if (survivingKeys.contains(nextKey)) {
                break;
            }
            ++batchEnd;
        }

        beginInsertRows(QModelIndex(), targetIdx, batchEnd);
        m_items.insert(
            m_items.begin() + targetIdx,
            std::make_move_iterator(nextItems.begin() + targetIdx),
            std::make_move_iterator(nextItems.begin() + batchEnd + 1)
        );
        endInsertRows();
        targetIdx = batchEnd + 1;
    }

    m_groupsByKey = std::move(nextGroupsByKey);
    ++m_groupRevision;
    Q_EMIT groupMetadataChanged();

    if (static_cast<int>(m_items.size()) != oldCount) {
        Q_EMIT countChanged();
    }
}

void NotificationListModel::clear() {
    if (m_items.empty()) {
        if (!m_groupsByKey.isEmpty()) {
            m_groupsByKey.clear();
            ++m_groupRevision;
            Q_EMIT groupMetadataChanged();
        }
        return;
    }
    beginRemoveRows(QModelIndex(), 0, static_cast<int>(m_items.size()) - 1);
    m_items.clear();
    m_groupsByKey.clear();
    endRemoveRows();
    ++m_groupRevision;
    Q_EMIT groupMetadataChanged();
    Q_EMIT countChanged();
}

QVariantMap NotificationListModel::get(int index) const {
    if (index < 0 || index >= static_cast<int>(m_items.size())) {
        return {};
    }
    return m_items[static_cast<std::size_t>(index)];
}

QVariantMap NotificationListModel::findByCompositeKey(const QString &compositeKey) const {
    const int idx = indexOfCompositeKey(compositeKey);
    return idx >= 0 ? m_items[static_cast<std::size_t>(idx)] : QVariantMap{};
}

int NotificationListModel::indexOfCompositeKey(const QString &compositeKey) const {
    for (std::size_t i = 0; i < m_items.size(); ++i) {
        if (m_items[i].value(QStringLiteral("compositeKey")).toString() == compositeKey) {
            return static_cast<int>(i);
        }
    }
    return -1;
}

QVariantMap NotificationListModel::groupMetaToMap(const NotificationGroupMeta &meta) {
    QVariantMap out;
    out.insert(QStringLiteral("key"), meta.key);
    out.insert(QStringLiteral("groupBy"), meta.groupBy);
    out.insert(QStringLiteral("title"), meta.title);
    out.insert(QStringLiteral("subtitle"), meta.subtitle);
    out.insert(QStringLiteral("accountId"), meta.accountId);
    out.insert(QStringLiteral("repoFullName"), meta.repoFullName);
    out.insert(QStringLiteral("htmlUrl"), meta.htmlUrl);
    out.insert(QStringLiteral("doneSemantics"), meta.doneSemantics);
    out.insert(QStringLiteral("unreadCount"), meta.unreadCount);
    out.insert(QStringLiteral("totalCount"), meta.totalCount);
    out.insert(QStringLiteral("safeDoneCount"), meta.safeDoneCount);
    out.insert(QStringLiteral("allSafeDoneLocalDismiss"), meta.allSafeDoneLocalDismiss);
    return out;
}

QVariantMap NotificationListModel::groupInfoForKey(const QString &groupKey) const {
    const auto it = m_groupsByKey.constFind(groupKey);
    if (it == m_groupsByKey.constEnd()) {
        return {};
    }
    return groupMetaToMap(it.value());
}

QVariantMap NotificationListModel::groupInfoForTitle(const QString &groupTitle) const {
    for (auto it = m_groupsByKey.cbegin(); it != m_groupsByKey.cend(); ++it) {
        if (it.value().title == groupTitle) {
            return groupMetaToMap(it.value());
        }
    }
    return {};
}

QVariantList NotificationListModel::unreadItemsForGroup(const QString &groupKey) const {
    QVariantList out;
    for (const auto &row : m_items) {
        if (row.value(QStringLiteral("groupKey")).toString() == groupKey
            && row.value(QStringLiteral("unread")).toBool()) {
            out.append(QVariantMap{
                {QStringLiteral("accountId"), row.value(QStringLiteral("accountId"))},
                {QStringLiteral("id"), row.value(QStringLiteral("id"))},
            });
        }
    }
    return out;
}

QVariantList NotificationListModel::safeDoneItemsForGroup(const QString &groupKey) const {
    QVariantList out;
    for (const auto &row : m_items) {
        if (row.value(QStringLiteral("groupKey")).toString() == groupKey
            && row.value(QStringLiteral("isSafeForAutoDone")).toBool()) {
            out.append(QVariantMap{
                {QStringLiteral("accountId"), row.value(QStringLiteral("accountId"))},
                {QStringLiteral("id"), row.value(QStringLiteral("id"))},
            });
        }
    }
    return out;
}

QString NotificationListModel::formatRelativeTime(qint64 epochMs, const I18nHelper *i18n) {
    if (epochMs <= 0) {
        return {};
    }
    auto tr = [i18n](const char *key, const char *fallback) {
        if (i18n != nullptr) {
            return i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
        }
        return QString::fromUtf8(fallback);
    };

    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    const qint64 diffSecs = qMax<qint64>(0, (nowMs - epochMs) / 1000);
    if (diffSecs < 60) {
        return tr("relNow", "now");
    }
    if (diffSecs < 3600) {
        return tr("relShortMin", "%1m").arg(diffSecs / 60);
    }
    if (diffSecs < 86400) {
        return tr("relShortHour", "%1h").arg(diffSecs / 3600);
    }
    if (diffSecs < 86400 * 30) {
        return tr("relShortDay", "%1d").arg(diffSecs / 86400);
    }

    const QDate date = QDateTime::fromMSecsSinceEpoch(epochMs).date();
    if (i18n != nullptr) {
        return i18n->formatShortMonthDay(date);
    }
    return QLocale(QLocale::English).toString(date, QStringLiteral("MMM d"));
}

} // namespace forgecue

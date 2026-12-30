#include "NotificationListModel.h"

#include "CabiHelpers.h"
#include "platform/I18nHelper.h"

#include <QDate>
#include <QDateTime>
#include <QJsonValue>
#include <QLocale>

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

QString fallbackSemanticTone(const char *kind, const QString &value, const QString &subjectType = {}) {
    if (value.isEmpty()) {
        return QStringLiteral("neutral");
    }
    const QByteArray valUtf8 = value.toUtf8();
    const QByteArray stUtf8 = subjectType.toUtf8();
    const auto res = cabi::takeJsonResult(forgecue_semantic_tone(
        kind,
        valUtf8.constData(),
        subjectType.isEmpty() ? nullptr : stUtf8.constData()
    ));
    if (res.ok) {
        const QString tone = cabi::parseJsonStringValue(res.data);
        if (!tone.isEmpty()) {
            return tone;
        }
    }
    return QStringLiteral("neutral");
}

NotificationRow buildRow(
    const QJsonObject &n,
    const NotificationGroupMeta &group,
    const QHash<QString, AccountCapabilityOverlay> &overlays,
    const QSet<QString> &inFlightKeys,
    const I18nHelper *i18n
) {
    NotificationRow row;
    row.id = n.value(QStringLiteral("id")).toString();
    row.compositeKey = n.value(QStringLiteral("compositeKey")).toString();
    row.accountId = n.value(QStringLiteral("accountId")).toString();
    row.forge = n.value(QStringLiteral("forge")).toString();
    row.sourceCategory = n.value(QStringLiteral("sourceCategory")).toString();
    row.containerKind = n.value(QStringLiteral("containerKind")).toString();
    row.urgency = n.value(QStringLiteral("urgency")).toString();
    row.excerpt = n.value(QStringLiteral("excerpt")).toString();
    row.unread = n.value(QStringLiteral("unread")).toBool(false);
    row.updatedAtIso = n.value(QStringLiteral("updatedAtIso")).toString();
    row.updatedAtEpochMs = n.value(QStringLiteral("updatedAtEpochMs")).toInteger(0);
    row.relativeTime = NotificationListModel::formatRelativeTime(row.updatedAtEpochMs, i18n);
    row.reason = n.value(QStringLiteral("reason")).toString();
    row.title = n.value(QStringLiteral("title")).toString();
    row.subjectType = n.value(QStringLiteral("subjectType")).toString();
    row.identifier = n.value(QStringLiteral("identifier")).toString();
    row.state = n.value(QStringLiteral("state")).toString();
    row.htmlUrl = n.value(QStringLiteral("htmlUrl")).toString();
    row.repoName = n.value(QStringLiteral("repoName")).toString();
    row.repoFullName = n.value(QStringLiteral("repoFullName")).toString();
    row.repoHtmlUrl = n.value(QStringLiteral("repoHtmlUrl")).toString();
    row.repoOwnerLogin = n.value(QStringLiteral("repoOwnerLogin")).toString();
    row.repoOwnerAvatarUrl = n.value(QStringLiteral("repoOwnerAvatarUrl")).toString();
    row.displayContainerName = n.value(QStringLiteral("displayContainerName")).toString();
    row.actorLogin = n.value(QStringLiteral("actorLogin")).toString();
    row.actorName = n.value(QStringLiteral("actorName")).toString();
    row.actorAvatarUrl = n.value(QStringLiteral("actorAvatarUrl")).toString();
    row.actorIsBot = n.value(QStringLiteral("actorIsBot")).toBool(false);
    row.displayActorLabel = n.value(QStringLiteral("displayActorLabel")).toString();
    row.commentCount = n.value(QStringLiteral("commentCount")).toInt(-1);
    row.reactionsCount = n.value(QStringLiteral("reactionsCount")).toInt(0);
    row.reactions = jsonArrayToVariantList(n.value(QStringLiteral("reactions")).toArray());
    row.labels = jsonArrayToVariantList(n.value(QStringLiteral("labels")).toArray());
    row.labelCount = n.value(QStringLiteral("labelCount")).toInt(0);
    row.milestoneTitle = n.value(QStringLiteral("milestoneTitle")).toString();
    row.milestoneOpen = n.value(QStringLiteral("milestoneOpen")).toBool(true);
    row.checksStatus = n.value(QStringLiteral("checksStatus")).toString();
    row.checksPassed = n.value(QStringLiteral("checksPassed")).toInt(0);
    row.checksFailed = n.value(QStringLiteral("checksFailed")).toInt(0);
    row.checksTotal = n.value(QStringLiteral("checksTotal")).toInt(0);
    row.reviewDecision = n.value(QStringLiteral("reviewDecision")).toString();
    row.reviewRequested = jsonArrayToStringList(n.value(QStringLiteral("reviewRequested")).toArray());
    row.reviewers = jsonArrayToVariantList(n.value(QStringLiteral("reviewers")).toArray());
    row.issueTypeName = n.value(QStringLiteral("issueTypeName")).toString();
    row.issueStatusName = n.value(QStringLiteral("issueStatusName")).toString();
    row.issueStatusKind = n.value(QStringLiteral("issueStatusKind")).toString();
    row.issueFields = jsonArrayToVariantList(n.value(QStringLiteral("issueFields")).toArray());
    row.parentIssueNumber = n.value(QStringLiteral("parentIssueNumber")).toInteger(0);
    row.parentIssueUrl = n.value(QStringLiteral("parentIssueUrl")).toString();
    row.subIssuesCompleted = n.value(QStringLiteral("subIssuesCompleted")).toInt(-1);
    row.subIssuesTotal = n.value(QStringLiteral("subIssuesTotal")).toInt(-1);
    row.linkedIssuesCount = n.value(QStringLiteral("linkedIssuesCount")).toInt(0);
    row.isStacked = n.value(QStringLiteral("isStacked")).toBool(false);
    row.stackPosition = n.value(QStringLiteral("stackPosition")).toInt(0);
    row.stackDepth = n.value(QStringLiteral("stackDepth")).toInt(0);
    row.enriched = n.value(QStringLiteral("enriched")).toBool(false);

    // Group metadata
    row.groupKey = group.key;
    row.groupBy = group.groupBy;
    row.groupTitle = group.title;
    row.groupSubtitle = group.subtitle;
    row.groupUnreadCount = group.unreadCount;
    row.groupAccountId = group.accountId;
    row.groupRepoFullName = group.repoFullName;
    row.groupHtmlUrl = group.htmlUrl;

    // Account overlay metadata
    const auto ovIt = overlays.constFind(row.accountId);
    if (ovIt != overlays.constEnd()) {
        row.readStateOwnership = ovIt->readStateOwnership;
        row.accountLogin = ovIt->login;
        row.accountDisplayHandle = ovIt->displayHandle.isEmpty() ? ovIt->login : ovIt->displayHandle;
        row.accountPlatform = ovIt->platform;
    }

    // Bridge 0.8.0 canonical eligibility (preferring wire DTO; overlay fallback for synthetic JSON)
    const auto eligVal = n.value(QStringLiteral("eligibility"));
    if (eligVal.isObject()) {
        const auto eligObj = eligVal.toObject();
        row.eligibility.canMarkRead = eligObj.value(QStringLiteral("canMarkRead")).toBool(row.unread);
        row.eligibility.canMarkDone = eligObj.value(QStringLiteral("canMarkDone")).toBool(false);
        row.eligibility.isDestructiveDone = eligObj.value(QStringLiteral("isDestructiveDone")).toBool(false);
        row.eligibility.isSafeForAutoDone = eligObj.value(QStringLiteral("isSafeForAutoDone")).toBool(false);
        row.eligibility.doneSemantics = eligObj.value(QStringLiteral("doneSemantics")).toString(QStringLiteral("none"));
        row.eligibility.canResolve = eligObj.value(QStringLiteral("canResolve")).toBool(false);
        row.eligibility.canUnsubscribe = eligObj.value(QStringLiteral("canUnsubscribe")).toBool(false);
    } else {
        row.eligibility.canMarkRead = row.unread;
        if (ovIt != overlays.constEnd()) {
            row.eligibility.doneSemantics = ovIt->doneSemantics;
            row.eligibility.isDestructiveDone = ovIt->isDestructiveDone;
            row.eligibility.isSafeForAutoDone = ovIt->isSafeForAutoDone;
            row.eligibility.canMarkDone = ovIt->markAsDone;
            row.eligibility.canResolve = ovIt->remoteResolve;
            row.eligibility.canUnsubscribe = ovIt->unsubscribeThread;
        }
    }

    // Bridge 0.8.0 canonical semantic tones
    row.stateTone = n.value(QStringLiteral("stateTone")).toString();
    if (row.stateTone.isEmpty()) {
        row.stateTone = fallbackSemanticTone("subject_state", row.state, row.subjectType);
    }
    row.urgencyTone = n.value(QStringLiteral("urgencyTone")).toString();
    if (row.urgencyTone.isEmpty()) {
        row.urgencyTone = fallbackSemanticTone("urgency", row.urgency);
    }

    row.isInFlight = inFlightKeys.contains(row.compositeKey);
    return row;
}

QList<int> diffChangedRoles(const NotificationRow &a, const NotificationRow &b) {
    QList<int> changed;
    auto check = [&changed](const auto &lhs, const auto &rhs, int role) {
        if (lhs != rhs) {
            changed.append(role);
        }
    };

    check(a.id, b.id, NotificationListModel::IdRole);
    check(a.compositeKey, b.compositeKey, NotificationListModel::CompositeKeyRole);
    check(a.accountId, b.accountId, NotificationListModel::AccountIdRole);
    check(a.forge, b.forge, NotificationListModel::ForgeRole);
    check(a.sourceCategory, b.sourceCategory, NotificationListModel::SourceCategoryRole);
    check(a.containerKind, b.containerKind, NotificationListModel::ContainerKindRole);
    check(a.urgency, b.urgency, NotificationListModel::UrgencyRole);
    check(a.excerpt, b.excerpt, NotificationListModel::ExcerptRole);
    check(a.unread, b.unread, NotificationListModel::UnreadRole);
    check(a.updatedAtIso, b.updatedAtIso, NotificationListModel::UpdatedAtIsoRole);
    check(a.updatedAtEpochMs, b.updatedAtEpochMs, NotificationListModel::UpdatedAtEpochMsRole);
    check(a.relativeTime, b.relativeTime, NotificationListModel::RelativeTimeRole);
    check(a.reason, b.reason, NotificationListModel::ReasonRole);
    check(a.title, b.title, NotificationListModel::TitleRole);
    check(a.subjectType, b.subjectType, NotificationListModel::SubjectTypeRole);
    check(a.identifier, b.identifier, NotificationListModel::IdentifierRole);
    check(a.state, b.state, NotificationListModel::StateRole);
    check(a.htmlUrl, b.htmlUrl, NotificationListModel::HtmlUrlRole);
    check(a.repoName, b.repoName, NotificationListModel::RepoNameRole);
    check(a.repoFullName, b.repoFullName, NotificationListModel::RepoFullNameRole);
    check(a.repoHtmlUrl, b.repoHtmlUrl, NotificationListModel::RepoHtmlUrlRole);
    check(a.repoOwnerLogin, b.repoOwnerLogin, NotificationListModel::RepoOwnerLoginRole);
    check(a.repoOwnerAvatarUrl, b.repoOwnerAvatarUrl, NotificationListModel::RepoOwnerAvatarUrlRole);
    check(a.displayContainerName, b.displayContainerName, NotificationListModel::DisplayContainerNameRole);
    check(a.actorLogin, b.actorLogin, NotificationListModel::ActorLoginRole);
    check(a.actorName, b.actorName, NotificationListModel::ActorNameRole);
    check(a.actorAvatarUrl, b.actorAvatarUrl, NotificationListModel::ActorAvatarUrlRole);
    check(a.actorIsBot, b.actorIsBot, NotificationListModel::ActorIsBotRole);
    check(a.displayActorLabel, b.displayActorLabel, NotificationListModel::DisplayActorLabelRole);
    check(a.commentCount, b.commentCount, NotificationListModel::CommentCountRole);
    check(a.reactionsCount, b.reactionsCount, NotificationListModel::ReactionsCountRole);
    check(a.reactions, b.reactions, NotificationListModel::ReactionsRole);
    check(a.labels, b.labels, NotificationListModel::LabelsRole);
    check(a.labelCount, b.labelCount, NotificationListModel::LabelCountRole);
    check(a.milestoneTitle, b.milestoneTitle, NotificationListModel::MilestoneTitleRole);
    check(a.milestoneOpen, b.milestoneOpen, NotificationListModel::MilestoneOpenRole);
    check(a.checksStatus, b.checksStatus, NotificationListModel::ChecksStatusRole);
    check(a.checksPassed, b.checksPassed, NotificationListModel::ChecksPassedRole);
    check(a.checksFailed, b.checksFailed, NotificationListModel::ChecksFailedRole);
    check(a.checksTotal, b.checksTotal, NotificationListModel::ChecksTotalRole);
    check(a.reviewDecision, b.reviewDecision, NotificationListModel::ReviewDecisionRole);
    check(a.reviewRequested, b.reviewRequested, NotificationListModel::ReviewRequestedRole);
    check(a.reviewers, b.reviewers, NotificationListModel::ReviewersRole);
    check(a.issueTypeName, b.issueTypeName, NotificationListModel::IssueTypeNameRole);
    check(a.issueStatusName, b.issueStatusName, NotificationListModel::IssueStatusNameRole);
    check(a.issueStatusKind, b.issueStatusKind, NotificationListModel::IssueStatusKindRole);
    check(a.issueFields, b.issueFields, NotificationListModel::IssueFieldsRole);
    check(a.parentIssueNumber, b.parentIssueNumber, NotificationListModel::ParentIssueNumberRole);
    check(a.parentIssueUrl, b.parentIssueUrl, NotificationListModel::ParentIssueUrlRole);
    check(a.subIssuesCompleted, b.subIssuesCompleted, NotificationListModel::SubIssuesCompletedRole);
    check(a.subIssuesTotal, b.subIssuesTotal, NotificationListModel::SubIssuesTotalRole);
    check(a.linkedIssuesCount, b.linkedIssuesCount, NotificationListModel::LinkedIssuesCountRole);
    check(a.isStacked, b.isStacked, NotificationListModel::IsStackedRole);
    check(a.stackPosition, b.stackPosition, NotificationListModel::StackPositionRole);
    check(a.stackDepth, b.stackDepth, NotificationListModel::StackDepthRole);
    check(a.enriched, b.enriched, NotificationListModel::EnrichedRole);

    check(a.groupKey, b.groupKey, NotificationListModel::GroupKeyRole);
    check(a.groupBy, b.groupBy, NotificationListModel::GroupByRole);
    check(a.groupTitle, b.groupTitle, NotificationListModel::GroupTitleRole);
    check(a.groupSubtitle, b.groupSubtitle, NotificationListModel::GroupSubtitleRole);
    check(a.groupUnreadCount, b.groupUnreadCount, NotificationListModel::GroupUnreadCountRole);
    check(a.groupAccountId, b.groupAccountId, NotificationListModel::GroupAccountIdRole);
    check(a.groupRepoFullName, b.groupRepoFullName, NotificationListModel::GroupRepoFullNameRole);
    check(a.groupHtmlUrl, b.groupHtmlUrl, NotificationListModel::GroupHtmlUrlRole);

    if (a.eligibility != b.eligibility) {
        check(a.eligibility.canMarkRead, b.eligibility.canMarkRead, NotificationListModel::CanMarkReadRole);
        check(a.eligibility.doneSemantics, b.eligibility.doneSemantics, NotificationListModel::DoneSemanticsRole);
        check(a.eligibility.isDestructiveDone, b.eligibility.isDestructiveDone, NotificationListModel::IsDestructiveDoneRole);
        check(a.eligibility.isSafeForAutoDone, b.eligibility.isSafeForAutoDone, NotificationListModel::IsSafeForAutoDoneRole);
        check(a.eligibility.canMarkDone, b.eligibility.canMarkDone, NotificationListModel::CanMarkDoneRole);
        check(a.eligibility.canResolve, b.eligibility.canResolve, NotificationListModel::CanResolveRole);
        check(a.eligibility.canUnsubscribe, b.eligibility.canUnsubscribe, NotificationListModel::CanUnsubscribeRole);
        changed.append(NotificationListModel::EligibilityRole);
    }

    check(a.stateTone, b.stateTone, NotificationListModel::StateToneRole);
    check(a.urgencyTone, b.urgencyTone, NotificationListModel::UrgencyToneRole);
    check(a.isInFlight, b.isInFlight, NotificationListModel::IsInFlightRole);
    check(a.readStateOwnership, b.readStateOwnership, NotificationListModel::ReadStateOwnershipRole);
    check(a.accountLogin, b.accountLogin, NotificationListModel::AccountLoginRole);
    check(a.accountDisplayHandle, b.accountDisplayHandle, NotificationListModel::AccountDisplayHandleRole);
    check(a.accountPlatform, b.accountPlatform, NotificationListModel::AccountPlatformRole);

    return changed;
}

} // namespace

QVariantMap NotificationEligibility::toVariantMap() const {
    return {
        {QStringLiteral("canMarkRead"), canMarkRead},
        {QStringLiteral("canMarkDone"), canMarkDone},
        {QStringLiteral("isDestructiveDone"), isDestructiveDone},
        {QStringLiteral("isSafeForAutoDone"), isSafeForAutoDone},
        {QStringLiteral("doneSemantics"), doneSemantics},
        {QStringLiteral("canResolve"), canResolve},
        {QStringLiteral("canUnsubscribe"), canUnsubscribe},
    };
}

QVariantMap NotificationRow::toVariantMap() const {
    QVariantMap out;
    out.insert(QStringLiteral("id"), id);
    out.insert(QStringLiteral("compositeKey"), compositeKey);
    out.insert(QStringLiteral("accountId"), accountId);
    out.insert(QStringLiteral("forge"), forge);
    out.insert(QStringLiteral("sourceCategory"), sourceCategory);
    out.insert(QStringLiteral("containerKind"), containerKind);
    out.insert(QStringLiteral("urgency"), urgency);
    out.insert(QStringLiteral("excerpt"), excerpt);
    out.insert(QStringLiteral("unread"), unread);
    out.insert(QStringLiteral("updatedAtIso"), updatedAtIso);
    out.insert(QStringLiteral("updatedAtEpochMs"), updatedAtEpochMs);
    out.insert(QStringLiteral("relativeTime"), relativeTime);
    out.insert(QStringLiteral("reason"), reason);
    out.insert(QStringLiteral("title"), title);
    out.insert(QStringLiteral("subjectType"), subjectType);
    out.insert(QStringLiteral("identifier"), identifier);
    out.insert(QStringLiteral("state"), state);
    out.insert(QStringLiteral("htmlUrl"), htmlUrl);
    out.insert(QStringLiteral("repoName"), repoName);
    out.insert(QStringLiteral("repoFullName"), repoFullName);
    out.insert(QStringLiteral("repoHtmlUrl"), repoHtmlUrl);
    out.insert(QStringLiteral("repoOwnerLogin"), repoOwnerLogin);
    out.insert(QStringLiteral("repoOwnerAvatarUrl"), repoOwnerAvatarUrl);
    out.insert(QStringLiteral("displayContainerName"), displayContainerName);
    out.insert(QStringLiteral("actorLogin"), actorLogin);
    out.insert(QStringLiteral("actorName"), actorName);
    out.insert(QStringLiteral("actorAvatarUrl"), actorAvatarUrl);
    out.insert(QStringLiteral("actorIsBot"), actorIsBot);
    out.insert(QStringLiteral("displayActorLabel"), displayActorLabel);
    out.insert(QStringLiteral("commentCount"), commentCount);
    out.insert(QStringLiteral("reactionsCount"), reactionsCount);
    out.insert(QStringLiteral("reactions"), reactions);
    out.insert(QStringLiteral("labels"), labels);
    out.insert(QStringLiteral("labelCount"), labelCount);
    out.insert(QStringLiteral("milestoneTitle"), milestoneTitle);
    out.insert(QStringLiteral("milestoneOpen"), milestoneOpen);
    out.insert(QStringLiteral("checksStatus"), checksStatus);
    out.insert(QStringLiteral("checksPassed"), checksPassed);
    out.insert(QStringLiteral("checksFailed"), checksFailed);
    out.insert(QStringLiteral("checksTotal"), checksTotal);
    out.insert(QStringLiteral("reviewDecision"), reviewDecision);
    out.insert(QStringLiteral("reviewRequested"), reviewRequested);
    out.insert(QStringLiteral("reviewers"), reviewers);
    out.insert(QStringLiteral("issueTypeName"), issueTypeName);
    out.insert(QStringLiteral("issueStatusName"), issueStatusName);
    out.insert(QStringLiteral("issueStatusKind"), issueStatusKind);
    out.insert(QStringLiteral("issueFields"), issueFields);
    out.insert(QStringLiteral("parentIssueNumber"), parentIssueNumber);
    out.insert(QStringLiteral("parentIssueUrl"), parentIssueUrl);
    out.insert(QStringLiteral("subIssuesCompleted"), subIssuesCompleted);
    out.insert(QStringLiteral("subIssuesTotal"), subIssuesTotal);
    out.insert(QStringLiteral("linkedIssuesCount"), linkedIssuesCount);
    out.insert(QStringLiteral("isStacked"), isStacked);
    out.insert(QStringLiteral("stackPosition"), stackPosition);
    out.insert(QStringLiteral("stackDepth"), stackDepth);
    out.insert(QStringLiteral("enriched"), enriched);

    out.insert(QStringLiteral("groupKey"), groupKey);
    out.insert(QStringLiteral("groupBy"), groupBy);
    out.insert(QStringLiteral("groupTitle"), groupTitle);
    out.insert(QStringLiteral("groupSubtitle"), groupSubtitle);
    out.insert(QStringLiteral("groupUnreadCount"), groupUnreadCount);
    out.insert(QStringLiteral("groupAccountId"), groupAccountId);
    out.insert(QStringLiteral("groupRepoFullName"), groupRepoFullName);
    out.insert(QStringLiteral("groupHtmlUrl"), groupHtmlUrl);

    out.insert(QStringLiteral("canMarkRead"), eligibility.canMarkRead);
    out.insert(QStringLiteral("doneSemantics"), eligibility.doneSemantics);
    out.insert(QStringLiteral("isDestructiveDone"), eligibility.isDestructiveDone);
    out.insert(QStringLiteral("isSafeForAutoDone"), eligibility.isSafeForAutoDone);
    out.insert(QStringLiteral("canMarkDone"), eligibility.canMarkDone);
    out.insert(QStringLiteral("canResolve"), eligibility.canResolve);
    out.insert(QStringLiteral("canUnsubscribe"), eligibility.canUnsubscribe);
    out.insert(QStringLiteral("eligibility"), eligibility.toVariantMap());

    out.insert(QStringLiteral("stateTone"), stateTone);
    out.insert(QStringLiteral("urgencyTone"), urgencyTone);
    out.insert(QStringLiteral("isInFlight"), isInFlight);

    out.insert(QStringLiteral("readStateOwnership"), readStateOwnership);
    out.insert(QStringLiteral("accountLogin"), accountLogin);
    out.insert(QStringLiteral("accountDisplayHandle"), accountDisplayHandle);
    out.insert(QStringLiteral("accountPlatform"), accountPlatform);
    return out;
}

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
        row.relativeTime = formatRelativeTime(row.updatedAtEpochMs, m_i18n.data());
    }
    Q_EMIT dataChanged(
        index(0),
        index(static_cast<int>(m_items.size()) - 1),
        {RelativeTimeRole}
    );
}

void NotificationListModel::setInFlightKeys(const QSet<QString> &inFlightKeys) {
    m_inFlightKeys = inFlightKeys;
    for (std::size_t i = 0; i < m_items.size(); ++i) {
        const bool nextInFlight = m_inFlightKeys.contains(m_items[i].compositeKey);
        if (m_items[i].isInFlight != nextInFlight) {
            m_items[i].isInFlight = nextInFlight;
            const QModelIndex modelIdx = index(static_cast<int>(i));
            Q_EMIT dataChanged(modelIdx, modelIdx, {IsInFlightRole});
        }
    }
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
    switch (role) {
    case IdRole: return row.id;
    case CompositeKeyRole: return row.compositeKey;
    case AccountIdRole: return row.accountId;
    case ForgeRole: return row.forge;
    case SourceCategoryRole: return row.sourceCategory;
    case ContainerKindRole: return row.containerKind;
    case UrgencyRole: return row.urgency;
    case ExcerptRole: return row.excerpt;
    case UnreadRole: return row.unread;
    case UpdatedAtIsoRole: return row.updatedAtIso;
    case UpdatedAtEpochMsRole: return row.updatedAtEpochMs;
    case RelativeTimeRole: return row.relativeTime;
    case ReasonRole: return row.reason;
    case TitleRole: return row.title;
    case SubjectTypeRole: return row.subjectType;
    case IdentifierRole: return row.identifier;
    case StateRole: return row.state;
    case HtmlUrlRole: return row.htmlUrl;
    case RepoNameRole: return row.repoName;
    case RepoFullNameRole: return row.repoFullName;
    case RepoHtmlUrlRole: return row.repoHtmlUrl;
    case RepoOwnerLoginRole: return row.repoOwnerLogin;
    case RepoOwnerAvatarUrlRole: return row.repoOwnerAvatarUrl;
    case DisplayContainerNameRole: return row.displayContainerName;
    case ActorLoginRole: return row.actorLogin;
    case ActorNameRole: return row.actorName;
    case ActorAvatarUrlRole: return row.actorAvatarUrl;
    case ActorIsBotRole: return row.actorIsBot;
    case DisplayActorLabelRole: return row.displayActorLabel;
    case CommentCountRole: return row.commentCount;
    case ReactionsCountRole: return row.reactionsCount;
    case ReactionsRole: return row.reactions;
    case LabelsRole: return row.labels;
    case LabelCountRole: return row.labelCount;
    case MilestoneTitleRole: return row.milestoneTitle;
    case MilestoneOpenRole: return row.milestoneOpen;
    case ChecksStatusRole: return row.checksStatus;
    case ChecksPassedRole: return row.checksPassed;
    case ChecksFailedRole: return row.checksFailed;
    case ChecksTotalRole: return row.checksTotal;
    case ReviewDecisionRole: return row.reviewDecision;
    case ReviewRequestedRole: return row.reviewRequested;
    case ReviewersRole: return row.reviewers;
    case IssueTypeNameRole: return row.issueTypeName;
    case IssueStatusNameRole: return row.issueStatusName;
    case IssueStatusKindRole: return row.issueStatusKind;
    case IssueFieldsRole: return row.issueFields;
    case ParentIssueNumberRole: return row.parentIssueNumber;
    case ParentIssueUrlRole: return row.parentIssueUrl;
    case SubIssuesCompletedRole: return row.subIssuesCompleted;
    case SubIssuesTotalRole: return row.subIssuesTotal;
    case LinkedIssuesCountRole: return row.linkedIssuesCount;
    case IsStackedRole: return row.isStacked;
    case StackPositionRole: return row.stackPosition;
    case StackDepthRole: return row.stackDepth;
    case EnrichedRole: return row.enriched;
    case GroupKeyRole: return row.groupKey;
    case GroupByRole: return row.groupBy;
    case GroupTitleRole: return row.groupTitle;
    case GroupSubtitleRole: return row.groupSubtitle;
    case GroupUnreadCountRole: return row.groupUnreadCount;
    case GroupAccountIdRole: return row.groupAccountId;
    case GroupRepoFullNameRole: return row.groupRepoFullName;
    case GroupHtmlUrlRole: return row.groupHtmlUrl;
    case CanMarkReadRole: return row.eligibility.canMarkRead;
    case DoneSemanticsRole: return row.eligibility.doneSemantics;
    case IsDestructiveDoneRole: return row.eligibility.isDestructiveDone;
    case IsSafeForAutoDoneRole: return row.eligibility.isSafeForAutoDone;
    case CanMarkDoneRole: return row.eligibility.canMarkDone;
    case CanResolveRole: return row.eligibility.canResolve;
    case CanUnsubscribeRole: return row.eligibility.canUnsubscribe;
    case EligibilityRole: return row.eligibility.toVariantMap();
    case StateToneRole: return row.stateTone;
    case UrgencyToneRole: return row.urgencyTone;
    case IsInFlightRole: return row.isInFlight;
    case ReadStateOwnershipRole: return row.readStateOwnership;
    case AccountLoginRole: return row.accountLogin;
    case AccountDisplayHandleRole: return row.accountDisplayHandle;
    case AccountPlatformRole: return row.accountPlatform;
    default: return {};
    }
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
        {CanMarkReadRole, "canMarkRead"},
        {DoneSemanticsRole, "doneSemantics"},
        {IsDestructiveDoneRole, "isDestructiveDone"},
        {IsSafeForAutoDoneRole, "isSafeForAutoDone"},
        {CanMarkDoneRole, "canMarkDone"},
        {CanResolveRole, "canResolve"},
        {CanUnsubscribeRole, "canUnsubscribe"},
        {EligibilityRole, "eligibility"},
        {StateToneRole, "stateTone"},
        {UrgencyToneRole, "urgencyTone"},
        {IsInFlightRole, "isInFlight"},
        {ReadStateOwnershipRole, "readStateOwnership"},
        {AccountLoginRole, "accountLogin"},
        {AccountDisplayHandleRole, "accountDisplayHandle"},
        {AccountPlatformRole, "accountPlatform"},
    };
    return kRoles;
}

void NotificationListModel::replaceFromGroups(
    const QJsonArray &groupsJson,
    const QHash<QString, AccountCapabilityOverlay> &accountOverlays
) {
    std::vector<NotificationRow> nextItems;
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
            NotificationRow row = buildRow(
                nVal.toObject(),
                meta,
                accountOverlays,
                m_inFlightKeys,
                m_i18n.data()
            );
            if (row.compositeKey.isEmpty() || seenKeys.contains(row.compositeKey)) {
                continue;
            }
            seenKeys.insert(row.compositeKey);

            meta.totalCount++;
            if (row.unread) {
                meta.unreadCount++;
            }
            if (row.eligibility.canMarkDone && row.eligibility.isSafeForAutoDone) {
                meta.safeDoneCount++;
                if (row.eligibility.doneSemantics == QStringLiteral("local_dismiss")) {
                    localDismissCount++;
                }
            }
            nextItems.push_back(std::move(row));
        }

        meta.allSafeDoneLocalDismiss = (meta.safeDoneCount > 0 && localDismissCount == meta.safeDoneCount);
        for (std::size_t i = groupStart; i < nextItems.size(); ++i) {
            nextItems[i].groupUnreadCount = meta.unreadCount;
        }

        nextGroupsByKey.insert(meta.key, meta);
    }

    const int oldCount = static_cast<int>(m_items.size());

    // Merge upcoming group metadata before row mutations so live section delegates
    // never read empty metadata mid-transition.
    for (auto it = nextGroupsByKey.cbegin(); it != nextGroupsByKey.cend(); ++it) {
        m_groupsByKey.insert(it.key(), it.value());
    }

    // Step 1: Remove obsolete rows in contiguous ranges from back to front.
    int idx = static_cast<int>(m_items.size()) - 1;
    while (idx >= 0) {
        if (seenKeys.contains(m_items[static_cast<std::size_t>(idx)].compositeKey)) {
            --idx;
            continue;
        }
        const int removeLast = idx;
        while (idx > 0 && !seenKeys.contains(m_items[static_cast<std::size_t>(idx - 1)].compositeKey)) {
            --idx;
        }
        const int removeFirst = idx;
        beginRemoveRows(QModelIndex(), removeFirst, removeLast);
        m_items.erase(m_items.begin() + removeFirst, m_items.begin() + removeLast + 1);
        endRemoveRows();
        --idx;
    }

    // Step 2: Reorder surviving rows, insert new rows in contiguous batches, and emit
    // granular dataChanged for any modified typed fields.
    QSet<QString> survivingKeys;
    survivingKeys.reserve(static_cast<int>(m_items.size()));
    for (const auto &row : m_items) {
        survivingKeys.insert(row.compositeKey);
    }

    const int targetCount = static_cast<int>(nextItems.size());
    int targetIdx = 0;
    while (targetIdx < targetCount) {
        const QString &desiredKey = nextItems[static_cast<std::size_t>(targetIdx)].compositeKey;

        if (targetIdx < static_cast<int>(m_items.size())
            && m_items[static_cast<std::size_t>(targetIdx)].compositeKey == desiredKey) {
            const QList<int> changed = diffChangedRoles(
                m_items[static_cast<std::size_t>(targetIdx)],
                nextItems[static_cast<std::size_t>(targetIdx)]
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
                if (m_items[static_cast<std::size_t>(search)].compositeKey == desiredKey) {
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
                NotificationRow movedRow = std::move(m_items[static_cast<std::size_t>(existingIdx)]);
                m_items.erase(m_items.begin() + existingIdx);
                m_items.insert(m_items.begin() + targetIdx, std::move(movedRow));
                endMoveRows();

                const QList<int> changed = diffChangedRoles(
                    m_items[static_cast<std::size_t>(targetIdx)],
                    nextItems[static_cast<std::size_t>(targetIdx)]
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
            const QString &nextKey = nextItems[static_cast<std::size_t>(batchEnd + 1)].compositeKey;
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
    return m_items[static_cast<std::size_t>(index)].toVariantMap();
}

QVariantMap NotificationListModel::findByCompositeKey(const QString &compositeKey) const {
    const int idx = indexOfCompositeKey(compositeKey);
    return idx >= 0 ? m_items[static_cast<std::size_t>(idx)].toVariantMap() : QVariantMap{};
}

int NotificationListModel::indexOfCompositeKey(const QString &compositeKey) const {
    for (std::size_t i = 0; i < m_items.size(); ++i) {
        if (m_items[i].compositeKey == compositeKey) {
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
        if (row.groupKey == groupKey && row.unread) {
            out.append(QVariantMap{
                {QStringLiteral("accountId"), row.accountId},
                {QStringLiteral("id"), row.id},
            });
        }
    }
    return out;
}

QVariantList NotificationListModel::safeDoneItemsForGroup(const QString &groupKey) const {
    QVariantList out;
    for (const auto &row : m_items) {
        if (row.groupKey == groupKey && row.eligibility.canMarkDone && row.eligibility.isSafeForAutoDone) {
            out.append(QVariantMap{
                {QStringLiteral("accountId"), row.accountId},
                {QStringLiteral("id"), row.id},
            });
        }
    }
    return out;
}

QString NotificationListModel::formatRelativeTime(qint64 epochMs, const I18nHelper *i18n) {
    if (epochMs <= 0) {
        return {};
    }
    if (i18n != nullptr) {
        return i18n->formatRelativeTime(epochMs, true);
    }

    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    const auto res = cabi::takeJsonResult(forgecue_classify_relative_time(epochMs, nowMs, 30));
    if (!res.ok || !res.document().isObject()) {
        return {};
    }
    const auto obj = res.document().object();
    const QString bucket = obj.value(QStringLiteral("bucket")).toString();
    const qint64 count = obj.value(QStringLiteral("count")).toInteger(0);
    if (bucket == QStringLiteral("just_now")) {
        return QStringLiteral("now");
    }
    if (bucket == QStringLiteral("minutes")) {
        return QStringLiteral("%1m").arg(count);
    }
    if (bucket == QStringLiteral("hours")) {
        return QStringLiteral("%1h").arg(count);
    }
    if (bucket == QStringLiteral("days")) {
        return QStringLiteral("%1d").arg(count);
    }
    if (bucket == QStringLiteral("weeks")) {
        return QStringLiteral("%1w").arg(count);
    }
    if (bucket == QStringLiteral("months")) {
        return QStringLiteral("%1mo").arg(count);
    }
    if (bucket == QStringLiteral("years")) {
        return QStringLiteral("%1y").arg(count);
    }
    if (bucket == QStringLiteral("calendar_date")) {
        const QDate date(
            obj.value(QStringLiteral("year")).toInt(0),
            obj.value(QStringLiteral("month")).toInt(0),
            obj.value(QStringLiteral("day")).toInt(0)
        );
        if (date.isValid()) {
            return QLocale(QLocale::English).toString(date, QStringLiteral("MMM d"));
        }
    }
    return {};
}

} // namespace forgecue

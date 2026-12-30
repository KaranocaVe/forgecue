#include "CoreBridge.h"

#include <QClipboard>
#include <QDateTime>
#include <QDesktopServices>
#include <QGuiApplication>
#include <QJsonArray>
#include <QSettings>
#include <QUrl>

namespace forgecue {

void CoreBridge::refreshSnapshotSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_snapshot(m_engine));
    if (res.ok) {
        const auto doc = res.document();
        if (doc.isObject()) {
            applySnapshotJson(doc.object());
        }
    }
}

void CoreBridge::applySnapshotJson(const QJsonObject &snap) {
    m_status = snap.value(QStringLiteral("status")).toString(QStringLiteral("idle"));
    m_isOnline = snap.value(QStringLiteral("isOnline")).toBool(true);
    m_isPaused = snap.value(QStringLiteral("isPaused")).toBool(false);
    m_isRecovering = snap.value(QStringLiteral("isRecovering")).toBool(false);
    m_totalCount = snap.value(QStringLiteral("totalCount")).toInt(0);
    m_unreadCount = snap.value(QStringLiteral("unreadCount")).toInt(0);
    m_badgeCount = snap.value(QStringLiteral("badgeCount")).toInt(0);
    m_urgentUnreadCount = snap.value(QStringLiteral("urgentUnreadCount")).toInt(0);
    m_failedAccountCount = snap.value(QStringLiteral("failedAccountCount")).toInt(0);
    m_lastSyncAtIso = snap.value(QStringLiteral("lastSyncAtIso")).toString();

    const auto globalErr = snap.value(QStringLiteral("globalError"));
    m_globalError = globalErr.isObject()
        ? globalErr.toObject().value(QStringLiteral("message")).toString()
        : QString();

    m_hasSsoError = false;
    const auto acctBuckets = snap.value(QStringLiteral("accountNotifications")).toArray();
    for (const auto &bVal : acctBuckets) {
        if (bVal.toObject().value(QStringLiteral("ssoRequired")).toBool(false)) {
            m_hasSsoError = true;
            break;
        }
    }

    const auto failures = snap.value(QStringLiteral("actionFailures")).toArray();
    if (!failures.isEmpty()) {
        const auto first = failures.first().toObject();
        m_actionFailureMessage = first.value(QStringLiteral("error")).toObject()
            .value(QStringLiteral("message")).toString();
    } else {
        m_actionFailureMessage.clear();
    }

    const auto cfgStatus = snap.value(QStringLiteral("configStatus")).toObject();
    if (!cfgStatus.isEmpty()) {
        const bool nextValid = cfgStatus.value(QStringLiteral("valid")).toBool(true);
        const bool nextReadOnly = cfgStatus.value(QStringLiteral("readOnly")).toBool(false);
        const bool nextNewer = cfgStatus.value(QStringLiteral("newerSchema")).toBool(false);
        const QString nextErr = cfgStatus.value(QStringLiteral("error")).toString();
        const QString nextPath = cfgStatus.value(QStringLiteral("path")).toString();
        if (nextValid != m_configValid || nextReadOnly != m_configReadOnly
            || nextNewer != m_configNewerSchema || nextErr != m_configError
            || nextPath != m_configPath) {
            m_configValid = nextValid;
            m_configReadOnly = nextReadOnly;
            m_configNewerSchema = nextNewer;
            m_configError = nextErr;
            if (!nextPath.isEmpty()) {
                m_configPath = nextPath;
            }
            Q_EMIT configChanged();
        }
    }

    m_accounts.replaceFromSnapshot(snap);
    loadContainersAndFacetsSync();
    requeryNotifications();
    Q_EMIT lastSyncRelativeTimeChanged();
    Q_EMIT snapshotUpdated();
}

void CoreBridge::loadProvidersSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_list_providers(m_engine));
    if (res.ok && res.document().isArray()) {
        m_providers.setProviders(res.document().array());
    }
}

void CoreBridge::loadContainersAndFacetsSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto containersRes = cabi::takeJsonResult(forgecue_engine_container_summaries(m_engine));
    if (containersRes.ok && containersRes.document().isArray()) {
        m_containers.replaceFromArray(containersRes.document().array());
    }

    const auto facetsRes = cabi::takeJsonResult(forgecue_engine_facet_counts(m_engine));
    if (facetsRes.ok && facetsRes.document().isObject()) {
        const auto obj = facetsRes.document().object();
        QVariantMap counts;
        const auto categories = obj.value(QStringLiteral("categories")).toArray();
        for (const auto &entryVal : categories) {
            const auto entry = entryVal.toObject();
            counts.insert(
                entry.value(QStringLiteral("key")).toString(),
                entry.value(QStringLiteral("count")).toInt(0)
            );
        }
        m_categoryCounts = std::move(counts);
    }
}

void CoreBridge::requeryNotifications() {
    if (m_engine == nullptr) {
        return;
    }
    QJsonObject params;
    if (!m_searchQuery.trimmed().isEmpty()) {
        params.insert(QStringLiteral("searchQuery"), m_searchQuery.trimmed());
    }
    if (!m_activeAccountId.isEmpty()) {
        params.insert(QStringLiteral("accountIds"), QJsonArray{m_activeAccountId});
    }
    if (!m_activeRepository.isEmpty()) {
        params.insert(QStringLiteral("repository"), m_activeRepository);
    }
    if (!m_activeCategory.isEmpty() && m_activeCategory != QStringLiteral("all")) {
        params.insert(QStringLiteral("category"), m_activeCategory);
    }

    const auto settings = m_config.value(QStringLiteral("settings")).toMap();
    const bool delayState = settings.value(QStringLiteral("delayNotificationState"), false).toBool();
    if (m_activeCategory == QStringLiteral("unread") || (!m_showRead && !delayState)) {
        params.insert(QStringLiteral("unreadOnly"), true);
    }

    if (!m_groupBy.isEmpty()) {
        params.insert(QStringLiteral("groupBy"), m_groupBy);
    }
    params.insert(QStringLiteral("sortOrder"), m_sortOrder.isEmpty() ? QStringLiteral("stabilized") : m_sortOrder);
    params.insert(QStringLiteral("applyAccountFilter"), true);

    const QByteArray payload = cabi::toCompactJson(params);
    const auto res = cabi::takeJsonResult(
        forgecue_engine_query_groups(m_engine, payload.constData())
    );
    if (res.ok && res.document().isArray()) {
        m_notifications.replaceFromGroups(
            res.document().array(),
            m_accounts.capabilityOverlays()
        );
        syncSelectedNotification();
    }
}

void CoreBridge::syncSelectedNotification() {
    if (m_notifications.rowCount() == 0) {
        if (!m_selectedCompositeKey.isEmpty() || !m_selectedNotification.isEmpty()) {
            m_selectedCompositeKey.clear();
            m_selectedNotification.clear();
            Q_EMIT selectionChanged();
        }
        return;
    }

    if (!m_selectedCompositeKey.isEmpty()) {
        const auto updated = m_notifications.findByCompositeKey(m_selectedCompositeKey);
        if (!updated.isEmpty()) {
            if (m_selectedNotification != updated) {
                m_selectedNotification = updated;
                Q_EMIT selectionChanged();
            }
            return;
        }
    }

    // Fall back to first item so desktop detail pane never stays orphaned
    const auto first = m_notifications.get(0);
    const QString firstKey = first.value(QStringLiteral("compositeKey")).toString();
    if (m_selectedCompositeKey != firstKey || m_selectedNotification != first) {
        m_selectedCompositeKey = firstKey;
        m_selectedNotification = first;
        Q_EMIT selectionChanged();
    }
}

void CoreBridge::setActiveCategory(const QString &category) {
    if (m_activeCategory == category) {
        return;
    }
    m_activeCategory = category;
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::setActiveAccountId(const QString &accountId) {
    if (m_activeAccountId == accountId && m_activeRepository.isEmpty()) {
        return;
    }
    m_activeAccountId = accountId;
    m_activeRepository.clear();
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::setActiveRepository(const QString &repository) {
    if (m_activeRepository == repository) {
        return;
    }
    m_activeRepository = repository;
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::selectContainer(const QString &accountId, const QString &fullName) {
    const QString nextCategory = QStringLiteral("all");
    const QString nextAccount = fullName.isEmpty() ? QString() : accountId;
    const QString nextRepo = fullName;
    if (m_activeCategory == nextCategory
        && m_activeAccountId == nextAccount
        && m_activeRepository == nextRepo) {
        return;
    }
    m_activeCategory = nextCategory;
    m_activeAccountId = nextAccount;
    m_activeRepository = nextRepo;
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::setSearchQuery(const QString &query) {
    if (m_searchQuery == query) {
        return;
    }
    m_searchQuery = query;
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::setGroupBy(const QString &groupBy) {
    if (m_groupBy == groupBy || groupBy.isEmpty()) {
        return;
    }
    m_groupBy = groupBy;
    Q_EMIT queryChanged();
    requeryNotifications();

    if (m_engine != nullptr && !m_configReadOnly) {
        const auto ui = m_config.value(QStringLiteral("ui")).toMap();
        if (ui.value(QStringLiteral("groupBy")).toString() != m_groupBy) {
            patchConfigFieldAsync(QStringLiteral("ui"), QStringLiteral("groupBy"), m_groupBy);
        }
    }
}

void CoreBridge::setSortOrder(const QString &sortOrder) {
    if (m_sortOrder == sortOrder || sortOrder.isEmpty()) {
        return;
    }
    m_sortOrder = sortOrder;
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::setShowRead(bool showRead) {
    if (m_showRead == showRead) {
        return;
    }
    m_showRead = showRead;
    requeryNotifications();
    Q_EMIT queryChanged();
}

QString CoreBridge::lastSyncRelativeTime() const {
    if (m_lastSyncAtIso.isEmpty()) {
        return {};
    }
    const QDateTime dt = QDateTime::fromString(m_lastSyncAtIso, Qt::ISODate);
    if (!dt.isValid()) {
        return {};
    }
    const qint64 diffSecs = qMax<qint64>(0, dt.secsTo(QDateTime::currentDateTimeUtc()));
    if (diffSecs < 60) {
        return trStr("relJustNow", "just now");
    }
    if (diffSecs < 3600) {
        return trStr("relMinutesAgo", "%1m ago").arg(diffSecs / 60);
    }
    if (diffSecs < 86400) {
        return trStr("relHoursAgo", "%1h ago").arg(diffSecs / 3600);
    }
    return trStr("relDaysAgo", "%1d ago").arg(diffSecs / 86400);
}

void CoreBridge::setCompactDensity(bool compact) {
    if (m_compactDensity == compact) {
        return;
    }
    m_compactDensity = compact;
    if (!m_inMemoryStorage) {
        QSettings prefs(QStringLiteral("forgecue.org"), QStringLiteral("forgecue-kde"));
        prefs.setValue(QStringLiteral("ui/compactDensity"), m_compactDensity);
    }
    Q_EMIT compactDensityChanged();
}

void CoreBridge::selectNotification(const QString &compositeKey) {
    const auto found = m_notifications.findByCompositeKey(compositeKey);
    if (found.isEmpty()) {
        return;
    }
    if (m_selectedCompositeKey == compositeKey && m_selectedNotification == found) {
        return;
    }
    m_selectedCompositeKey = compositeKey;
    m_selectedNotification = found;
    Q_EMIT selectionChanged();
}

void CoreBridge::clearFilters() {
    m_activeCategory = QStringLiteral("all");
    m_activeAccountId.clear();
    m_activeRepository.clear();
    m_searchQuery.clear();
    requeryNotifications();
    Q_EMIT queryChanged();
}

void CoreBridge::copyToClipboard(const QString &text) const {
    if (auto *cb = QGuiApplication::clipboard()) {
        cb->setText(text);
    }
}

void CoreBridge::openExternalUrl(const QString &url) const {
    const QUrl parsed(url);
    if (parsed.isValid() && (parsed.scheme() == QStringLiteral("https") || parsed.scheme() == QStringLiteral("http"))) {
        QDesktopServices::openUrl(parsed);
    }
}

} // namespace forgecue

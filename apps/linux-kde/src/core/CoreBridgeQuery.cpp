#include "CoreBridge.h"

#include <QClipboard>
#include <QDesktopServices>
#include <QGuiApplication>
#include <QJsonArray>
#include <QSettings>
#include <QUrl>

namespace forgecue {

bool CoreBridge::isUnreadOnlyMode() const {
    return !m_showRead && !m_configController.delayNotificationState();
}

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
    m_syncStatus.applySnapshot(snap);
    m_configController.applyConfigStatus(snap.value(QStringLiteral("configStatus")).toObject());

    m_accounts.replaceFromSnapshot(snap);
    loadContainersAndFacetsSync();
    requeryNotifications();
    m_syncStatus.notifyRelativeTimeTick();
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

QVariantMap CoreBridge::facetCountsFiltered(int unreadOnlyMode) const {
    if (m_engine == nullptr) {
        return {};
    }
    const auto facetsRes = cabi::takeJsonResult(
        forgecue_engine_facet_counts_filtered(m_engine, unreadOnlyMode)
    );
    if (!facetsRes.ok || !facetsRes.document().isObject()) {
        return {};
    }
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
    return counts;
}

void CoreBridge::reloadFacetsSync() {
    if (m_engine == nullptr) {
        return;
    }
    const int mode = isUnreadOnlyMode() ? 1 : -1;
    m_syncStatus.setCategoryCounts(facetCountsFiltered(mode), true);
}

void CoreBridge::loadContainersAndFacetsSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto containersRes = cabi::takeJsonResult(forgecue_engine_container_summaries(m_engine));
    if (containersRes.ok && containersRes.document().isArray()) {
        m_containers.replaceFromArray(containersRes.document().array());
    }

    const int mode = isUnreadOnlyMode() ? 1 : -1;
    m_syncStatus.setCategoryCounts(facetCountsFiltered(mode), false);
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

    if (m_activeCategory == QStringLiteral("unread") || isUnreadOnlyMode()) {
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

void CoreBridge::setInFlightKeys(const QSet<QString> &keys) {
    m_notifications.setInFlightKeys(keys);
    syncSelectedNotification();
}

void CoreBridge::onAccountRemoved(const QString &accountId) {
    bool queryCleared = false;
    if (m_activeAccountId == accountId) {
        m_activeAccountId.clear();
        m_activeRepository.clear();
        queryCleared = true;
    }
    refreshSnapshotSync();
    if (!m_activeRepository.isEmpty() && m_activeAccountId.isEmpty()) {
        bool stillExists = false;
        for (int i = 0; i < m_containers.rowCount(); ++i) {
            if (m_containers.get(i).value(QStringLiteral("fullName")).toString() == m_activeRepository) {
                stillExists = true;
                break;
            }
        }
        if (!stillExists) {
            m_activeRepository.clear();
            requeryNotifications();
            queryCleared = true;
        }
    }
    if (queryCleared) {
        Q_EMIT queryChanged();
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

    if (m_engine != nullptr && !configReadOnly()) {
        const auto ui = config().value(QStringLiteral("ui")).toMap();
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
    reloadFacetsSync();
    requeryNotifications();
    Q_EMIT queryChanged();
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

bool CoreBridge::isNetworkHostLabel(const QString &label) const {
    const QByteArray utf8 = label.toUtf8();
    return forgecue_is_network_host_label(utf8.constData()) != 0;
}

int CoreBridge::avatarPaletteIndex(const QString &seed, int paletteLen) const {
    if (paletteLen <= 0) {
        return 0;
    }
    const QByteArray utf8 = seed.toUtf8();
    return static_cast<int>(
        forgecue_avatar_palette_index(utf8.constData(), static_cast<uint32_t>(paletteLen))
    );
}

QVariantMap CoreBridge::wcagAdjustedLabelRgb(const QString &hex, bool isDark) const {
    QVariantMap out;
    const QByteArray utf8 = hex.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_wcag_adjusted_label_rgb(utf8.constData(), isDark ? 1 : 0)
    );
    if (res.ok && res.document().isObject()) {
        const auto obj = res.document().object();
        const int r = obj.value(QStringLiteral("r")).toInt(0);
        const int g = obj.value(QStringLiteral("g")).toInt(0);
        const int b = obj.value(QStringLiteral("b")).toInt(0);
        out.insert(QStringLiteral("valid"), true);
        out.insert(QStringLiteral("r"), r);
        out.insert(QStringLiteral("g"), g);
        out.insert(QStringLiteral("b"), b);
        out.insert(QStringLiteral("color"), QColor(r, g, b));
        return out;
    }
    out.insert(QStringLiteral("valid"), false);
    return out;
}

QString CoreBridge::semanticTone(
    const QString &kind,
    const QString &value,
    const QString &subjectType
) const {
    const QByteArray kUtf8 = kind.toUtf8();
    const QByteArray vUtf8 = value.toUtf8();
    const QByteArray stUtf8 = subjectType.toUtf8();
    const auto res = cabi::takeJsonResult(forgecue_semantic_tone(
        kUtf8.constData(),
        vUtf8.constData(),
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

#include "SyncStatusController.h"

#include "platform/I18nHelper.h"

#include <QDateTime>
#include <QJsonArray>
#include <QJsonDocument>

namespace forgecue {

SyncStatusController::SyncStatusController(CoreBridgeHost *host, QObject *parent)
    : QObject(parent)
    , m_host(host) {}

void SyncStatusController::applySnapshot(const QJsonObject &snap) {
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
    if (globalErr.isObject()) {
        const auto parsed = cabi::ParsedError::fromJsonObject(globalErr.toObject());
        m_hasGlobalError = true;
        m_globalErrorKind = parsed.kind;
        m_globalErrorRaw = parsed.message;
        m_globalErrorSso = parsed.ssoRequired;
    } else {
        m_hasGlobalError = false;
        m_globalErrorKind.clear();
        m_globalErrorRaw.clear();
        m_globalErrorSso = false;
    }

    m_hasSsoError = m_globalErrorSso;
    const auto acctBuckets = snap.value(QStringLiteral("accountNotifications")).toArray();
    for (const auto &bVal : acctBuckets) {
        if (bVal.toObject().value(QStringLiteral("ssoRequired")).toBool(false)) {
            m_hasSsoError = true;
            break;
        }
    }

    const auto failures = snap.value(QStringLiteral("actionFailures")).toArray();
    if (!failures.isEmpty()) {
        const auto errObj = failures.first().toObject().value(QStringLiteral("error")).toObject();
        const auto parsed = cabi::ParsedError::fromJsonObject(errObj);
        m_hasActionFailure = true;
        m_actionFailureKind = parsed.kind;
        m_actionFailureRaw = parsed.message;
        m_actionFailureSso = parsed.ssoRequired;
    } else {
        m_hasActionFailure = false;
        m_actionFailureKind.clear();
        m_actionFailureRaw.clear();
        m_actionFailureSso = false;
    }

    refreshLocalizedErrors();
}

void SyncStatusController::refreshLocalizedErrors() {
    if (m_hasGlobalError && m_host != nullptr) {
        m_globalError = m_host->localizeError(m_globalErrorKind, m_globalErrorRaw, m_globalErrorSso);
    } else {
        m_globalError = m_hasGlobalError ? m_globalErrorRaw : QString();
    }

    if (m_hasActionFailure && m_host != nullptr) {
        m_actionFailureMessage = m_host->localizeError(
            m_actionFailureKind,
            m_actionFailureRaw,
            m_actionFailureSso
        );
    } else {
        m_actionFailureMessage = m_hasActionFailure ? m_actionFailureRaw : QString();
    }
}

void SyncStatusController::applyProgress(const QJsonObject &obj) {
    const bool inProgress = obj.value(QStringLiteral("inProgress")).toBool(false);
    const int completed = obj.value(QStringLiteral("completedAccounts")).toInt(0);
    const int total = obj.value(QStringLiteral("totalAccounts")).toInt(0);

    if (m_syncInProgress != inProgress
        || m_syncCompletedAccounts != completed
        || m_syncTotalAccounts != total) {
        m_syncInProgress = inProgress;
        m_syncCompletedAccounts = completed;
        m_syncTotalAccounts = total;
        Q_EMIT syncProgressChanged();
    }
}

void SyncStatusController::setCategoryCounts(QVariantMap counts, bool emitUpdate) {
    if (m_categoryCounts == counts) {
        return;
    }
    m_categoryCounts = std::move(counts);
    if (emitUpdate) {
        Q_EMIT snapshotUpdated();
    }
}

void SyncStatusController::relocalize() {
    refreshLocalizedErrors();
    Q_EMIT lastSyncRelativeTimeChanged();
    Q_EMIT snapshotUpdated();
}

void SyncStatusController::notifyRelativeTimeTick() {
    Q_EMIT lastSyncRelativeTimeChanged();
}

QString SyncStatusController::lastSyncRelativeTime() const {
    if (m_lastSyncAtIso.isEmpty()) {
        return {};
    }
    const QDateTime dt = QDateTime::fromString(m_lastSyncAtIso, Qt::ISODate);
    if (!dt.isValid()) {
        return {};
    }
    const qint64 epochMs = dt.toMSecsSinceEpoch();
    if (m_host != nullptr && m_host->i18n() != nullptr) {
        return m_host->i18n()->formatRelativeTime(epochMs, false);
    }

    const qint64 nowMs = QDateTime::currentMSecsSinceEpoch();
    const auto res = cabi::takeJsonResult(forgecue_classify_relative_time(epochMs, nowMs, -1));
    if (!res.ok || !res.document().isObject()) {
        return {};
    }
    const auto obj = res.document().object();
    const QString bucket = obj.value(QStringLiteral("bucket")).toString();
    const qint64 count = obj.value(QStringLiteral("count")).toInteger(0);
    if (bucket == QStringLiteral("just_now")) return QStringLiteral("just now");
    if (bucket == QStringLiteral("minutes")) return QStringLiteral("%1m ago").arg(count);
    if (bucket == QStringLiteral("hours")) return QStringLiteral("%1h ago").arg(count);
    if (bucket == QStringLiteral("days")) return QStringLiteral("%1d ago").arg(count);
    if (bucket == QStringLiteral("weeks")) return QStringLiteral("%1w ago").arg(count);
    if (bucket == QStringLiteral("months")) return QStringLiteral("%1mo ago").arg(count);
    if (bucket == QStringLiteral("years")) return QStringLiteral("%1y ago").arg(count);
    return {};
}

} // namespace forgecue

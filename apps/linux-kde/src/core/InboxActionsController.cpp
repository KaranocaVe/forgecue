#include "InboxActionsController.h"

#include "platform/I18nHelper.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMap>

namespace forgecue {

namespace {

QString makeCompositeKey(const QString &accountId, const QString &notificationId) {
    return accountId + QLatin1Char(':') + notificationId;
}

} // namespace

InboxActionsController::InboxActionsController(CoreBridgeHost *host, QObject *parent)
    : QObject(parent)
    , m_host(host) {}

InboxActionsController::~InboxActionsController() {
    cancelRefresh();
}

void InboxActionsController::resetRefreshCancelToken() {
    m_refreshCancel.reset(forgecue_cancel_token_new());
}

void InboxActionsController::cancelRefresh() {
    if (m_refreshCancel) {
        forgecue_cancel_token_cancel(m_refreshCancel.get());
        m_refreshCancel.reset();
    }
}

bool InboxActionsController::isInFlight(const QString &compositeKey) const {
    return !compositeKey.isEmpty() && m_inFlightKeys.contains(compositeKey);
}

bool InboxActionsController::tryBeginInFlight(const QString &compositeKey) {
    if (compositeKey.isEmpty() || m_inFlightKeys.contains(compositeKey)) {
        return false;
    }
    m_inFlightKeys.insert(compositeKey);
    ++m_inFlightRevision;
    m_host->setInFlightKeys(m_inFlightKeys);
    Q_EMIT inFlightChanged();
    return true;
}

void InboxActionsController::endInFlightKeys(const QStringList &keys) {
    bool removedAny = false;
    for (const QString &k : keys) {
        if (m_inFlightKeys.remove(k)) {
            removedAny = true;
        }
    }
    if (removedAny) {
        ++m_inFlightRevision;
        m_host->setInFlightKeys(m_inFlightKeys);
        Q_EMIT inFlightChanged();
    }
}

QString InboxActionsController::localizeReportError(const QJsonObject &reportObj) const {
    const auto errObj = reportObj.value(QStringLiteral("firstError")).toObject();
    const auto parsed = cabi::ParsedError::fromJsonObject(errObj);
    return m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired);
}

void InboxActionsController::refresh(bool force) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    if (!m_refreshCancel || forgecue_cancel_token_is_cancelled(m_refreshCancel.get()) != 0) {
        m_refreshCancel.reset(forgecue_cancel_token_new());
    }
    forgecue_engine_refresh(
        eng,
        force ? 1 : 0,
        m_refreshCancel.get(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (ok) {
                const auto doc = QJsonDocument::fromJson(data);
                if (doc.isObject()) {
                    m_host->applySnapshotJson(doc.object());
                } else {
                    m_host->refreshSnapshotSync();
                }
                Q_EMIT syncCompleted(true, {});
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")
                    || parsed.kind.compare(QStringLiteral("CANCELLED"), Qt::CaseInsensitive) == 0) {
                    return;
                }
                m_host->refreshSnapshotSync();
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                Q_EMIT syncCompleted(false, msg);
                m_host->emitToast(msg, QStringLiteral("error"));
            }
        })
    );
}

void InboxActionsController::notifySystemSleep() {
    if (ForgeCueEngine *eng = m_host->engine()) {
        forgecue_engine_notify_system_sleep(eng);
    }
}

void InboxActionsController::notifySystemWake() {
    if (ForgeCueEngine *eng = m_host->engine()) {
        forgecue_engine_notify_system_wake(eng);
    }
}

void InboxActionsController::notifyNetworkChange(bool online) {
    if (ForgeCueEngine *eng = m_host->engine()) {
        forgecue_engine_notify_network_change(eng, online ? 1 : 0);
    }
}

void InboxActionsController::notifyWindowFocused() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    forgecue_engine_notify_window_focused(
        eng,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &) {
            if (ok) {
                m_host->refreshSnapshotSync();
            }
        })
    );
}

void InboxActionsController::runSingleNotificationMutation(
    SingleMutationKind kind,
    const QString &accountId,
    const QString &notificationId
) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QString compositeKey = makeCompositeKey(accountId, notificationId);
    if (!tryBeginInFlight(compositeKey)) {
        return;
    }

    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("notificationIds"), QJsonArray{notificationId}},
    };
    const QByteArray payload = cabi::toCompactJson(req);

    auto *ctx = m_host->makeAsyncContext(
        [this, kind, compositeKey](bool ok, const QByteArray &data, const QByteArray &err) {
            endInFlightKeys({compositeKey});
            m_host->refreshSnapshotSync();
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (!obj.value(QStringLiteral("failedIds")).toArray().isEmpty()) {
                m_host->emitToast(localizeReportError(obj), QStringLiteral("error"));
                return;
            }
            switch (kind) {
            case SingleMutationKind::MarkRead:
                m_host->emitToast(m_host->trStr("toastMarkedRead", "Marked as read"), QStringLiteral("info"));
                break;
            case SingleMutationKind::MarkDone:
                m_host->emitToast(m_host->trStr("toastMarkedDone", "Marked as done"), QStringLiteral("info"));
                break;
            case SingleMutationKind::Resolve:
                m_host->emitToast(m_host->trStr("toastResolved", "Resolved remotely"), QStringLiteral("info"));
                break;
            }
        }
    );

    switch (kind) {
    case SingleMutationKind::MarkRead:
        forgecue_engine_mark_as_read(eng, payload.constData(), nullptr, m_host->asyncTrampoline(), ctx);
        break;
    case SingleMutationKind::MarkDone:
        forgecue_engine_mark_as_done(eng, payload.constData(), nullptr, m_host->asyncTrampoline(), ctx);
        break;
    case SingleMutationKind::Resolve:
        forgecue_engine_resolve_notifications(eng, payload.constData(), nullptr, m_host->asyncTrampoline(), ctx);
        break;
    }
}

void InboxActionsController::markAsRead(const QString &accountId, const QString &notificationId) {
    runSingleNotificationMutation(SingleMutationKind::MarkRead, accountId, notificationId);
}

void InboxActionsController::markAsDone(const QString &accountId, const QString &notificationId) {
    runSingleNotificationMutation(SingleMutationKind::MarkDone, accountId, notificationId);
}

void InboxActionsController::resolveNotification(const QString &accountId, const QString &notificationId) {
    runSingleNotificationMutation(SingleMutationKind::Resolve, accountId, notificationId);
}

void InboxActionsController::markBatchNotifications(const QVariantList &items, bool asDone) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || items.isEmpty()) {
        return;
    }

    QMap<QString, QJsonArray> byAccount;
    QMap<QString, QStringList> keysByAccount;

    for (const QVariant &v : items) {
        const QVariantMap map = v.toMap();
        const QString aid = map.value(QStringLiteral("accountId")).toString();
        const QString nid = map.contains(QStringLiteral("id"))
            ? map.value(QStringLiteral("id")).toString()
            : map.value(QStringLiteral("notificationId")).toString();
        if (aid.isEmpty() || nid.isEmpty()) {
            continue;
        }
        const QString compositeKey = makeCompositeKey(aid, nid);
        if (m_inFlightKeys.contains(compositeKey)) {
            continue;
        }
        m_inFlightKeys.insert(compositeKey);
        byAccount[aid].append(nid);
        keysByAccount[aid].append(compositeKey);
    }

    if (byAccount.isEmpty()) {
        return;
    }

    ++m_inFlightRevision;
    m_host->setInFlightKeys(m_inFlightKeys);
    Q_EMIT inFlightChanged();

    struct BatchState {
        int remaining = 0;
        int succeeded = 0;
        int failed = 0;
        QString firstError;
    };
    auto state = std::make_shared<BatchState>();
    state->remaining = byAccount.size();

    for (auto it = byAccount.cbegin(); it != byAccount.cend(); ++it) {
        const QJsonObject req{
            {QStringLiteral("accountId"), it.key()},
            {QStringLiteral("notificationIds"), it.value()},
        };
        const QByteArray payload = cabi::toCompactJson(req);
        const int batchLen = it.value().size();
        const QStringList acctKeys = keysByAccount.value(it.key());

        auto *ctx = m_host->makeAsyncContext(
            [this, state, batchLen, acctKeys, asDone](bool ok, const QByteArray &data, const QByteArray &err) {
                endInFlightKeys(acctKeys);
                if (!ok) {
                    state->failed += batchLen;
                    if (state->firstError.isEmpty()) {
                        const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                        state->firstError = m_host->localizeError(
                            parsed.effectiveKind(),
                            parsed.message,
                            parsed.ssoRequired
                        );
                    }
                } else {
                    const auto obj = QJsonDocument::fromJson(data).object();
                    const int okCount = obj.value(QStringLiteral("succeededIds")).toArray().size();
                    const int failCount = obj.value(QStringLiteral("failedIds")).toArray().size();
                    state->succeeded += okCount;
                    state->failed += failCount;
                    if (failCount > 0 && state->firstError.isEmpty()) {
                        state->firstError = localizeReportError(obj);
                    }
                }
                state->remaining--;
                if (state->remaining <= 0) {
                    m_host->refreshSnapshotSync();
                    if (state->failed > 0 && !state->firstError.isEmpty()) {
                        m_host->emitToast(state->firstError, QStringLiteral("error"));
                    } else if (state->succeeded > 0) {
                        I18nHelper *i18n = m_host->i18n();
                        const QString msg = asDone
                            ? (i18n
                                ? i18n->trPlural(
                                      QStringLiteral("Completed %1 notification"),
                                      QStringLiteral("Completed %1 notifications"),
                                      state->succeeded
                                  )
                                : QStringLiteral("Completed %1 notification(s)").arg(state->succeeded))
                            : (i18n
                                ? i18n->trPlural(
                                      QStringLiteral("Marked %1 notification as read"),
                                      QStringLiteral("Marked %1 notifications as read"),
                                      state->succeeded
                                  )
                                : QStringLiteral("Marked %1 notification(s) as read").arg(state->succeeded));
                        m_host->emitToast(msg, QStringLiteral("info"));
                    }
                }
            }
        );

        if (asDone) {
            forgecue_engine_mark_as_done(eng, payload.constData(), nullptr, m_host->asyncTrampoline(), ctx);
        } else {
            forgecue_engine_mark_as_read(eng, payload.constData(), nullptr, m_host->asyncTrampoline(), ctx);
        }
    }
}

void InboxActionsController::markBatchAsRead(const QVariantList &items) {
    markBatchNotifications(items, false);
}

void InboxActionsController::markBatchAsDone(const QVariantList &items) {
    markBatchNotifications(items, true);
}

void InboxActionsController::unsubscribeNotification(const QString &accountId, const QString &notificationId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QString compositeKey = makeCompositeKey(accountId, notificationId);
    if (!tryBeginInFlight(compositeKey)) {
        return;
    }

    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_unsubscribe(
        eng,
        aid.constData(),
        nid.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, compositeKey](bool ok, const QByteArray &, const QByteArray &err) {
            endInFlightKeys({compositeKey});
            m_host->refreshSnapshotSync();
            if (ok) {
                m_host->emitToast(
                    m_host->trStr("toastUnsubscribed", "Unsubscribed from thread"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
            }
        })
    );
}

void InboxActionsController::openNotification(const QString &accountId, const QString &notificationId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QString compositeKey = makeCompositeKey(accountId, notificationId);
    if (!tryBeginInFlight(compositeKey)) {
        return;
    }

    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_open_notification(
        eng,
        aid.constData(),
        nid.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, compositeKey](bool ok, const QByteArray &, const QByteArray &err) {
            endInFlightKeys({compositeKey});
            m_host->refreshSnapshotSync();
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
            }
        })
    );
}

void InboxActionsController::copyNotificationLink(const QString &accountId, const QString &notificationId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_resolve_notification_url(
        eng,
        aid.constData(),
        nid.constData(),
        1,
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
                return;
            }
            const QString parsedUrl = cabi::parseJsonStringValue(data);
            const QString url = parsedUrl.isEmpty() ? QString::fromUtf8(data) : parsedUrl;
            if (!url.isEmpty()) {
                m_host->copyToClipboard(url);
                m_host->emitToast(
                    m_host->trStr("toastLinkCopied", "Link copied to clipboard"),
                    QStringLiteral("info")
                );
            }
        })
    );
}

void InboxActionsController::markRepository(const QString &accountId, const QString &repoFullName, bool asDone) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty() || repoFullName.isEmpty()) {
        return;
    }
    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("repositoryFullName"), repoFullName},
        {QStringLiteral("asDone"), asDone},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_mark_repository(
        eng,
        payload.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, asDone](bool ok, const QByteArray &, const QByteArray &err) {
            m_host->refreshSnapshotSync();
            if (ok) {
                m_host->emitToast(
                    asDone ? m_host->trStr("toastGroupDone", "Group marked as done")
                           : m_host->trStr("toastGroupRead", "Group marked as read"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
            }
        })
    );
}

void InboxActionsController::markAll(bool asDone) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    forgecue_engine_mark_all(
        eng,
        asDone ? 1 : 0,
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, asDone](bool ok, const QByteArray &, const QByteArray &err) {
            m_host->refreshSnapshotSync();
            if (ok) {
                m_host->emitToast(
                    asDone ? m_host->trStr("toastAllDone", "All eligible items marked as done")
                           : m_host->trStr("toastAllRead", "All notifications marked as read"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
            }
        })
    );
}

QVariantMap InboxActionsController::classifyBatchDone(const QVariantList &items) const {
    QJsonArray arr;
    for (const QVariant &v : items) {
        const QVariantMap row = v.toMap();
        const QString accountId = row.value(QStringLiteral("accountId")).toString();
        const QVariantMap eligMap = row.contains(QStringLiteral("eligibility"))
            ? row.value(QStringLiteral("eligibility")).toMap()
            : row;

        QJsonObject eligObj{
            {QStringLiteral("canMarkRead"), eligMap.value(QStringLiteral("canMarkRead"), row.value(QStringLiteral("unread"), false)).toBool()},
            {QStringLiteral("canMarkDone"), eligMap.value(QStringLiteral("canMarkDone"), false).toBool()},
            {QStringLiteral("isDestructiveDone"), eligMap.value(QStringLiteral("isDestructiveDone"), false).toBool()},
            {QStringLiteral("isSafeForAutoDone"), eligMap.value(QStringLiteral("isSafeForAutoDone"), false).toBool()},
            {QStringLiteral("doneSemantics"), eligMap.value(QStringLiteral("doneSemantics"), QStringLiteral("none")).toString()},
            {QStringLiteral("canResolve"), eligMap.value(QStringLiteral("canResolve"), false).toBool()},
            {QStringLiteral("canUnsubscribe"), eligMap.value(QStringLiteral("canUnsubscribe"), false).toBool()},
        };
        arr.append(QJsonObject{
            {QStringLiteral("accountId"), accountId},
            {QStringLiteral("eligibility"), eligObj},
        });
    }

    const QByteArray payload = cabi::toCompactJson(arr);
    const auto res = cabi::takeJsonResult(forgecue_classify_batch_done(payload.constData()));
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    return {
        {QStringLiteral("eligibleCount"), 0},
        {QStringLiteral("destructiveCount"), 0},
        {QStringLiteral("safeCount"), 0},
        {QStringLiteral("distinctDestructiveAccounts"), 0},
        {QStringLiteral("dominantSemantics"), QStringLiteral("none")},
        {QStringLiteral("isMixedDestructive"), false},
        {QStringLiteral("requiresConfirmation"), false},
    };
}

} // namespace forgecue

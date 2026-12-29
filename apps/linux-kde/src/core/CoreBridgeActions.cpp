#include "CoreBridge.h"

#include "platform/I18nHelper.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QMap>

namespace forgecue {

void CoreBridge::refresh(bool force) {
    if (m_engine == nullptr) {
        return;
    }
    if (!m_refreshCancel || forgecue_cancel_token_is_cancelled(m_refreshCancel.get()) != 0) {
        m_refreshCancel.reset(forgecue_cancel_token_new());
    }
    forgecue_engine_refresh(
        m_engine,
        force ? 1 : 0,
        m_refreshCancel.get(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (ok) {
                const auto doc = QJsonDocument::fromJson(data);
                if (doc.isObject()) {
                    applySnapshotJson(doc.object());
                } else {
                    refreshSnapshotSync();
                }
                Q_EMIT syncCompleted(true, {});
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")) {
                    return;
                }
                refreshSnapshotSync();
                Q_EMIT syncCompleted(false, parsed.message);
                Q_EMIT toastRequested(parsed.message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::notifySystemSleep() {
    if (m_engine != nullptr) {
        forgecue_engine_notify_system_sleep(m_engine);
    }
}

void CoreBridge::notifySystemWake() {
    if (m_engine != nullptr) {
        forgecue_engine_notify_system_wake(m_engine);
    }
}

void CoreBridge::notifyNetworkChange(bool online) {
    if (m_engine != nullptr) {
        forgecue_engine_notify_network_change(m_engine, online ? 1 : 0);
    }
}

void CoreBridge::notifyWindowFocused() {
    if (m_engine == nullptr) {
        return;
    }
    forgecue_engine_notify_window_focused(
        m_engine,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &) {
            if (ok) {
                refreshSnapshotSync();
            }
        })
    );
}

void CoreBridge::markAsRead(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("notificationIds"), QJsonArray{notificationId}},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_mark_as_read(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (!obj.value(QStringLiteral("failedIds")).toArray().isEmpty()) {
                const QString msg = obj.value(QStringLiteral("firstError")).toObject()
                    .value(QStringLiteral("message")).toString();
                Q_EMIT toastRequested(msg, QStringLiteral("error"));
            } else {
                Q_EMIT toastRequested(trStr("toastMarkedRead", "Marked as read"), QStringLiteral("info"));
            }
        })
    );
}

void CoreBridge::markAsDone(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("notificationIds"), QJsonArray{notificationId}},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_mark_as_done(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (!obj.value(QStringLiteral("failedIds")).toArray().isEmpty()) {
                const QString msg = obj.value(QStringLiteral("firstError")).toObject()
                    .value(QStringLiteral("message")).toString();
                Q_EMIT toastRequested(msg, QStringLiteral("error"));
            } else {
                Q_EMIT toastRequested(trStr("toastMarkedDone", "Marked as done"), QStringLiteral("info"));
            }
        })
    );
}

void CoreBridge::markBatchAsRead(const QVariantList &items) {
    if (m_engine == nullptr || items.isEmpty()) {
        return;
    }
    QMap<QString, QJsonArray> byAccount;
    for (const QVariant &v : items) {
        const QVariantMap map = v.toMap();
        const QString aid = map.value(QStringLiteral("accountId")).toString();
        const QString nid = map.contains(QStringLiteral("id"))
            ? map.value(QStringLiteral("id")).toString()
            : map.value(QStringLiteral("notificationId")).toString();
        if (!aid.isEmpty() && !nid.isEmpty()) {
            byAccount[aid].append(nid);
        }
    }
    if (byAccount.isEmpty()) {
        return;
    }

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
        forgecue_engine_mark_as_read(
            m_engine,
            payload.constData(),
            nullptr,
            &CoreBridge::asyncCallbackTrampoline,
            makeAsyncContext([this, state, batchLen](bool ok, const QByteArray &data, const QByteArray &err) {
                if (!ok) {
                    state->failed += batchLen;
                    if (state->firstError.isEmpty()) {
                        state->firstError = cabi::ParsedError::fromJsonBytes(err).message;
                    }
                } else {
                    const auto obj = QJsonDocument::fromJson(data).object();
                    const int okCount = obj.value(QStringLiteral("succeededIds")).toArray().size();
                    const int failCount = obj.value(QStringLiteral("failedIds")).toArray().size();
                    state->succeeded += okCount;
                    state->failed += failCount;
                    if (failCount > 0 && state->firstError.isEmpty()) {
                        state->firstError = obj.value(QStringLiteral("firstError")).toObject()
                            .value(QStringLiteral("message")).toString();
                    }
                }
                state->remaining--;
                if (state->remaining <= 0) {
                    refreshSnapshotSync();
                    if (state->failed > 0 && !state->firstError.isEmpty()) {
                        Q_EMIT toastRequested(state->firstError, QStringLiteral("error"));
                    } else if (state->succeeded > 0) {
                        const QString msg = m_i18n
                            ? m_i18n->trPlural(
                                  QStringLiteral("Marked %1 notification as read"),
                                  QStringLiteral("Marked %1 notifications as read"),
                                  state->succeeded
                              )
                            : QStringLiteral("Marked %1 notification(s) as read").arg(state->succeeded);
                        Q_EMIT toastRequested(msg, QStringLiteral("info"));
                    }
                }
            })
        );
    }
}

void CoreBridge::markBatchAsDone(const QVariantList &items) {
    if (m_engine == nullptr || items.isEmpty()) {
        return;
    }
    QMap<QString, QJsonArray> byAccount;
    for (const QVariant &v : items) {
        const QVariantMap map = v.toMap();
        const QString aid = map.value(QStringLiteral("accountId")).toString();
        const QString nid = map.contains(QStringLiteral("id"))
            ? map.value(QStringLiteral("id")).toString()
            : map.value(QStringLiteral("notificationId")).toString();
        if (!aid.isEmpty() && !nid.isEmpty()) {
            byAccount[aid].append(nid);
        }
    }
    if (byAccount.isEmpty()) {
        return;
    }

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
        forgecue_engine_mark_as_done(
            m_engine,
            payload.constData(),
            nullptr,
            &CoreBridge::asyncCallbackTrampoline,
            makeAsyncContext([this, state, batchLen](bool ok, const QByteArray &data, const QByteArray &err) {
                if (!ok) {
                    state->failed += batchLen;
                    if (state->firstError.isEmpty()) {
                        state->firstError = cabi::ParsedError::fromJsonBytes(err).message;
                    }
                } else {
                    const auto obj = QJsonDocument::fromJson(data).object();
                    const int okCount = obj.value(QStringLiteral("succeededIds")).toArray().size();
                    const int failCount = obj.value(QStringLiteral("failedIds")).toArray().size();
                    state->succeeded += okCount;
                    state->failed += failCount;
                    if (failCount > 0 && state->firstError.isEmpty()) {
                        state->firstError = obj.value(QStringLiteral("firstError")).toObject()
                            .value(QStringLiteral("message")).toString();
                    }
                }
                state->remaining--;
                if (state->remaining <= 0) {
                    refreshSnapshotSync();
                    if (state->failed > 0 && !state->firstError.isEmpty()) {
                        Q_EMIT toastRequested(state->firstError, QStringLiteral("error"));
                    } else if (state->succeeded > 0) {
                        const QString msg = m_i18n
                            ? m_i18n->trPlural(
                                  QStringLiteral("Completed %1 notification"),
                                  QStringLiteral("Completed %1 notifications"),
                                  state->succeeded
                              )
                            : QStringLiteral("Completed %1 notification(s)").arg(state->succeeded);
                        Q_EMIT toastRequested(msg, QStringLiteral("info"));
                    }
                }
            })
        );
    }
}

void CoreBridge::resolveNotification(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("notificationIds"), QJsonArray{notificationId}},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_resolve_notifications(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (!obj.value(QStringLiteral("failedIds")).toArray().isEmpty()) {
                const QString msg = obj.value(QStringLiteral("firstError")).toObject()
                    .value(QStringLiteral("message")).toString();
                Q_EMIT toastRequested(msg, QStringLiteral("error"));
            } else {
                Q_EMIT toastRequested(trStr("toastResolved", "Resolved remotely"), QStringLiteral("info"));
            }
        })
    );
}

void CoreBridge::unsubscribeNotification(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_unsubscribe(
        m_engine,
        aid.constData(),
        nid.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (ok) {
                Q_EMIT toastRequested(trStr("toastUnsubscribed", "Unsubscribed from thread"), QStringLiteral("info"));
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::openNotification(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_open_notification(
        m_engine,
        aid.constData(),
        nid.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::copyNotificationLink(const QString &accountId, const QString &notificationId) {
    if (m_engine == nullptr || accountId.isEmpty() || notificationId.isEmpty()) {
        return;
    }
    const QByteArray aid = accountId.toUtf8();
    const QByteArray nid = notificationId.toUtf8();
    forgecue_engine_resolve_notification_url(
        m_engine,
        aid.constData(),
        nid.constData(),
        1,
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
                return;
            }
            const auto wrapped = QJsonDocument::fromJson(QByteArrayLiteral("[") + data + QByteArrayLiteral("]"));
            const QString url = wrapped.isArray() && !wrapped.array().isEmpty()
                ? wrapped.array().first().toString()
                : QString::fromUtf8(data);
            if (!url.isEmpty()) {
                copyToClipboard(url);
                Q_EMIT toastRequested(trStr("toastLinkCopied", "Link copied to clipboard"), QStringLiteral("info"));
            }
        })
    );
}

void CoreBridge::markRepository(const QString &accountId, const QString &repoFullName, bool asDone) {
    if (m_engine == nullptr || accountId.isEmpty() || repoFullName.isEmpty()) {
        return;
    }
    const QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("repositoryFullName"), repoFullName},
        {QStringLiteral("asDone"), asDone},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_mark_repository(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this, asDone](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (ok) {
                Q_EMIT toastRequested(
                    asDone ? trStr("toastGroupDone", "Group marked as done")
                           : trStr("toastGroupRead", "Group marked as read"),
                    QStringLiteral("info")
                );
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::markAll(bool asDone) {
    if (m_engine == nullptr) {
        return;
    }
    forgecue_engine_mark_all(
        m_engine,
        asDone ? 1 : 0,
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this, asDone](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (ok) {
                Q_EMIT toastRequested(
                    asDone ? trStr("toastAllDone", "All eligible items marked as done")
                           : trStr("toastAllRead", "All notifications marked as read"),
                    QStringLiteral("info")
                );
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

} // namespace forgecue

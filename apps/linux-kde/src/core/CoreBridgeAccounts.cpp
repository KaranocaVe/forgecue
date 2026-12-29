#include "CoreBridge.h"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMetaObject>

namespace forgecue {

void CoreBridge::setAccountBusy(bool busy) {
    if (m_accountBusy != busy) {
        m_accountBusy = busy;
        Q_EMIT accountBusyChanged();
    }
}

void CoreBridge::deviceFlowStartTrampoline(
    void *userData,
    int32_t ok,
    ForgeCueDeviceFlowSession *session,
    const char *infoJson,
    const char *errorJson
) {
    std::unique_ptr<DeviceFlowStartContext> ctx(static_cast<DeviceFlowStartContext *>(userData));
    std::shared_ptr<ForgeCueDeviceFlowSession> ownedSession(
        session,
        [](ForgeCueDeviceFlowSession *s) {
            if (s != nullptr) {
                forgecue_device_flow_session_free(s);
            }
        }
    );

    if (!ctx || !ctx->guard) {
        return;
    }

    auto guard = ctx->guard;
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive) {
        return;
    }

    const QByteArray info = infoJson != nullptr ? QByteArray(infoJson) : QByteArray();
    const QByteArray err = errorJson != nullptr ? QByteArray(errorJson) : QByteArray();
    const bool success = (ok != 0);
    const bool isCustom = ctx->isCustomApp;
    const quint64 generation = ctx->generation;

    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }

    QMetaObject::invokeMethod(
        app,
        [guard, ownedSession = std::move(ownedSession), success, isCustom, generation, info, err]() mutable {
            CoreBridge *self = nullptr;
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                if (!guard->alive || !guard->bridge) {
                    return;
                }
                self = guard->bridge.data();
            }

            // Discard stale start completions from cancelled or superseded flows
            // (ownedSession is automatically freed on return).
            if (generation != self->m_deviceFlowGeneration) {
                return;
            }

            self->setAccountBusy(false);

            if (!success || !ownedSession) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")) {
                    self->clearDeviceFlowState();
                    return;
                }
                self->clearDeviceFlowState(parsed.message);
                Q_EMIT self->accountOperationError(parsed.message);
                return;
            }

            const auto obj = QJsonDocument::fromJson(info).object();
            self->m_deviceFlowSession = std::move(ownedSession);
            self->m_deviceFlowCustomApp = isCustom;
            self->m_deviceFlowUserCode = obj.value(QStringLiteral("userCode")).toString();
            self->m_deviceFlowVerificationUri = obj.value(QStringLiteral("verificationUri")).toString();
            self->m_deviceFlowStatus = self->trStr(
                "deviceFlowWaiting",
                "Waiting for browser authorization…"
            );
            const int intervalSecs = qMax(2, obj.value(QStringLiteral("intervalSecs")).toInt(5));
            Q_EMIT self->deviceFlowChanged();
            self->m_deviceFlowPollTimer.start(intervalSecs * 1000);
        },
        Qt::QueuedConnection
    );
}

void CoreBridge::addAccountPat(
    const QString &forge,
    const QString &hostname,
    const QString &token,
    const QString &username
) {
    if (m_engine == nullptr) {
        return;
    }
    setAccountBusy(true);
    QJsonObject req{
        {QStringLiteral("forge"), forge},
        {QStringLiteral("hostname"), hostname.trimmed()},
        {QStringLiteral("token"), token.trimmed()},
    };
    if (!username.trimmed().isEmpty()) {
        req.insert(QStringLiteral("username"), username.trimmed());
    }
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_add_account_pat(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                Q_EMIT toastRequested(trStr("toastAccountConnected", "Account connected"), QStringLiteral("info"));
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(parsed.message);
            }
        })
    );
}

void CoreBridge::addAccountPublic(const QString &forge, const QString &hostname) {
    if (m_engine == nullptr) {
        return;
    }
    setAccountBusy(true);
    const QJsonObject req{
        {QStringLiteral("forge"), forge},
        {QStringLiteral("hostname"), hostname.trimmed()},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_add_account_public(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                Q_EMIT toastRequested(trStr("toastPublicSourceConnected", "Public source connected"), QStringLiteral("info"));
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(parsed.message);
            }
        })
    );
}

void CoreBridge::startGitHubDeviceFlow(
    const QString &hostname,
    const QString &clientId,
    bool fullScopes
) {
    if (m_engine == nullptr) {
        return;
    }
    cancelGitHubDeviceFlow();
    const quint64 generation = ++m_deviceFlowGeneration;
    setAccountBusy(true);
    m_deviceFlowCancel.reset(forgecue_cancel_token_new());

    const QJsonObject req{
        {QStringLiteral("hostname"), hostname.trimmed()},
        {QStringLiteral("clientId"), clientId.trimmed()},
        {QStringLiteral("fullScopes"), fullScopes},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    auto *ctx = new DeviceFlowStartContext{m_guard, true, generation};

    forgecue_engine_start_github_device_flow(
        m_engine,
        payload.constData(),
        m_deviceFlowCancel.get(),
        &CoreBridge::deviceFlowStartTrampoline,
        ctx
    );
}

void CoreBridge::pollDeviceFlowStep() {
    if (m_engine == nullptr || !m_deviceFlowSession) {
        return;
    }
    // Keep session shared_ptr alive until Rust finishes polling
    auto sessionRef = m_deviceFlowSession;
    const quint64 generation = m_deviceFlowGeneration;
    forgecue_engine_poll_github_device_flow(
        m_engine,
        sessionRef.get(),
        m_deviceFlowCustomApp ? 1 : 0,
        m_deviceFlowCancel.get(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this, sessionRef, generation](bool ok, const QByteArray &data, const QByteArray &err) {
            Q_UNUSED(sessionRef);
            if (generation != m_deviceFlowGeneration
                || !m_deviceFlowSession
                || m_deviceFlowSession.get() != sessionRef.get()) {
                return;
            }
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")) {
                    return;
                }
                clearDeviceFlowState(parsed.message);
                Q_EMIT accountOperationError(parsed.message);
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (obj.value(QStringLiteral("authorized")).toBool(false)) {
                const auto acct = obj.value(QStringLiteral("account")).toObject().toVariantMap();
                clearDeviceFlowState();
                refreshSnapshotSync();
                Q_EMIT accountAdded(acct);
                Q_EMIT toastRequested(trStr("toastGitHubAuthorized", "GitHub account authorized"), QStringLiteral("info"));
            } else {
                const int nextSecs = qMax(2, obj.value(QStringLiteral("nextIntervalSecs")).toInt(5));
                m_deviceFlowPollTimer.start(nextSecs * 1000);
            }
        })
    );
}

void CoreBridge::cancelGitHubDeviceFlow() {
    ++m_deviceFlowGeneration;
    m_deviceFlowPollTimer.stop();
    if (m_deviceFlowCancel) {
        forgecue_cancel_token_cancel(m_deviceFlowCancel.get());
        m_deviceFlowCancel.reset();
    }
    setAccountBusy(false);
    clearDeviceFlowState();
}

void CoreBridge::clearDeviceFlowState(const QString &statusMsg) {
    m_deviceFlowPollTimer.stop();
    m_deviceFlowSession.reset();
    m_deviceFlowUserCode.clear();
    m_deviceFlowVerificationUri.clear();
    m_deviceFlowStatus = statusMsg;
    Q_EMIT deviceFlowChanged();
}

void CoreBridge::clearGitHubCliAccounts() {
    ++m_ghCliGeneration;
    const bool changed = m_ghCliDiscovering
        || m_ghCliDiscoveryAttempted
        || !m_ghCliAccounts.isEmpty();
    m_ghCliDiscovering = false;
    m_ghCliDiscoveryAttempted = false;
    m_ghCliAccounts.clear();
    if (changed) {
        Q_EMIT ghCliChanged();
    }
}

void CoreBridge::discoverGitHubCliAccounts(const QString &hostname) {
    if (m_engine == nullptr) {
        return;
    }
    const quint64 generation = ++m_ghCliGeneration;
    m_ghCliDiscovering = true;
    m_ghCliDiscoveryAttempted = false;
    m_ghCliAccounts.clear();
    Q_EMIT ghCliChanged();

    const QByteArray host = hostname.trimmed().isEmpty()
        ? QByteArrayLiteral("github.com")
        : hostname.trimmed().toUtf8();
    forgecue_engine_discover_github_cli_accounts(
        m_engine,
        host.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this, generation](bool ok, const QByteArray &data, const QByteArray &err) {
            if (generation != m_ghCliGeneration) {
                return;
            }
            m_ghCliDiscovering = false;
            if (ok) {
                const auto arr = QJsonDocument::fromJson(data).array();
                QVariantList out;
                out.reserve(arr.size());
                for (const auto &v : arr) {
                    out.append(v.toVariant());
                }
                m_ghCliAccounts = std::move(out);
                m_ghCliDiscoveryAttempted = true;
            } else {
                Q_EMIT accountOperationError(cabi::ParsedError::fromJsonBytes(err).message);
            }
            Q_EMIT ghCliChanged();
        })
    );
}

void CoreBridge::addAccountGitHubCli(
    const QString &hostname,
    const QString &identityKind,
    const QString &cliLogin
) {
    if (m_engine == nullptr) {
        return;
    }
    setAccountBusy(true);
    QJsonObject req{
        {QStringLiteral("hostname"), hostname.trimmed().isEmpty() ? QStringLiteral("github.com") : hostname.trimmed()},
    };
    if (!identityKind.isEmpty()) {
        req.insert(QStringLiteral("identityKind"), identityKind);
    }
    if (!cliLogin.isEmpty()) {
        req.insert(QStringLiteral("cliLogin"), cliLogin);
    }
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_add_account_github_cli(
        m_engine,
        payload.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                Q_EMIT toastRequested(trStr("toastGhCliConnected", "GitHub CLI account connected"), QStringLiteral("info"));
            } else {
                Q_EMIT accountOperationError(cabi::ParsedError::fromJsonBytes(err).message);
            }
        })
    );
}

void CoreBridge::removeAccount(const QString &accountId) {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_remove_account(
        m_engine,
        id.constData(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this, accountId](bool ok, const QByteArray &, const QByteArray &err) {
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
            if (ok) {
                Q_EMIT toastRequested(trStr("toastAccountRemoved", "Account removed"), QStringLiteral("info"));
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::setPrimaryAccount(const QString &accountId) {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_set_primary_account(
        m_engine,
        id.constData(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::setAccountDeliveryPolicy(
    const QString &accountId,
    bool includeInBadge,
    bool notifyOs,
    const QString &minNotifyUrgency
) {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return;
    }
    QJsonObject req{
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("includeInBadge"), includeInBadge},
        {QStringLiteral("notifyOs"), notifyOs},
    };
    if (!minNotifyUrgency.trimmed().isEmpty()) {
        req.insert(QStringLiteral("minNotifyUrgency"), minNotifyUrgency.trimmed());
    }
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_set_account_delivery_policy(
        m_engine,
        payload.constData(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::resetAccountDeliveryPolicy(const QString &accountId) {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_reset_account_delivery_policy(
        m_engine,
        id.constData(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (!ok) {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::refreshAccountMetadata(const QString &accountId) {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_refresh_account_metadata(
        m_engine,
        id.constData(),
        nullptr,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            refreshSnapshotSync();
            if (ok) {
                Q_EMIT toastRequested(
                    trStr("toastAccountMetadataRefreshed", "Account metadata refreshed"),
                    QStringLiteral("info")
                );
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

QVariantMap CoreBridge::accountWebUrls(const QString &accountId) const {
    if (m_engine == nullptr || accountId.isEmpty()) {
        return {};
    }
    const QByteArray id = accountId.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_account_web_urls(m_engine, id.constData())
    );
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    return {};
}

} // namespace forgecue

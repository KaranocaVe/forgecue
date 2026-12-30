#include "AccountOnboardingController.h"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMetaObject>

namespace forgecue {

AccountOnboardingController::AccountOnboardingController(CoreBridgeHost *host, QObject *parent)
    : QObject(parent)
    , m_host(host) {
    m_deviceFlowPollTimer.setSingleShot(true);
    connect(&m_deviceFlowPollTimer, &QTimer::timeout, this, &AccountOnboardingController::pollDeviceFlowStep);
}

AccountOnboardingController::~AccountOnboardingController() {
    cancelAll();
}

void AccountOnboardingController::cancelAll() {
    m_deviceFlowPollTimer.stop();
    ++m_deviceFlowGeneration;
    ++m_ghCliGeneration;
    if (m_deviceFlowCancel) {
        forgecue_cancel_token_cancel(m_deviceFlowCancel.get());
        m_deviceFlowCancel.reset();
    }
    m_deviceFlowSession.reset();
}

void AccountOnboardingController::setAccountBusy(bool busy) {
    if (m_accountBusy != busy) {
        m_accountBusy = busy;
        Q_EMIT accountBusyChanged();
    }
}

void AccountOnboardingController::deviceFlowStartTrampoline(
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
    const QPointer<AccountOnboardingController> ctrl = ctx->controller;

    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }

    QMetaObject::invokeMethod(
        app,
        [guard, ctrl, ownedSession = std::move(ownedSession), success, isCustom, generation, info, err]() mutable {
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                if (!guard->alive || ctrl.isNull()) {
                    return;
                }
            }
            AccountOnboardingController *self = ctrl.data();
            if (generation != self->m_deviceFlowGeneration) {
                return;
            }

            self->setAccountBusy(false);

            if (!success || !ownedSession) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")
                    || parsed.kind.compare(QStringLiteral("CANCELLED"), Qt::CaseInsensitive) == 0) {
                    self->clearDeviceFlowState();
                    return;
                }
                const QString localized = self->m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                self->clearDeviceFlowState(localized);
                Q_EMIT self->accountOperationError(localized);
                return;
            }

            const auto obj = QJsonDocument::fromJson(info).object();
            self->m_deviceFlowSession = std::move(ownedSession);
            self->m_deviceFlowCustomApp = isCustom;
            self->m_deviceFlowUserCode = obj.value(QStringLiteral("userCode")).toString();
            self->m_deviceFlowVerificationUri = obj.value(QStringLiteral("verificationUri")).toString();
            self->m_deviceFlowStatus = self->m_host->trStr(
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

void AccountOnboardingController::addAccountPat(
    const QString &forge,
    const QString &hostname,
    const QString &token,
    const QString &username
) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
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
        eng,
        payload.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                m_host->refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                m_host->emitToast(m_host->trStr("toastAccountConnected", "Account connected"), QStringLiteral("info"));
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired)
                );
            }
        })
    );
}

void AccountOnboardingController::addAccountPublic(const QString &forge, const QString &hostname) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    setAccountBusy(true);
    const QJsonObject req{
        {QStringLiteral("forge"), forge},
        {QStringLiteral("hostname"), hostname.trimmed()},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    forgecue_engine_add_account_public(
        eng,
        payload.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                m_host->refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                m_host->emitToast(
                    m_host->trStr("toastPublicSourceConnected", "Public source connected"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired)
                );
            }
        })
    );
}

void AccountOnboardingController::startGitHubDeviceFlow(
    const QString &hostname,
    const QString &clientId,
    bool fullScopes
) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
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
    auto *ctx = new DeviceFlowStartContext{m_host->callbackGuard(), this, true, generation};

    forgecue_engine_start_github_device_flow(
        eng,
        payload.constData(),
        m_deviceFlowCancel.get(),
        &AccountOnboardingController::deviceFlowStartTrampoline,
        ctx
    );
}

void AccountOnboardingController::pollDeviceFlowStep() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || !m_deviceFlowSession) {
        return;
    }
    auto sessionRef = m_deviceFlowSession;
    const quint64 generation = m_deviceFlowGeneration;
    forgecue_engine_poll_github_device_flow(
        eng,
        sessionRef.get(),
        m_deviceFlowCustomApp ? 1 : 0,
        m_deviceFlowCancel.get(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, sessionRef, generation](bool ok, const QByteArray &data, const QByteArray &err) {
            Q_UNUSED(sessionRef);
            if (generation != m_deviceFlowGeneration
                || !m_deviceFlowSession
                || m_deviceFlowSession.get() != sessionRef.get()) {
                return;
            }
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                if (parsed.code == QStringLiteral("cancelled")
                    || parsed.kind.compare(QStringLiteral("CANCELLED"), Qt::CaseInsensitive) == 0) {
                    return;
                }
                const QString localized = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                clearDeviceFlowState(localized);
                Q_EMIT accountOperationError(localized);
                return;
            }
            const auto obj = QJsonDocument::fromJson(data).object();
            if (obj.value(QStringLiteral("authorized")).toBool(false)) {
                const auto acct = obj.value(QStringLiteral("account")).toObject().toVariantMap();
                clearDeviceFlowState();
                m_host->refreshSnapshotSync();
                Q_EMIT accountAdded(acct);
                m_host->emitToast(
                    m_host->trStr("toastGitHubAuthorized", "GitHub account authorized"),
                    QStringLiteral("info")
                );
            } else {
                const int nextSecs = qMax(2, obj.value(QStringLiteral("nextIntervalSecs")).toInt(5));
                m_deviceFlowPollTimer.start(nextSecs * 1000);
            }
        })
    );
}

void AccountOnboardingController::cancelGitHubDeviceFlow() {
    ++m_deviceFlowGeneration;
    m_deviceFlowPollTimer.stop();
    if (m_deviceFlowCancel) {
        forgecue_cancel_token_cancel(m_deviceFlowCancel.get());
        m_deviceFlowCancel.reset();
    }
    setAccountBusy(false);
    clearDeviceFlowState();
}

void AccountOnboardingController::clearDeviceFlowState(const QString &statusMsg) {
    m_deviceFlowPollTimer.stop();
    m_deviceFlowSession.reset();
    m_deviceFlowUserCode.clear();
    m_deviceFlowVerificationUri.clear();
    m_deviceFlowStatus = statusMsg;
    Q_EMIT deviceFlowChanged();
}

void AccountOnboardingController::clearGitHubCliAccounts() {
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

void AccountOnboardingController::discoverGitHubCliAccounts(const QString &hostname) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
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
        eng,
        host.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, generation](bool ok, const QByteArray &data, const QByteArray &err) {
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
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired)
                );
            }
            Q_EMIT ghCliChanged();
        })
    );
}

void AccountOnboardingController::addAccountGitHubCli(
    const QString &hostname,
    const QString &identityKind,
    const QString &cliLogin
) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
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
        eng,
        payload.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            setAccountBusy(false);
            if (ok) {
                m_host->refreshSnapshotSync();
                const auto acct = QJsonDocument::fromJson(data).object().toVariantMap();
                Q_EMIT accountAdded(acct);
                m_host->emitToast(
                    m_host->trStr("toastGhCliConnected", "GitHub CLI account connected"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT accountOperationError(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired)
                );
            }
        })
    );
}

void AccountOnboardingController::removeAccount(const QString &accountId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_remove_account(
        eng,
        id.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this, accountId](bool ok, const QByteArray &, const QByteArray &err) {
            m_host->onAccountRemoved(accountId);
            if (ok) {
                m_host->emitToast(m_host->trStr("toastAccountRemoved", "Account removed"), QStringLiteral("info"));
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

void AccountOnboardingController::setPrimaryAccount(const QString &accountId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_set_primary_account(
        eng,
        id.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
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

void AccountOnboardingController::setAccountDeliveryPolicy(
    const QString &accountId,
    bool includeInBadge,
    bool notifyOs,
    const QString &minNotifyUrgency
) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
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
        eng,
        payload.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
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

void AccountOnboardingController::resetAccountDeliveryPolicy(const QString &accountId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_reset_account_delivery_policy(
        eng,
        id.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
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

void AccountOnboardingController::refreshAccountMetadata(const QString &accountId) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
        return;
    }
    const QByteArray id = accountId.toUtf8();
    forgecue_engine_refresh_account_metadata(
        eng,
        id.constData(),
        nullptr,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            m_host->refreshSnapshotSync();
            if (ok) {
                m_host->emitToast(
                    m_host->trStr("toastAccountMetadataRefreshed", "Account metadata refreshed"),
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

QVariantMap AccountOnboardingController::accountWebUrls(const QString &accountId) const {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr || accountId.isEmpty()) {
        return {};
    }
    const QByteArray id = accountId.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_account_web_urls(eng, id.constData())
    );
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    return {};
}

} // namespace forgecue

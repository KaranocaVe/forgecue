#include "CoreBridge.h"

#include "platform/I18nHelper.h"

#include <QClipboard>
#include <QCoreApplication>
#include <QDateTime>
#include <QDesktopServices>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMap>
#include <QMetaObject>
#include <QSettings>
#include <QUrl>

#include <chrono>
#include <condition_variable>

namespace forgecue {

CoreBridge::CoreBridge(QObject *parent)
    : QObject(parent)
    , m_guard(std::make_shared<CallbackGuard>()) {
    m_guard->bridge = this;
    m_deviceFlowPollTimer.setSingleShot(true);
    connect(&m_deviceFlowPollTimer, &QTimer::timeout, this, &CoreBridge::pollDeviceFlowStep);

    m_relativeTimeTimer.setInterval(60 * 1000);
    m_relativeTimeTimer.setTimerType(Qt::VeryCoarseTimer);
    connect(&m_relativeTimeTimer, &QTimer::timeout, this, [this]() {
        m_notifications.refreshRelativeTimes();
        syncSelectedNotification();
        Q_EMIT lastSyncRelativeTimeChanged();
    });
}

CoreBridge::~CoreBridge() {
    m_relativeTimeTimer.stop();
    m_deviceFlowPollTimer.stop();
    ++m_deviceFlowGeneration;
    ++m_ghCliGeneration;

    if (m_deviceFlowCancel) {
        forgecue_cancel_token_cancel(m_deviceFlowCancel.get());
        m_deviceFlowCancel.reset();
    }
    if (m_refreshCancel) {
        forgecue_cancel_token_cancel(m_refreshCancel.get());
        m_refreshCancel.reset();
    }
    m_deviceFlowSession.reset();

    // Serialize callback invalidation with any in-flight worker-thread trampolines
    // before tearing down subscriptions, engine, or QApplication.
    if (m_guard) {
        std::lock_guard<std::mutex> lock(m_guard->mutex);
        m_guard->alive = false;
        m_guard->bridge = nullptr;
    }

    if (m_subscription != nullptr) {
        forgecue_subscription_unsubscribe(m_subscription);
        forgecue_subscription_free(m_subscription);
        m_subscription = nullptr;
    }

    if (m_engine != nullptr) {
        // Perform graceful engine shutdown with a bounded wait before freeing the engine handle.
        struct ShutdownWaiter {
            std::mutex mutex;
            std::condition_variable cv;
            bool done = false;

            static void callback(void *userData, int32_t, const char *, const char *) {
                std::unique_ptr<std::shared_ptr<ShutdownWaiter>> holder(
                    static_cast<std::shared_ptr<ShutdownWaiter> *>(userData)
                );
                if (holder && *holder) {
                    {
                        std::lock_guard<std::mutex> lk((*holder)->mutex);
                        (*holder)->done = true;
                    }
                    (*holder)->cv.notify_all();
                }
            }
        };
        auto waiter = std::make_shared<ShutdownWaiter>();
        auto *waiterPtr = new std::shared_ptr<ShutdownWaiter>(waiter);
        forgecue_engine_shutdown(
            m_engine,
            &ShutdownWaiter::callback,
            waiterPtr
        );

        {
            std::unique_lock<std::mutex> lk(waiter->mutex);
            waiter->cv.wait_for(lk, std::chrono::seconds(3), [&waiter]() {
                return waiter->done;
            });
        }

        forgecue_engine_free(m_engine);
        m_engine = nullptr;
    }
}

void CoreBridge::setI18nHelper(I18nHelper *i18n) {
    if (m_i18n == i18n) {
        return;
    }
    if (m_i18n) {
        disconnect(m_i18n, nullptr, this, nullptr);
    }
    m_i18n = i18n;
    m_notifications.setI18nHelper(i18n);
    if (m_i18n) {
        connect(m_i18n, &I18nHelper::languageChanged, this, [this]() {
            m_notifications.refreshRelativeTimes();
            syncSelectedNotification();
            Q_EMIT lastSyncRelativeTimeChanged();
            Q_EMIT snapshotUpdated();
        });
    }
}

QString CoreBridge::trStr(const char *key, const char *fallback) const {
    if (m_i18n) {
        return m_i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
    }
    return QString::fromUtf8(fallback);
}

QString CoreBridge::contractVersion() const {
    const char *ver = forgecue_cabi_contract_version();
    return ver != nullptr ? QString::fromUtf8(ver) : QString();
}

bool CoreBridge::isRunning() const {
    return m_engine != nullptr && forgecue_engine_is_running(m_engine) != 0;
}

bool CoreBridge::initialize(const QJsonObject &engineConfig) {
    if (m_engine != nullptr) {
        return true;
    }

    m_inMemoryStorage = engineConfig.value(QStringLiteral("inMemoryStorage")).toBool(false);
    if (!m_inMemoryStorage) {
        QSettings prefs(QStringLiteral("forgecue.org"), QStringLiteral("forgecue-kde"));
        m_compactDensity = prefs.value(QStringLiteral("ui/compactDensity"), false).toBool();
    } else {
        m_compactDensity = false;
    }

    const QByteArray cfgJson = engineConfig.isEmpty()
        ? QByteArrayLiteral("{}")
        : cabi::toCompactJson(engineConfig);

    char *rawErr = nullptr;
    m_engine = forgecue_engine_new(cfgJson.constData(), &rawErr);
    cabi::OwnedCString ownedErr(rawErr);

    if (m_engine == nullptr) {
        const auto parsed = cabi::ParsedError::fromJsonBytes(
            ownedErr ? QByteArray(ownedErr.get()) : QByteArray()
        );
        m_lastInitError = parsed.message;
        return false;
    }

    m_lastInitError.clear();
    m_refreshCancel.reset(forgecue_cancel_token_new());

    // Subscribe to state events and progress with refcounted guard freed strictly once in on_drop
    auto *subGuard = new std::shared_ptr<CallbackGuard>(m_guard);
    char *subErrRaw = nullptr;
    m_subscription = forgecue_engine_subscribe(
        m_engine,
        &CoreBridge::eventCallbackTrampoline,
        &CoreBridge::progressCallbackTrampoline,
        &CoreBridge::resyncCallbackTrampoline,
        &CoreBridge::subscriptionDropTrampoline,
        subGuard,
        &subErrRaw
    );
    cabi::OwnedCString ownedSubErr(subErrRaw);

    if (m_subscription == nullptr) {
        // Per header contract, on_drop is NOT invoked on subscribe failure
        delete subGuard;
        const auto parsed = cabi::ParsedError::fromJsonBytes(
            ownedSubErr ? QByteArray(ownedSubErr.get()) : QByteArray()
        );
        m_lastInitError = parsed.message;
        forgecue_engine_free(m_engine);
        m_engine = nullptr;
        return false;
    }

    loadProvidersSync();
    loadConfigSync();

    const auto initSnap = cabi::takeJsonResult(
        forgecue_subscription_initial_snapshot(m_subscription)
    );
    if (initSnap.ok) {
        const auto doc = initSnap.document();
        if (doc.isObject()) {
            applySnapshotJson(doc.object());
        }
    }

    m_relativeTimeTimer.start();

    Q_EMIT initializedChanged();
    Q_EMIT runningChanged();
    return true;
}

void CoreBridge::start() {
    if (m_engine == nullptr) {
        return;
    }
    if (!m_refreshCancel || forgecue_cancel_token_is_cancelled(m_refreshCancel.get()) != 0) {
        m_refreshCancel.reset(forgecue_cancel_token_new());
    }
    forgecue_engine_start(
        m_engine,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            Q_EMIT runningChanged();
            if (ok) {
                refreshSnapshotSync();
                Q_EMIT engineStarted();
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT toastRequested(parsed.message, QStringLiteral("error"));
            }
        })
    );
}

void CoreBridge::shutdown() {
    if (m_engine == nullptr) {
        return;
    }
    cancelGitHubDeviceFlow();
    if (m_refreshCancel) {
        forgecue_cancel_token_cancel(m_refreshCancel.get());
    }
    forgecue_engine_shutdown(
        m_engine,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool, const QByteArray &, const QByteArray &) {
            Q_EMIT runningChanged();
            Q_EMIT engineStopped();
        })
    );
}

void *CoreBridge::makeAsyncContext(AsyncHandler handler) {
    return new AsyncContext{m_guard, std::move(handler)};
}

void CoreBridge::asyncCallbackTrampoline(
    void *userData,
    int32_t ok,
    const char *dataJson,
    const char *errorJson
) {
    std::unique_ptr<AsyncContext> ctx(static_cast<AsyncContext *>(userData));
    if (!ctx || !ctx->guard) {
        return;
    }

    auto guard = ctx->guard;
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive) {
        return;
    }

    // Copy borrowed Rust strings immediately on the callback thread
    const QByteArray data = dataJson != nullptr ? QByteArray(dataJson) : QByteArray();
    const QByteArray err = errorJson != nullptr ? QByteArray(errorJson) : QByteArray();
    const bool success = (ok != 0);

    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }

    auto handler = std::move(ctx->handler);
    QMetaObject::invokeMethod(
        app,
        [guard, handler = std::move(handler), success, data, err]() mutable {
            bool isAlive = false;
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                isAlive = guard->alive && !guard->bridge.isNull();
            }
            if (isAlive && handler) {
                handler(success, data, err);
            }
        },
        Qt::QueuedConnection
    );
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

void CoreBridge::eventCallbackTrampoline(void *userData, const char *eventJson) {
    auto *guardHolder = static_cast<std::shared_ptr<CallbackGuard> *>(userData);
    if (guardHolder == nullptr || !(*guardHolder)) {
        return;
    }
    auto guard = *guardHolder;
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive) {
        return;
    }
    const QByteArray payload = eventJson != nullptr ? QByteArray(eventJson) : QByteArray();
    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }
    QMetaObject::invokeMethod(
        app,
        [guard, payload]() {
            CoreBridge *self = nullptr;
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                if (!guard->alive || !guard->bridge) {
                    return;
                }
                self = guard->bridge.data();
            }
            self->handleStateEventJson(payload);
        },
        Qt::QueuedConnection
    );
}

void CoreBridge::progressCallbackTrampoline(void *userData, const char *progressJson) {
    auto *guardHolder = static_cast<std::shared_ptr<CallbackGuard> *>(userData);
    if (guardHolder == nullptr || !(*guardHolder)) {
        return;
    }
    auto guard = *guardHolder;
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive) {
        return;
    }
    const QByteArray payload = progressJson != nullptr ? QByteArray(progressJson) : QByteArray();
    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }
    QMetaObject::invokeMethod(
        app,
        [guard, payload]() {
            CoreBridge *self = nullptr;
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                if (!guard->alive || !guard->bridge) {
                    return;
                }
                self = guard->bridge.data();
            }
            self->handleProgressJson(payload);
        },
        Qt::QueuedConnection
    );
}

void CoreBridge::resyncCallbackTrampoline(void *userData, uint64_t latestRevision) {
    auto *guardHolder = static_cast<std::shared_ptr<CallbackGuard> *>(userData);
    if (guardHolder == nullptr || !(*guardHolder)) {
        return;
    }
    auto guard = *guardHolder;
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive) {
        return;
    }
    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }
    QMetaObject::invokeMethod(
        app,
        [guard, rev = static_cast<quint64>(latestRevision)]() {
            CoreBridge *self = nullptr;
            {
                std::lock_guard<std::mutex> lk(guard->mutex);
                if (!guard->alive || !guard->bridge) {
                    return;
                }
                self = guard->bridge.data();
            }
            self->handleResync(rev);
        },
        Qt::QueuedConnection
    );
}

void CoreBridge::subscriptionDropTrampoline(void *userData) {
    delete static_cast<std::shared_ptr<CallbackGuard> *>(userData);
}

void CoreBridge::handleStateEventJson(const QByteArray &json) {
    const auto doc = QJsonDocument::fromJson(json);
    if (!doc.isObject()) {
        return;
    }
    const auto obj = doc.object();
    const QString type = obj.value(QStringLiteral("type")).toString();

    if (type == QStringLiteral("engineStarted") || type == QStringLiteral("engineStopped")) {
        Q_EMIT runningChanged();
        refreshSnapshotSync();
        return;
    }

    if (type == QStringLiteral("configChanged")) {
        loadConfigSync();
        refreshSnapshotSync();
        return;
    }

    if (type == QStringLiteral("newNotificationsArrived")) {
        const auto arr = obj.value(QStringLiteral("notifications")).toArray();
        QVariantList list;
        list.reserve(arr.size());
        for (const auto &v : arr) {
            list.append(v.toVariant());
        }
        if (!list.isEmpty()) {
            Q_EMIT newNotificationsArrived(list);
        }
        refreshSnapshotSync();
        return;
    }

    if (type == QStringLiteral("notificationsCleared")) {
        const auto arr = obj.value(QStringLiteral("compositeKeys")).toArray();
        QStringList keys;
        keys.reserve(arr.size());
        for (const auto &v : arr) {
            if (v.isString()) {
                keys.append(v.toString());
            }
        }
        if (!keys.isEmpty()) {
            Q_EMIT notificationsCleared(keys);
        }
        refreshSnapshotSync();
        return;
    }

    if (type == QStringLiteral("actionFailed")) {
        const auto failure = obj.value(QStringLiteral("failure")).toObject();
        const auto errObj = failure.value(QStringLiteral("error")).toObject();
        const QString msg = errObj.value(QStringLiteral("message")).toString();
        if (!msg.isEmpty()) {
            Q_EMIT toastRequested(msg, QStringLiteral("error"));
        }
        refreshSnapshotSync();
        return;
    }

    // StatusChanged, AccountsChanged, NotificationsUpdated
    refreshSnapshotSync();
}

void CoreBridge::handleProgressJson(const QByteArray &json) {
    const auto obj = QJsonDocument::fromJson(json).object();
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

void CoreBridge::handleResync(quint64) {
    loadConfigSync();
    refreshSnapshotSync();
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

void CoreBridge::loadConfigSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto cfgRes = cabi::takeJsonResult(forgecue_engine_get_config(m_engine));
    if (cfgRes.ok && cfgRes.document().isObject()) {
        m_config = cfgRes.document().object().toVariantMap();
        const auto ui = m_config.value(QStringLiteral("ui")).toMap();
        const QString cfgGroupBy = ui.value(QStringLiteral("groupBy")).toString();
        if (!cfgGroupBy.isEmpty() && cfgGroupBy != m_groupBy) {
            m_groupBy = cfgGroupBy;
            Q_EMIT queryChanged();
        }
    }
    const auto pathRes = cabi::takeJsonResult(forgecue_engine_config_path(m_engine));
    if (pathRes.ok) {
        const auto doc = pathRes.document();
        // JSON string value returned by serde_json
        if (doc.isNull() && !pathRes.data.isEmpty()) {
            const auto wrapped = QJsonDocument::fromJson(QByteArrayLiteral("[") + pathRes.data + QByteArrayLiteral("]"));
            if (wrapped.isArray() && !wrapped.array().isEmpty()) {
                m_configPath = wrapped.array().first().toString();
            }
        }
    }
    Q_EMIT configChanged();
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
            m_selectedNotification = updated;
            Q_EMIT selectionChanged();
            return;
        }
    }

    // Fall back to first item so desktop detail pane never stays orphaned
    const auto first = m_notifications.get(0);
    m_selectedCompositeKey = first.value(QStringLiteral("compositeKey")).toString();
    m_selectedNotification = first;
    Q_EMIT selectionChanged();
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

    if (m_engine != nullptr && !m_configReadOnly) {
        QVariantMap cfg = m_config;
        QVariantMap ui = cfg.value(QStringLiteral("ui")).toMap();
        if (ui.value(QStringLiteral("groupBy")).toString() != m_groupBy) {
            ui.insert(QStringLiteral("groupBy"), m_groupBy);
            cfg.insert(QStringLiteral("ui"), ui);
            if (updateConfig(cfg)) {
                return;
            }
        }
    }
    requeryNotifications();
}

void CoreBridge::setSortOrder(const QString &sortOrder) {
    if (m_sortOrder == sortOrder || sortOrder.isEmpty()) {
        return;
    }
    m_sortOrder = sortOrder;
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

void CoreBridge::setAccountBusy(bool busy) {
    if (m_accountBusy != busy) {
        m_accountBusy = busy;
        Q_EMIT accountBusyChanged();
    }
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

bool CoreBridge::updateConfig(const QVariantMap &configMap) {
    if (m_engine == nullptr) {
        return false;
    }
    const QByteArray json = cabi::toCompactJson(QJsonObject::fromVariantMap(configMap));
    const auto res = cabi::takeJsonResult(
        forgecue_engine_update_config(m_engine, json.constData())
    );
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    if (res.document().isObject()) {
        m_config = res.document().object().toVariantMap();
        const auto ui = m_config.value(QStringLiteral("ui")).toMap();
        const QString cfgGroupBy = ui.value(QStringLiteral("groupBy")).toString();
        if (!cfgGroupBy.isEmpty() && cfgGroupBy != m_groupBy) {
            m_groupBy = cfgGroupBy;
            Q_EMIT queryChanged();
        }
    }
    Q_EMIT configChanged();
    requeryNotifications();
    return true;
}

bool CoreBridge::reloadConfig() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reload_config(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    return true;
}

QVariantMap CoreBridge::checkConfigStrict() const {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("valid"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_config_check(m_engine));
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    out.insert(QStringLiteral("valid"), false);
    out.insert(QStringLiteral("error"), res.error.message);
    return out;
}

QVariantMap CoreBridge::validateSearchToken(const QString &rawToken) const {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const QByteArray token = rawToken.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_validate_search_token(m_engine, token.constData())
    );
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok) {
        const auto wrapped = QJsonDocument::fromJson(QByteArrayLiteral("[") + res.data + QByteArrayLiteral("]"));
        const QString canonical = wrapped.isArray() && !wrapped.array().isEmpty()
            ? wrapped.array().first().toString()
            : rawToken.trimmed();
        out.insert(QStringLiteral("canonical"), canonical);
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
    }
    return out;
}

QVariantMap CoreBridge::importGitifyConfig(const QString &filePath) {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const QByteArray path = filePath.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_import_gitify_config(m_engine, path.constData())
    );
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok) {
        QStringList warnings;
        const auto arr = res.document().array();
        for (const auto &v : arr) {
            warnings.append(v.toString());
        }
        out.insert(QStringLiteral("warnings"), warnings);
        loadConfigSync();
        refreshSnapshotSync();
        Q_EMIT toastRequested(trStr("toastImportedGitify", "Imported Gitify configuration"), QStringLiteral("info"));
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
    }
    return out;
}

bool CoreBridge::resetSettings() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reset_settings(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    Q_EMIT toastRequested(trStr("toastSettingsReset", "Settings reset to defaults"), QStringLiteral("info"));
    return true;
}

bool CoreBridge::resetConfigFile() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reset_config_file(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    Q_EMIT toastRequested(trStr("toastConfigFileReset", "Configuration file reset"), QStringLiteral("info"));
    return true;
}

void CoreBridge::fullReset() {
    if (m_engine == nullptr) {
        return;
    }
    forgecue_engine_full_reset(
        m_engine,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (ok) {
                clearFilters();
                loadConfigSync();
                refreshSnapshotSync();
                Q_EMIT toastRequested(trStr("toastFullResetDone", "ForgeCue reset completed"), QStringLiteral("info"));
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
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

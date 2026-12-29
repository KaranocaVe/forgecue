#include "CoreBridge.h"

#include "platform/I18nHelper.h"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMetaObject>
#include <QSettings>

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

} // namespace forgecue

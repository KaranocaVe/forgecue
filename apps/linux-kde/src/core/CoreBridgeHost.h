#pragma once

#include "CabiHelpers.h"

#include <QByteArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>

#include <functional>
#include <memory>
#include <mutex>

namespace forgecue {

class I18nHelper;

struct CallbackGuard {
    std::mutex mutex;
    QPointer<QObject> owner;
    bool alive = true;
};

class CoreBridgeHost {
public:
    using AsyncHandler = std::function<void(bool ok, const QByteArray &data, const QByteArray &error)>;

    virtual ~CoreBridgeHost() = default;

    virtual ForgeCueEngine *engine() const = 0;
    virtual I18nHelper *i18n() const = 0;
    virtual std::shared_ptr<CallbackGuard> callbackGuard() const = 0;
    virtual void *makeAsyncContext(AsyncHandler handler) = 0;
    virtual ForgeCueAsyncCallback asyncTrampoline() const = 0;

    virtual void applySnapshotJson(const QJsonObject &snap) = 0;
    virtual void refreshSnapshotSync() = 0;
    virtual void requeryNotifications() = 0;
    virtual void loadConfigSync() = 0;
    virtual void reloadFacetsSync() = 0;
    virtual void clearFilters() = 0;
    virtual void onAccountRemoved(const QString &accountId) = 0;
    virtual void setInFlightKeys(const QSet<QString> &keys) = 0;

    virtual void emitToast(const QString &message, const QString &level) = 0;
    virtual void copyToClipboard(const QString &text) const = 0;
    virtual QString trStr(const char *key, const char *fallback) const = 0;
    virtual QString localizeError(
        const QString &kind,
        const QString &fallback,
        bool ssoRequired = false
    ) const = 0;
};

} // namespace forgecue

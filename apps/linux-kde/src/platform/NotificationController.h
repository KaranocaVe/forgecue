#pragma once

#include <QHash>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QVariantList>

class KNotification;

namespace forgecue {

class CoreBridge;
class I18nHelper;

struct DeliveryPlanSummary {
    QString notificationId;
    int count = 0;
    QStringList compositeKeys;
};

struct DeliveryPlan {
    QStringList individualKeys;
    bool hasSummary = false;
    DeliveryPlanSummary summary;
    QStringList withdrawIds;
    QStringList nextActiveBatchKeys;
};

class NotificationController : public QObject {
    Q_OBJECT

public:
    explicit NotificationController(
        CoreBridge *bridge,
        I18nHelper *i18n = nullptr,
        QObject *parent = nullptr
    );

    void setEnabled(bool enabled) { m_enabled = enabled; }
    bool isEnabled() const { return m_enabled; }

    static DeliveryPlan planDelivery(
        const QVariantList &newItems,
        const QStringList &activeBatchKeys,
        const QStringList &removedKeys,
        bool hasRemainingUnread = true
    );

Q_SIGNALS:
    void focusWindowRequested();

private Q_SLOTS:
    void onNewNotifications(const QVariantList &notifications);
    void onNotificationsCleared(const QStringList &compositeKeys);
    void onSnapshotUpdated();

private:
    QString trStr(const char *key, const char *fallback) const;
    void applyWithdrawals(const QStringList &withdrawIds);
    void trackIndividual(const QString &compositeKey, KNotification *notif);
    void removeIndividual(const QString &compositeKey, KNotification *notif);
    void clearActiveBatch(KNotification *notif);

    QPointer<CoreBridge> m_bridge;
    QPointer<I18nHelper> m_i18n;
    QHash<QString, QPointer<KNotification>> m_activeNotifications;
    QPointer<KNotification> m_activeBatchNotification;
    QString m_activeBatchId;
    QStringList m_activeBatchKeys;
    bool m_enabled = true;
};

} // namespace forgecue

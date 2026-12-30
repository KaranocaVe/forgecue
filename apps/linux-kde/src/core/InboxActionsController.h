#pragma once

#include "CoreBridgeHost.h"

#include <QObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantList>
#include <QVariantMap>

namespace forgecue {

class InboxActionsController : public QObject {
    Q_OBJECT

    Q_PROPERTY(int inFlightRevision READ inFlightRevision NOTIFY inFlightChanged)

public:
    explicit InboxActionsController(CoreBridgeHost *host, QObject *parent = nullptr);
    ~InboxActionsController() override;

    void resetRefreshCancelToken();
    void cancelRefresh();

    int inFlightRevision() const { return m_inFlightRevision; }
    Q_INVOKABLE bool isInFlight(const QString &compositeKey) const;

    // Sync & platform hooks
    Q_INVOKABLE void refresh(bool force = false);
    Q_INVOKABLE void notifySystemSleep();
    Q_INVOKABLE void notifySystemWake();
    Q_INVOKABLE void notifyNetworkChange(bool online);
    Q_INVOKABLE void notifyWindowFocused();

    // Notification mutations
    Q_INVOKABLE void markAsRead(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markAsDone(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markBatchNotifications(const QVariantList &items, bool asDone);
    Q_INVOKABLE void markBatchAsRead(const QVariantList &items);
    Q_INVOKABLE void markBatchAsDone(const QVariantList &items);
    Q_INVOKABLE void resolveNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void unsubscribeNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void openNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void copyNotificationLink(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markRepository(const QString &accountId, const QString &repoFullName, bool asDone);
    Q_INVOKABLE void markAll(bool asDone);

    // Bridge 0.8.0 batch done classification helper
    Q_INVOKABLE QVariantMap classifyBatchDone(const QVariantList &items) const;

Q_SIGNALS:
    void inFlightChanged();
    void syncCompleted(bool ok, const QString &errorMessage);

private:
    enum class SingleMutationKind {
        MarkRead,
        MarkDone,
        Resolve,
    };

    void runSingleNotificationMutation(
        SingleMutationKind kind,
        const QString &accountId,
        const QString &notificationId
    );
    bool tryBeginInFlight(const QString &compositeKey);
    void endInFlightKeys(const QStringList &keys);
    QString localizeReportError(const QJsonObject &reportObj) const;

    CoreBridgeHost *m_host = nullptr;
    cabi::OwnedCancelToken m_refreshCancel;
    QSet<QString> m_inFlightKeys;
    int m_inFlightRevision = 0;
};

} // namespace forgecue

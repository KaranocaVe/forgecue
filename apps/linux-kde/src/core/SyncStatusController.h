#pragma once

#include "CoreBridgeHost.h"

#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QVariantMap>

namespace forgecue {

class SyncStatusController : public QObject {
    Q_OBJECT

    Q_PROPERTY(QString status READ status NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isOnline READ isOnline NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isPaused READ isPaused NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isRecovering READ isRecovering NOTIFY snapshotUpdated)
    Q_PROPERTY(bool syncInProgress READ syncInProgress NOTIFY syncProgressChanged)
    Q_PROPERTY(int syncCompletedAccounts READ syncCompletedAccounts NOTIFY syncProgressChanged)
    Q_PROPERTY(int syncTotalAccounts READ syncTotalAccounts NOTIFY syncProgressChanged)
    Q_PROPERTY(int totalCount READ totalCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int unreadCount READ unreadCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int badgeCount READ badgeCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int urgentUnreadCount READ urgentUnreadCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int failedAccountCount READ failedAccountCount NOTIFY snapshotUpdated)
    Q_PROPERTY(QString lastSyncAtIso READ lastSyncAtIso NOTIFY snapshotUpdated)
    Q_PROPERTY(QString lastSyncRelativeTime READ lastSyncRelativeTime NOTIFY lastSyncRelativeTimeChanged)
    Q_PROPERTY(QString globalError READ globalError NOTIFY snapshotUpdated)
    Q_PROPERTY(bool hasSsoError READ hasSsoError NOTIFY snapshotUpdated)
    Q_PROPERTY(QString actionFailureMessage READ actionFailureMessage NOTIFY snapshotUpdated)
    Q_PROPERTY(QVariantMap categoryCounts READ categoryCounts NOTIFY snapshotUpdated)

public:
    explicit SyncStatusController(CoreBridgeHost *host, QObject *parent = nullptr);

    QString status() const { return m_status; }
    bool isOnline() const { return m_isOnline; }
    bool isPaused() const { return m_isPaused; }
    bool isRecovering() const { return m_isRecovering; }
    bool syncInProgress() const { return m_syncInProgress; }
    int syncCompletedAccounts() const { return m_syncCompletedAccounts; }
    int syncTotalAccounts() const { return m_syncTotalAccounts; }
    int totalCount() const { return m_totalCount; }
    int unreadCount() const { return m_unreadCount; }
    int badgeCount() const { return m_badgeCount; }
    int urgentUnreadCount() const { return m_urgentUnreadCount; }
    int failedAccountCount() const { return m_failedAccountCount; }
    QString lastSyncAtIso() const { return m_lastSyncAtIso; }
    QString lastSyncRelativeTime() const;
    QString globalError() const { return m_globalError; }
    bool hasSsoError() const { return m_hasSsoError; }
    QString actionFailureMessage() const { return m_actionFailureMessage; }
    QVariantMap categoryCounts() const { return m_categoryCounts; }

    void applySnapshot(const QJsonObject &snap);
    void applyProgress(const QJsonObject &obj);
    void setCategoryCounts(QVariantMap counts, bool emitUpdate = false);
    void relocalize();
    void notifyRelativeTimeTick();

Q_SIGNALS:
    void snapshotUpdated();
    void syncProgressChanged();
    void lastSyncRelativeTimeChanged();

private:
    void refreshLocalizedErrors();

    CoreBridgeHost *m_host = nullptr;

    QString m_status = QStringLiteral("idle");
    bool m_isOnline = true;
    bool m_isPaused = false;
    bool m_isRecovering = false;
    bool m_syncInProgress = false;
    int m_syncCompletedAccounts = 0;
    int m_syncTotalAccounts = 0;
    int m_totalCount = 0;
    int m_unreadCount = 0;
    int m_badgeCount = 0;
    int m_urgentUnreadCount = 0;
    int m_failedAccountCount = 0;
    QString m_lastSyncAtIso;

    bool m_hasGlobalError = false;
    QString m_globalErrorKind;
    QString m_globalErrorRaw;
    bool m_globalErrorSso = false;
    QString m_globalError;

    bool m_hasSsoError = false;

    bool m_hasActionFailure = false;
    QString m_actionFailureKind;
    QString m_actionFailureRaw;
    bool m_actionFailureSso = false;
    QString m_actionFailureMessage;

    QVariantMap m_categoryCounts;
};

} // namespace forgecue

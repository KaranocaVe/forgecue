#pragma once

#include <QHash>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantList>

#include <vector>

class KNotification;

namespace forgecue {

class CoreBridge;
class I18nHelper;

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

Q_SIGNALS:
    void focusWindowRequested();

private Q_SLOTS:
    void onNewNotifications(const QVariantList &notifications);
    void onNotificationsCleared(const QStringList &compositeKeys);

private:
    struct BurstEntry {
        QPointer<KNotification> notif;
        QSet<QString> keys;
    };

    QString trStr(const char *key, const char *fallback) const;
    void trackIndividual(const QString &compositeKey, KNotification *notif);
    void removeIndividual(const QString &compositeKey, KNotification *notif);
    void removeBurst(KNotification *notif);

    QPointer<CoreBridge> m_bridge;
    QPointer<I18nHelper> m_i18n;
    QHash<QString, QPointer<KNotification>> m_activeNotifications;
    std::vector<BurstEntry> m_burstNotifications;
    bool m_enabled = true;
};

} // namespace forgecue

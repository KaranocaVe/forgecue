#include "NotificationController.h"

#include "core/CoreBridge.h"

#include <KNotification>

#include <QVariantMap>

namespace forgecue {

NotificationController::NotificationController(CoreBridge *bridge, QObject *parent)
    : QObject(parent)
    , m_bridge(bridge) {
    if (m_bridge) {
        connect(
            m_bridge,
            &CoreBridge::newNotificationsArrived,
            this,
            &NotificationController::onNewNotifications
        );
    }
}

void NotificationController::onNewNotifications(const QVariantList &notifications) {
    if (!m_enabled || !m_bridge || notifications.isEmpty()) {
        return;
    }

    const auto platformCfg = m_bridge->config().value(QStringLiteral("platform")).toMap();
    if (!platformCfg.value(QStringLiteral("showNotifications"), true).toBool()) {
        return;
    }

    // Coalesce burst batches cleanly to avoid spamming Plasma OSD
    constexpr int kMaxIndividual = 3;
    const int count = notifications.size();

    if (count > kMaxIndividual) {
        auto *notif = new KNotification(
            QStringLiteral("newNotification"),
            KNotification::CloseOnTimeout,
            this
        );
        notif->setComponentName(QStringLiteral("forgecue"));
        notif->setIconName(QStringLiteral("org.forgecue.kde"));
        notif->setTitle(QStringLiteral("ForgeCue"));
        notif->setText(QStringLiteral("%1 new notifications arrived").arg(count));
        notif->sendEvent();
        return;
    }

    for (const auto &v : notifications) {
        const auto item = v.toMap();
        const QString accountId = item.value(QStringLiteral("accountId")).toString();
        const QString notifId = item.value(QStringLiteral("id")).toString();
        const QString urgency = item.value(QStringLiteral("urgency")).toString();
        const QString repo = item.value(QStringLiteral("repoFullName")).toString();
        const QString title = item.value(QStringLiteral("title")).toString();
        const QString actor = item.value(QStringLiteral("actorLogin")).toString();

        const bool isUrgent = (urgency == QStringLiteral("urgent") || urgency == QStringLiteral("high"));
        const QString eventId = isUrgent
            ? QStringLiteral("urgentNotification")
            : QStringLiteral("newNotification");

        auto *notif = new KNotification(eventId, KNotification::CloseOnTimeout, this);
        notif->setComponentName(QStringLiteral("forgecue"));
        notif->setIconName(QStringLiteral("org.forgecue.kde"));
        notif->setTitle(repo.isEmpty() ? QStringLiteral("ForgeCue") : repo);
        notif->setText(actor.isEmpty() ? title : QStringLiteral("@%1: %2").arg(actor, title));

        if (!accountId.isEmpty() && !notifId.isEmpty()) {
            auto *openAct = notif->addDefaultAction(QStringLiteral("Open"));
            connect(openAct, &KNotificationAction::activated, this, [bridge = m_bridge, accountId, notifId]() {
                if (bridge) {
                    bridge->openNotification(accountId, notifId);
                }
            });

            auto *readAct = notif->addAction(QStringLiteral("Mark as Read"));
            connect(readAct, &KNotificationAction::activated, this, [bridge = m_bridge, accountId, notifId]() {
                if (bridge) {
                    bridge->markAsRead(accountId, notifId);
                }
            });
        }

        // Always use sendEvent() in KF6 (never deprecated send())
        notif->sendEvent();
    }
}

} // namespace forgecue

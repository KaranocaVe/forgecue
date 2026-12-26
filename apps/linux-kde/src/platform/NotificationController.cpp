#include "NotificationController.h"

#include "I18nHelper.h"
#include "core/CoreBridge.h"

#include <KNotification>

#include <QVariantMap>

#include <algorithm>

namespace forgecue {

NotificationController::NotificationController(
    CoreBridge *bridge,
    I18nHelper *i18n,
    QObject *parent
)
    : QObject(parent)
    , m_bridge(bridge)
    , m_i18n(i18n) {
    if (m_bridge) {
        connect(
            m_bridge,
            &CoreBridge::newNotificationsArrived,
            this,
            &NotificationController::onNewNotifications
        );
        connect(
            m_bridge,
            &CoreBridge::notificationsCleared,
            this,
            &NotificationController::onNotificationsCleared
        );
    }
}

QString NotificationController::trStr(const char *key, const char *fallback) const {
    if (m_i18n) {
        return m_i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
    }
    return QString::fromUtf8(fallback);
}

void NotificationController::trackIndividual(const QString &compositeKey, KNotification *notif) {
    if (compositeKey.isEmpty() || notif == nullptr) {
        return;
    }
    if (auto prev = m_activeNotifications.take(compositeKey); prev && prev != notif) {
        prev->close();
    }
    m_activeNotifications.insert(compositeKey, notif);
    connect(notif, &KNotification::closed, this, [this, compositeKey, notif]() {
        removeIndividual(compositeKey, notif);
    });
    connect(notif, &QObject::destroyed, this, [this, compositeKey, notif]() {
        removeIndividual(compositeKey, notif);
    });
}

void NotificationController::removeIndividual(const QString &compositeKey, KNotification *notif) {
    const auto it = m_activeNotifications.constFind(compositeKey);
    if (it != m_activeNotifications.constEnd() && it.value() == notif) {
        m_activeNotifications.erase(it);
    }
}

void NotificationController::removeBurst(KNotification *notif) {
    m_burstNotifications.erase(
        std::remove_if(
            m_burstNotifications.begin(),
            m_burstNotifications.end(),
            [notif](const BurstEntry &e) { return !e.notif || e.notif == notif; }
        ),
        m_burstNotifications.end()
    );
}

void NotificationController::onNewNotifications(const QVariantList &notifications) {
    if (!m_enabled || !m_bridge || notifications.isEmpty()) {
        return;
    }

    const auto platformCfg = m_bridge->config().value(QStringLiteral("platform")).toMap();
    if (!platformCfg.value(QStringLiteral("showNotifications"), true).toBool()) {
        return;
    }
    const bool playSound = platformCfg.value(QStringLiteral("playSound"), true).toBool();

    // Coalesce burst batches cleanly to avoid spamming Plasma OSD
    constexpr int kMaxIndividual = 3;
    const int count = notifications.size();

    if (count > kMaxIndividual) {
        bool hasUrgent = false;
        QSet<QString> burstKeys;
        for (const auto &v : notifications) {
            const auto item = v.toMap();
            const QString urgency = item.value(QStringLiteral("urgency")).toString();
            if (urgency == QStringLiteral("urgent") || urgency == QStringLiteral("high")) {
                hasUrgent = true;
            }
            QString key = item.value(QStringLiteral("compositeKey")).toString();
            if (key.isEmpty()) {
                const QString aid = item.value(QStringLiteral("accountId")).toString();
                const QString nid = item.value(QStringLiteral("id")).toString();
                if (!aid.isEmpty() && !nid.isEmpty()) {
                    key = aid + QStringLiteral(":") + nid;
                }
            }
            if (!key.isEmpty()) {
                burstKeys.insert(key);
            }
        }

        const QString eventId = hasUrgent
            ? (playSound ? QStringLiteral("urgentNotification") : QStringLiteral("urgentNotificationSilent"))
            : (playSound ? QStringLiteral("newNotification") : QStringLiteral("newNotificationSilent"));

        auto *notif = new KNotification(
            eventId,
            KNotification::CloseOnTimeout,
            this
        );
        notif->setComponentName(QStringLiteral("forgecue"));
        notif->setIconName(QStringLiteral("org.forgecue.kde"));
        notif->setTitle(trStr("appName", "ForgeCue"));
        const QString burstText = m_i18n
            ? m_i18n->trPlural(
                  QStringLiteral("%1 new notification arrived"),
                  QStringLiteral("%1 new notifications arrived"),
                  count
              )
            : QStringLiteral("%1 new notifications arrived").arg(count);
        notif->setText(burstText.toHtmlEscaped());

        auto *showAct = notif->addDefaultAction(trStr("showForgeCue", "Show ForgeCue"));
        connect(showAct, &KNotificationAction::activated, this, [this]() {
            Q_EMIT focusWindowRequested();
        });

        if (!burstKeys.isEmpty()) {
            m_burstNotifications.push_back(BurstEntry{notif, std::move(burstKeys)});
            connect(notif, &KNotification::closed, this, [this, notif]() {
                removeBurst(notif);
            });
            connect(notif, &QObject::destroyed, this, [this, notif]() {
                removeBurst(notif);
            });
        }

        notif->sendEvent();
        return;
    }

    for (const auto &v : notifications) {
        const auto item = v.toMap();
        const QString accountId = item.value(QStringLiteral("accountId")).toString();
        const QString notifId = item.value(QStringLiteral("id")).toString();
        QString compositeKey = item.value(QStringLiteral("compositeKey")).toString();
        if (compositeKey.isEmpty() && !accountId.isEmpty() && !notifId.isEmpty()) {
            compositeKey = accountId + QStringLiteral(":") + notifId;
        }
        const QString urgency = item.value(QStringLiteral("urgency")).toString();
        const QString repo = item.value(QStringLiteral("repoFullName")).toString();
        const QString title = item.value(QStringLiteral("title")).toString();
        const QString actor = item.value(QStringLiteral("actorLogin")).toString();

        const bool isUrgent = (urgency == QStringLiteral("urgent") || urgency == QStringLiteral("high"));
        const QString eventId = isUrgent
            ? (playSound ? QStringLiteral("urgentNotification") : QStringLiteral("urgentNotificationSilent"))
            : (playSound ? QStringLiteral("newNotification") : QStringLiteral("newNotificationSilent"));

        auto *notif = new KNotification(eventId, KNotification::CloseOnTimeout, this);
        notif->setComponentName(QStringLiteral("forgecue"));
        notif->setIconName(QStringLiteral("org.forgecue.kde"));
        notif->setTitle(repo.isEmpty() ? trStr("appName", "ForgeCue") : repo);

        // Escape untrusted text because KNotification::setText() renders HTML/RichText markup on Plasma.
        const QString safeActor = actor.toHtmlEscaped();
        const QString safeRepo = repo.toHtmlEscaped();
        const QString safeTitle = title.isEmpty() ? safeRepo : title.toHtmlEscaped();
        notif->setText(safeActor.isEmpty()
            ? safeTitle
            : QStringLiteral("@%1: %2").arg(safeActor, safeTitle));

        if (!accountId.isEmpty() && !notifId.isEmpty()) {
            auto *openAct = notif->addDefaultAction(trStr("openInBrowser", "Open"));
            connect(openAct, &KNotificationAction::activated, this, [bridge = m_bridge, accountId, notifId]() {
                if (bridge) {
                    bridge->openNotification(accountId, notifId);
                }
            });

            auto *readAct = notif->addAction(trStr("markRead", "Mark Read"));
            connect(readAct, &KNotificationAction::activated, this, [bridge = m_bridge, accountId, notifId]() {
                if (bridge) {
                    bridge->markAsRead(accountId, notifId);
                }
            });
        }

        trackIndividual(compositeKey, notif);

        // Always use sendEvent() in KF6 (never deprecated send())
        notif->sendEvent();
    }
}

void NotificationController::onNotificationsCleared(const QStringList &compositeKeys) {
    for (const QString &key : compositeKeys) {
        const auto it = m_activeNotifications.find(key);
        if (it != m_activeNotifications.end()) {
            QPointer<KNotification> notif = it.value();
            m_activeNotifications.erase(it);
            if (notif) {
                notif->close();
            }
        }
    }

    if (m_burstNotifications.empty()) {
        return;
    }

    QList<QPointer<KNotification>> burstsToClose;
    for (auto &entry : m_burstNotifications) {
        for (const QString &key : compositeKeys) {
            entry.keys.remove(key);
        }
        if (entry.keys.isEmpty() && entry.notif) {
            burstsToClose.append(entry.notif);
        }
    }
    m_burstNotifications.erase(
        std::remove_if(
            m_burstNotifications.begin(),
            m_burstNotifications.end(),
            [](const BurstEntry &e) { return !e.notif || e.keys.isEmpty(); }
        ),
        m_burstNotifications.end()
    );
    for (const auto &notif : burstsToClose) {
        if (notif) {
            notif->close();
        }
    }
}

} // namespace forgecue

#include "NotificationController.h"

#include "I18nHelper.h"
#include "core/CabiHelpers.h"
#include "core/CoreBridge.h"

#include <KNotification>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QVariantMap>

namespace forgecue {

namespace {

QStringList toStringList(const QJsonArray &arr) {
    QStringList out;
    out.reserve(arr.size());
    for (const auto &v : arr) {
        if (v.isString()) {
            out.append(v.toString());
        }
    }
    return out;
}

QString itemCompositeKey(const QVariantMap &item) {
    QString key = item.value(QStringLiteral("compositeKey")).toString();
    if (key.isEmpty()) {
        const QString aid = item.value(QStringLiteral("accountId")).toString();
        const QString nid = item.value(QStringLiteral("id")).toString();
        if (!aid.isEmpty() && !nid.isEmpty()) {
            key = aid + QStringLiteral(":") + nid;
        }
    }
    return key;
}

} // namespace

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
        connect(
            m_bridge,
            &CoreBridge::snapshotUpdated,
            this,
            &NotificationController::onSnapshotUpdated
        );
    }
}

DeliveryPlan NotificationController::planDelivery(
    const QVariantList &newItems,
    const QStringList &activeBatchKeys,
    const QStringList &removedKeys,
    bool hasRemainingUnread
) {
    QJsonArray itemsArr;
    for (const QVariant &v : newItems) {
        const QVariantMap item = v.toMap();
        const QString accountId = item.value(QStringLiteral("accountId")).toString();
        const QString notificationId = item.contains(QStringLiteral("notificationId"))
            ? item.value(QStringLiteral("notificationId")).toString()
            : item.value(QStringLiteral("id")).toString();
        if (!accountId.isEmpty() && !notificationId.isEmpty()) {
            itemsArr.append(QJsonObject{
                {QStringLiteral("accountId"), accountId},
                {QStringLiteral("notificationId"), notificationId},
            });
        }
    }

    const QJsonObject req{
        {QStringLiteral("newItems"), itemsArr},
        {QStringLiteral("activeBatchKeys"), QJsonArray::fromStringList(activeBatchKeys)},
        {QStringLiteral("removedKeys"), QJsonArray::fromStringList(removedKeys)},
        {QStringLiteral("hasRemainingUnread"), hasRemainingUnread},
    };
    const QByteArray payload = cabi::toCompactJson(req);
    const auto res = cabi::takeJsonResult(
        forgecue_plan_notification_delivery(payload.constData())
    );

    DeliveryPlan plan;
    if (!res.ok || !res.document().isObject()) {
        return plan;
    }

    const auto obj = res.document().object();
    plan.individualKeys = toStringList(obj.value(QStringLiteral("individualKeys")).toArray());
    plan.withdrawIds = toStringList(obj.value(QStringLiteral("withdrawIds")).toArray());
    plan.nextActiveBatchKeys = toStringList(obj.value(QStringLiteral("nextActiveBatchKeys")).toArray());

    const auto summaryVal = obj.value(QStringLiteral("summary"));
    if (summaryVal.isObject()) {
        const auto sObj = summaryVal.toObject();
        plan.hasSummary = true;
        plan.summary.notificationId = sObj.value(QStringLiteral("notificationId")).toString();
        plan.summary.count = sObj.value(QStringLiteral("count")).toInt(0);
        plan.summary.compositeKeys = toStringList(sObj.value(QStringLiteral("compositeKeys")).toArray());
    }

    return plan;
}

QString NotificationController::trStr(const char *key, const char *fallback) const {
    if (m_i18n) {
        return m_i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
    }
    return QString::fromUtf8(fallback);
}

void NotificationController::applyWithdrawals(const QStringList &withdrawIds) {
    for (const QString &id : withdrawIds) {
        if ((!m_activeBatchId.isEmpty() && id == m_activeBatchId)
            || id == QStringLiteral("forgecue-batch")) {
            QPointer<KNotification> batch = m_activeBatchNotification;
            m_activeBatchNotification.clear();
            m_activeBatchId.clear();
            if (batch) {
                batch->close();
            }
            continue;
        }
        const auto it = m_activeNotifications.find(id);
        if (it != m_activeNotifications.end()) {
            QPointer<KNotification> notif = it.value();
            m_activeNotifications.erase(it);
            if (notif) {
                notif->close();
            }
        }
    }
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

void NotificationController::clearActiveBatch(KNotification *notif) {
    if (m_activeBatchNotification == notif) {
        m_activeBatchNotification.clear();
        m_activeBatchId.clear();
        m_activeBatchKeys.clear();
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
    const bool playSound = platformCfg.value(QStringLiteral("playSound"), true).toBool();

    QHash<QString, QVariantMap> itemsByKey;
    itemsByKey.reserve(notifications.size());
    for (const QVariant &v : notifications) {
        const QVariantMap item = v.toMap();
        const QString key = itemCompositeKey(item);
        if (!key.isEmpty() && !itemsByKey.contains(key)) {
            itemsByKey.insert(key, item);
        }
    }

    const bool hasRemainingUnread = m_bridge->unreadCount() > 0 || !itemsByKey.isEmpty();
    const DeliveryPlan plan = planDelivery(notifications, m_activeBatchKeys, {}, hasRemainingUnread);
    applyWithdrawals(plan.withdrawIds);
    m_activeBatchKeys = plan.nextActiveBatchKeys;

    if (plan.hasSummary && plan.summary.count > 0) {
        bool hasUrgent = false;
        for (const QString &key : plan.summary.compositeKeys) {
            const auto it = itemsByKey.constFind(key);
            if (it != itemsByKey.constEnd()) {
                const QString urgency = it->value(QStringLiteral("urgency")).toString();
                if (urgency == QStringLiteral("urgent") || urgency == QStringLiteral("high")) {
                    hasUrgent = true;
                    break;
                }
            }
        }

        if (m_activeBatchNotification) {
            QPointer<KNotification> prev = m_activeBatchNotification;
            m_activeBatchNotification.clear();
            prev->close();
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
                  plan.summary.count
              )
            : QStringLiteral("%1 new notifications arrived").arg(plan.summary.count);
        notif->setText(burstText.toHtmlEscaped());

        auto *showAct = notif->addDefaultAction(trStr("showForgeCue", "Show ForgeCue"));
        connect(showAct, &KNotificationAction::activated, this, [this]() {
            Q_EMIT focusWindowRequested();
        });

        m_activeBatchNotification = notif;
        m_activeBatchId = plan.summary.notificationId;
        connect(notif, &KNotification::closed, this, [this, notif]() {
            clearActiveBatch(notif);
        });
        connect(notif, &QObject::destroyed, this, [this, notif]() {
            clearActiveBatch(notif);
        });

        notif->sendEvent();
        return;
    }

    for (const QString &key : plan.individualKeys) {
        const auto it = itemsByKey.constFind(key);
        if (it == itemsByKey.constEnd()) {
            continue;
        }
        const QVariantMap &item = it.value();
        const QString accountId = item.value(QStringLiteral("accountId")).toString();
        const QString notifId = item.value(QStringLiteral("id")).toString();
        const QString urgency = item.value(QStringLiteral("urgency")).toString();
        QString container = item.value(QStringLiteral("displayContainerName")).toString();
        if (container.isEmpty()) {
            container = item.value(QStringLiteral("repoFullName")).toString();
        }
        const QString title = item.value(QStringLiteral("title")).toString();
        const QString actorLabel = item.value(QStringLiteral("displayActorLabel")).toString();

        const bool isUrgent = (urgency == QStringLiteral("urgent") || urgency == QStringLiteral("high"));
        const QString eventId = isUrgent
            ? (playSound ? QStringLiteral("urgentNotification") : QStringLiteral("urgentNotificationSilent"))
            : (playSound ? QStringLiteral("newNotification") : QStringLiteral("newNotificationSilent"));

        auto *notif = new KNotification(eventId, KNotification::CloseOnTimeout, this);
        notif->setComponentName(QStringLiteral("forgecue"));
        notif->setIconName(QStringLiteral("org.forgecue.kde"));
        notif->setTitle(container.isEmpty() ? trStr("appName", "ForgeCue") : container);

        // Escape untrusted text because KNotification::setText() renders HTML/RichText markup on Plasma.
        const QString safeActor = actorLabel.toHtmlEscaped();
        const QString safeContainer = container.toHtmlEscaped();
        const QString safeTitle = title.isEmpty() ? safeContainer : title.toHtmlEscaped();
        notif->setText(safeActor.isEmpty()
            ? safeTitle
            : QStringLiteral("%1: %2").arg(safeActor, safeTitle));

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

        trackIndividual(key, notif);

        // Always use sendEvent() in KF6 (never deprecated send())
        notif->sendEvent();
    }
}

void NotificationController::onNotificationsCleared(const QStringList &compositeKeys) {
    if (compositeKeys.isEmpty()) {
        return;
    }
    const bool hasRemainingUnread = m_bridge ? (m_bridge->unreadCount() > 0) : false;
    const DeliveryPlan plan = planDelivery({}, m_activeBatchKeys, compositeKeys, hasRemainingUnread);
    m_activeBatchKeys = plan.nextActiveBatchKeys;
    applyWithdrawals(plan.withdrawIds);
}

void NotificationController::onSnapshotUpdated() {
    if (!m_bridge || m_bridge->unreadCount() > 0) {
        return;
    }
    if (m_activeBatchKeys.isEmpty() && !m_activeBatchNotification) {
        return;
    }
    const DeliveryPlan plan = planDelivery({}, m_activeBatchKeys, {}, false);
    m_activeBatchKeys = plan.nextActiveBatchKeys;
    applyWithdrawals(plan.withdrawIds);
}

} // namespace forgecue

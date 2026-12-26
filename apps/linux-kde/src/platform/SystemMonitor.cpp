#include "SystemMonitor.h"

#include "core/CoreBridge.h"

#include <QDBusConnection>

namespace forgecue {

SystemMonitor::SystemMonitor(CoreBridge *bridge, QObject *parent)
    : QObject(parent)
    , m_bridge(bridge) {
    // 1. Network reachability via QNetworkInformation
    if (QNetworkInformation::loadDefaultBackend()) {
        if (auto *netInfo = QNetworkInformation::instance()) {
            connect(
                netInfo,
                &QNetworkInformation::reachabilityChanged,
                this,
                &SystemMonitor::onReachabilityChanged
            );
            onReachabilityChanged(netInfo->reachability());
        }
    }

    // 2. Sleep/Wake via systemd-logind D-Bus signal (Qt 6 requires SLOT(...) + "b" signature)
    QDBusConnection::systemBus().connect(
        QStringLiteral("org.freedesktop.login1"),
        QStringLiteral("/org/freedesktop/login1"),
        QStringLiteral("org.freedesktop.login1.Manager"),
        QStringLiteral("PrepareForSleep"),
        QStringLiteral("b"),
        this,
        SLOT(onPrepareForSleep(bool))
    );
}

void SystemMonitor::onPrepareForSleep(bool goingToSleep) {
    if (!m_bridge) {
        return;
    }
    if (goingToSleep) {
        m_bridge->notifySystemSleep();
    } else {
        m_bridge->notifySystemWake();
    }
}

void SystemMonitor::onReachabilityChanged(QNetworkInformation::Reachability reachability) {
    if (!m_bridge) {
        return;
    }
    if (reachability == QNetworkInformation::Reachability::Disconnected) {
        m_bridge->notifyNetworkChange(false);
    } else if (reachability == QNetworkInformation::Reachability::Online
               || reachability == QNetworkInformation::Reachability::Site
               || reachability == QNetworkInformation::Reachability::Local) {
        m_bridge->notifyNetworkChange(true);
    }
}

} // namespace forgecue

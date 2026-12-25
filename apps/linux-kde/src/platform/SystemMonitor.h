#pragma once

#include <QNetworkInformation>
#include <QObject>
#include <QPointer>

namespace forgecue {

class CoreBridge;

class SystemMonitor : public QObject {
    Q_OBJECT

public:
    explicit SystemMonitor(CoreBridge *bridge, QObject *parent = nullptr);

private Q_SLOTS:
    void onPrepareForSleep(bool goingToSleep);
    void onReachabilityChanged(QNetworkInformation::Reachability reachability);

private:
    QPointer<CoreBridge> m_bridge;
};

} // namespace forgecue

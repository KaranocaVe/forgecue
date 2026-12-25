#pragma once

#include <QObject>
#include <QPointer>
#include <QVariantList>

namespace forgecue {

class CoreBridge;

class NotificationController : public QObject {
    Q_OBJECT

public:
    explicit NotificationController(CoreBridge *bridge, QObject *parent = nullptr);

    void setEnabled(bool enabled) { m_enabled = enabled; }
    bool isEnabled() const { return m_enabled; }

private Q_SLOTS:
    void onNewNotifications(const QVariantList &notifications);

private:
    QPointer<CoreBridge> m_bridge;
    bool m_enabled = true;
};

} // namespace forgecue

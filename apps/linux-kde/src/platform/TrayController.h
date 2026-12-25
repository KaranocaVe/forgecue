#pragma once

#include <QObject>
#include <QPointer>

class KStatusNotifierItem;
class QMenu;
class QWindow;

namespace forgecue {

class CoreBridge;

class TrayController : public QObject {
    Q_OBJECT

public:
    explicit TrayController(CoreBridge *bridge, QObject *parent = nullptr);
    ~TrayController() override;

    void attachWindow(QWindow *window);
    void updateState();

Q_SIGNALS:
    void showWindowRequested();
    void settingsRequested();
    void quitRequested();

private:
    QPointer<CoreBridge> m_bridge;
    QPointer<QWindow> m_window;
    KStatusNotifierItem *m_sni = nullptr;
    QMenu *m_menu = nullptr;
};

} // namespace forgecue

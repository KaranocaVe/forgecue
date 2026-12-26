#pragma once

#include <QObject>
#include <QPointer>

class KStatusNotifierItem;
class QAction;
class QMenu;
class QWindow;

namespace forgecue {

class CoreBridge;
class I18nHelper;

class TrayController : public QObject {
    Q_OBJECT

public:
    explicit TrayController(CoreBridge *bridge, I18nHelper *i18n = nullptr, QObject *parent = nullptr);
    ~TrayController() override;

    void attachWindow(QWindow *window);
    void updateState();
    void updateTexts();

Q_SIGNALS:
    void showWindowRequested();
    void settingsRequested();
    void quitRequested();

private:
    QString trStr(const char *key, const char *fallback) const;

    QPointer<CoreBridge> m_bridge;
    QPointer<I18nHelper> m_i18n;
    QPointer<QWindow> m_window;
    KStatusNotifierItem *m_sni = nullptr;
    QMenu *m_menu = nullptr;
    QAction *m_showAction = nullptr;
    QAction *m_refreshAction = nullptr;
    QAction *m_markAllReadAction = nullptr;
    QAction *m_settingsAction = nullptr;
    QAction *m_quitAction = nullptr;
};

} // namespace forgecue

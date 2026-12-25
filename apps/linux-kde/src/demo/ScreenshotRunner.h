#pragma once

#include "DemoMockServer.h"

#include <QObject>
#include <QPointer>
#include <QString>

#include <functional>

class QQuickWindow;

namespace forgecue {

class CoreBridge;
class ThemeController;

class ScreenshotRunner : public QObject {
    Q_OBJECT

public:
    ScreenshotRunner(
        CoreBridge *bridge,
        ThemeController *theme,
        QQuickWindow *window,
        const QString &outputDir,
        DemoMockServer *externalServer = nullptr,
        QObject *parent = nullptr
    );

    void start();

private:
    void enrollNextAccount();
    void runSync();
    void startCaptureSequence();
    void waitFramesThen(QQuickWindow *win, int frameCount, int settleMs, std::function<void()> next);
    bool saveWindowPng(QQuickWindow *win, const QString &fileName);
    QQuickWindow *findOpenSecondaryWindow() const;
    void finish(int exitCode);

    QPointer<CoreBridge> m_bridge;
    QPointer<ThemeController> m_theme;
    QPointer<QQuickWindow> m_window;
    QString m_outputDir;
    DemoMockServer m_ownedServer;
    QPointer<DemoMockServer> m_activeServer;
    int m_enrollStep = 0;
    bool m_failed = false;
};

} // namespace forgecue

#pragma once

#include "DemoMockServer.h"

#include <QObject>
#include <QPointer>
#include <QString>
#include <QVariantMap>

#include <cstddef>
#include <functional>
#include <vector>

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
    using StepFn = std::function<void(std::function<void()>)>;

    void enrollNextAccount();
    void runSync();
    void startCaptureSequence();
    void enqueueMainCapture(const QString &fileName, std::function<void()> setup, int settleMs = 250);
    void enqueueSettingsCapture(
        const QString &moduleId,
        const QString &fileName,
        std::function<void()> setup,
        std::function<void()> teardown = {}
    );
    void runNextStep();
    QString findNotificationKey(const QString &forge, const QString &identifier = {}) const;
    void setDemoLanguage(const QString &lang);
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
    QVariantMap m_savedConfig;
    std::vector<StepFn> m_steps;
    std::size_t m_stepIndex = 0;
    int m_enrollStep = 0;
    bool m_failed = false;
};

} // namespace forgecue

#include "core/CoreBridge.h"
#if defined(FORGECUE_ENABLE_DEMO_HARNESS) && FORGECUE_ENABLE_DEMO_HARNESS
#include "demo/DemoMockServer.h"
#include "demo/ScreenshotRunner.h"
#endif
#include "platform/I18nHelper.h"
#include "platform/NotificationController.h"
#include "platform/SystemMonitor.h"
#include "platform/ThemeController.h"
#include "platform/TrayController.h"
#include "platform/UpdateController.h"

#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
#include "Velopack.hpp"
#endif

#include <KAboutData>
#include <KIconTheme>
#include <KLocalizedContext>
#include <KLocalizedString>

#include <QApplication>
#include <QCommandLineOption>
#include <QCommandLineParser>
#include <QIcon>
#include <QJsonObject>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickStyle>
#include <QQuickWindow>
#ifndef QT_NO_SESSIONMANAGER
#include <QSessionManager>
#endif
#include <QWindow>

#include <cstdio>
#include <memory>
#include <string_view>

#ifndef FORGECUE_KDE_VERSION
#define FORGECUE_KDE_VERSION "0.6.5" // x-release-please-version
#endif

#ifndef FORGECUE_ENABLE_DEMO_HARNESS
#define FORGECUE_ENABLE_DEMO_HARNESS 0
#endif

namespace forgecue {

class AppAboutProvider : public QObject {
    Q_OBJECT
    Q_PROPERTY(KAboutData aboutData READ aboutData NOTIFY aboutDataChanged)

public:
    explicit AppAboutProvider(QString appVersion, QObject *parent = nullptr)
        : QObject(parent)
        , m_appVersion(std::move(appVersion)) {
        refresh();
    }

    KAboutData aboutData() const { return m_aboutData; }

    void refresh() {
        KAboutData data(
            QStringLiteral("forgecue-kde"),
            i18n("ForgeCue"),
            m_appVersion,
            i18n("Unified native developer notification hub for KDE Plasma"),
            KAboutLicense::MIT,
            i18n("© 2026 ForgeCue Contributors (upstream Gitify attribution)"),
            i18n("Monitors Git forges, issue trackers, observability alerts, push relays, and feeds."),
            QStringLiteral("https://github.com/KaranocaVe/forgecue")
        );
        data.setBugAddress(QByteArrayLiteral("https://github.com/KaranocaVe/forgecue/issues"));
        data.setOrganizationDomain(QByteArrayLiteral("forgecue.org"));
        data.setDesktopFileName(QStringLiteral("org.forgecue.kde"));
        m_aboutData = std::move(data);
        KAboutData::setApplicationData(m_aboutData);
        Q_EMIT aboutDataChanged();
    }

Q_SIGNALS:
    void aboutDataChanged();

private:
    QString m_appVersion;
    KAboutData m_aboutData;
};

} // namespace forgecue

#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK && FORGECUE_ENABLE_DEMO_HARNESS
namespace {

bool hasScreenshotDemoArg(int argc, char *argv[]) {
    for (int i = 1; i < argc; ++i) {
        if (argv[i] == nullptr) {
            continue;
        }
        const std::string_view arg(argv[i]);
        if (arg == "--screenshot-demo" || arg.starts_with("--screenshot-demo=")) {
            return true;
        }
    }
    return false;
}

} // namespace
#endif

int main(int argc, char *argv[]) {
#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
#if FORGECUE_ENABLE_DEMO_HARNESS
    if (!hasScreenshotDemoArg(argc, argv)) {
        Velopack::VelopackApp::Build().Run();
    }
#else
    Velopack::VelopackApp::Build().Run();
#endif
#endif

    // CRITICAL KF6 startup order: initialize KDE icon theme BEFORE constructing QApplication
    KIconTheme::initTheme();

    // Must be QApplication (not QGuiApplication) so Breeze QStyle & QMenu render natively
    QApplication app(argc, argv);

    KLocalizedString::setApplicationDomain(QByteArrayLiteral("forgecue-kde"));
    forgecue::I18nHelper::registerDomainLocaleDirs();

    QApplication::setStyle(QStringLiteral("breeze"));
    if (qEnvironmentVariableIsEmpty("QT_QUICK_CONTROLS_STYLE")) {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));
    }

    const QString appVersion = QStringLiteral(FORGECUE_KDE_VERSION);

    forgecue::AppAboutProvider aboutProvider(appVersion);
    KAboutData aboutData = aboutProvider.aboutData();

    QApplication::setApplicationName(QStringLiteral("forgecue-kde"));
    QApplication::setApplicationDisplayName(QStringLiteral("ForgeCue"));
    QApplication::setApplicationVersion(appVersion);
    QApplication::setOrganizationDomain(QStringLiteral("forgecue.org"));
    QApplication::setDesktopFileName(QStringLiteral("org.forgecue.kde"));
    QApplication::setWindowIcon(QIcon::fromTheme(
        QStringLiteral("org.forgecue.kde"),
        QIcon(QStringLiteral(":/qt/qml/io/forgecue/kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg"))
    ));

    QCommandLineParser parser;
    aboutData.setupCommandLine(&parser);
#if FORGECUE_ENABLE_DEMO_HARNESS
    QCommandLineOption screenshotOption(
        QStringLiteral("screenshot-demo"),
        QStringLiteral("Run real-engine demo server and capture Breeze QA screenshots to <dir>."),
        QStringLiteral("dir")
    );
    parser.addOption(screenshotOption);
#endif
    QCommandLineOption inMemoryOption(
        QStringLiteral("in-memory"),
        QStringLiteral("Use ephemeral in-memory storage and credentials.")
    );
    parser.addOption(inMemoryOption);
    parser.process(app);
    aboutData.processCommandLine(&parser);

#if FORGECUE_ENABLE_DEMO_HARNESS
    const bool demoHarnessEnabled = true;
    const bool screenshotDemo = parser.isSet(screenshotOption);
#else
    const bool demoHarnessEnabled = false;
    const bool screenshotDemo = false;
#endif
    const bool inMemory = screenshotDemo || parser.isSet(inMemoryOption);
    const bool trayActive = !screenshotDemo;

    // Keep running in the Plasma system tray when the main window is closed (except in --screenshot-demo)
    QApplication::setQuitOnLastWindowClosed(!trayActive);

#if FORGECUE_ENABLE_DEMO_HARNESS
    std::unique_ptr<forgecue::DemoMockServer> demoMockServer;
#endif
    QJsonObject engineCfg;
    engineCfg.insert(QStringLiteral("inMemoryStorage"), inMemory);
    engineCfg.insert(QStringLiteral("inMemoryCredentials"), inMemory);
    engineCfg.insert(QStringLiteral("enableBackgroundScheduler"), !screenshotDemo);

#if FORGECUE_ENABLE_DEMO_HARNESS
    if (screenshotDemo) {
        demoMockServer = std::make_unique<forgecue::DemoMockServer>();
        if (!demoMockServer->start()) {
            std::fprintf(stderr, "Failed to start DemoMockServer for screenshot demo\n");
            return 1;
        }
        engineCfg.insert(
            QStringLiteral("githubApiBaseOverride"),
            QStringLiteral("%1/").arg(demoMockServer->baseUrl())
        );
    }
#endif

    forgecue::I18nHelper i18nHelper;
    forgecue::CoreBridge bridge;
    bridge.setI18nHelper(&i18nHelper);

    if (!bridge.initialize(engineCfg)) {
        std::fprintf(stderr, "Failed to initialize ForgeCue core engine: %s\n",
                     qPrintable(bridge.lastInitError()));
        return 1;
    }

    forgecue::ThemeController themeController;

    // Keep KAboutData live-synchronized on every language change (including programmatic demo switches)
    QObject::connect(&i18nHelper, &forgecue::I18nHelper::languageChanged, &aboutProvider, [&aboutProvider]() {
        aboutProvider.refresh();
    });
    aboutProvider.refresh();

    // Apply persisted theme & language preferences from core config without redundant re-application
    auto syncAppearanceFromConfig = [&]() {
        const auto ui = bridge.config().value(QStringLiteral("ui")).toMap();
        const QString rawTheme = ui.value(QStringLiteral("theme"), QStringLiteral("SYSTEM")).toString().trimmed().toUpper();
        const QString desiredTheme = rawTheme.isEmpty() ? QStringLiteral("SYSTEM") : rawTheme;
        if (!screenshotDemo && desiredTheme != themeController.currentTheme()) {
            themeController.applyTheme(desiredTheme);
        }
        i18nHelper.setLanguage(ui.value(QStringLiteral("language")).toString());
    };
    QObject::connect(&bridge, &forgecue::CoreBridge::configChanged, &app, syncAppearanceFromConfig);
    syncAppearanceFromConfig();

    forgecue::NotificationController notifController(&bridge, &i18nHelper);
    notifController.setEnabled(!screenshotDemo);

    forgecue::SystemMonitor systemMonitor(&bridge);
    forgecue::UpdateController updateController(&i18nHelper);

    std::unique_ptr<forgecue::TrayController> trayController;
    if (trayActive) {
        trayController = std::make_unique<forgecue::TrayController>(&bridge, &i18nHelper);
    }

    qmlRegisterUncreatableType<forgecue::CoreBridge>(
        "io.forgecue.kde", 1, 0, "CoreBridge", QStringLiteral("CoreBridge is provided by context")
    );
    qmlRegisterUncreatableType<forgecue::NotificationListModel>(
        "io.forgecue.kde", 1, 0, "NotificationListModel", QStringLiteral("Model owned by CoreBridge")
    );
    qmlRegisterUncreatableType<forgecue::AccountListModel>(
        "io.forgecue.kde", 1, 0, "AccountListModel", QStringLiteral("Model owned by CoreBridge")
    );
    qmlRegisterUncreatableType<forgecue::ProviderListModel>(
        "io.forgecue.kde", 1, 0, "ProviderListModel", QStringLiteral("Model owned by CoreBridge")
    );
    qmlRegisterUncreatableType<forgecue::ContainerListModel>(
        "io.forgecue.kde", 1, 0, "ContainerListModel", QStringLiteral("Model owned by CoreBridge")
    );

    QQmlApplicationEngine engine;
    engine.rootContext()->setContextObject(new KLocalizedContext(&engine));
    engine.rootContext()->setContextProperty(QStringLiteral("Core"), &bridge);
    engine.rootContext()->setContextProperty(QStringLiteral("ThemeCtrl"), &themeController);
    engine.rootContext()->setContextProperty(QStringLiteral("I18n"), &i18nHelper);
    engine.rootContext()->setContextProperty(QStringLiteral("AppAbout"), &aboutProvider);
    engine.rootContext()->setContextProperty(QStringLiteral("Updater"), &updateController);
    engine.rootContext()->setContextProperty(QStringLiteral("demoHarnessEnabled"), demoHarnessEnabled);
    engine.rootContext()->setContextProperty(QStringLiteral("DemoMode"), screenshotDemo);
    engine.rootContext()->setContextProperty(QStringLiteral("TrayActive"), trayActive);

    QObject::connect(&i18nHelper, &forgecue::I18nHelper::languageChanged, &engine, [&engine]() {
        engine.retranslate();
    });

    QObject::connect(
        &engine,
        &QQmlApplicationEngine::objectCreationFailed,
        &app,
        []() { QCoreApplication::exit(1); },
        Qt::QueuedConnection
    );

    engine.loadFromModule(QStringLiteral("io.forgecue.kde"), QStringLiteral("Main"));

    if (engine.rootObjects().isEmpty()) {
        std::fprintf(
            stderr,
            "ForgeCue KDE failed to load Main.qml (verify required QtQuick/Kirigami QML modules are installed).\n"
        );
        trayController.reset();
        return 1;
    }

    auto *mainWindow = qobject_cast<QQuickWindow *>(engine.rootObjects().constFirst());

    if (mainWindow != nullptr) {
        auto restoreAndFocusWindow = [](QWindow *win) {
            if (win == nullptr) {
                return;
            }
            if (win->windowStates() & Qt::WindowMinimized) {
                win->setWindowStates(win->windowStates() & ~Qt::WindowMinimized);
            }
            win->show();
            win->raise();
            win->requestActivate();
        };

        auto focusMainWindow = [mainWindow, restoreAndFocusWindow, &bridge]() {
            restoreAndFocusWindow(mainWindow);
            bridge.notifyWindowFocused();
        };

        if (!screenshotDemo) {
            QObject::connect(
                mainWindow,
                &QQuickWindow::activeChanged,
                mainWindow,
                [mainWindow, &bridge]() {
                    if (mainWindow->isActive()) {
                        bridge.notifyWindowFocused();
                    }
                }
            );
        }

        QObject::connect(
            &notifController,
            &forgecue::NotificationController::focusWindowRequested,
            mainWindow,
            focusMainWindow
        );

#ifndef QT_NO_SESSIONMANAGER
        QObject::connect(
            &app,
            &QGuiApplication::commitDataRequest,
            mainWindow,
            [mainWindow](QSessionManager &) {
                mainWindow->setProperty("quitting", true);
            }
        );
#endif

        QObject::connect(
            &updateController,
            &forgecue::UpdateController::restartRequested,
            &app,
            [mainWindow]() {
                mainWindow->setProperty("quitting", true);
            }
        );

        if (trayController) {
            trayController->attachWindow(mainWindow);
            QObject::connect(
                trayController.get(),
                &forgecue::TrayController::showWindowRequested,
                mainWindow,
                focusMainWindow
            );
            QObject::connect(
                trayController.get(),
                &forgecue::TrayController::settingsRequested,
                mainWindow,
                [mainWindow, restoreAndFocusWindow]() {
                    restoreAndFocusWindow(mainWindow);
                    QMetaObject::invokeMethod(mainWindow, "openSettings");
                }
            );
            QObject::connect(
                trayController.get(),
                &forgecue::TrayController::quitRequested,
                &app,
                [mainWindow]() {
                    mainWindow->setProperty("quitting", true);
                    QCoreApplication::quit();
                }
            );
        }
    }

#if FORGECUE_ENABLE_DEMO_HARNESS
    std::unique_ptr<forgecue::ScreenshotRunner> screenshotRunner;
    if (screenshotDemo) {
        screenshotRunner = std::make_unique<forgecue::ScreenshotRunner>(
            &bridge,
            &themeController,
            mainWindow,
            parser.value(screenshotOption),
            demoMockServer.get()
        );
        screenshotRunner->start();
    } else
#endif
    {
        QObject::connect(
            &bridge,
            &forgecue::CoreBridge::engineStarted,
            &updateController,
            [&bridge, &updateController]() {
                const auto platformCfg = bridge.config().value(QStringLiteral("platform")).toMap();
                const QString updatePolicy = platformCfg
                    .value(QStringLiteral("automaticUpdates"), QStringLiteral("default"))
                    .toString();
                const bool showUpdateNotifs = platformCfg
                    .value(QStringLiteral("showUpdateNotifications"), true)
                    .toBool();
                updateController.runStartupCheck(updatePolicy, showUpdateNotifs);
            },
            Qt::SingleShotConnection
        );
        bridge.start();
    }

    const int rc = app.exec();
    return rc;
}

#include "main.moc"

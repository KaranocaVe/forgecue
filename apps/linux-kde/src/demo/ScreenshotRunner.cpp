#include "ScreenshotRunner.h"

#include "core/CoreBridge.h"
#include "platform/ThemeController.h"

#include <QCoreApplication>
#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QMetaObject>
#include <QQuickWindow>
#include <QTimer>

#include <cstdio>

namespace forgecue {

ScreenshotRunner::ScreenshotRunner(
    CoreBridge *bridge,
    ThemeController *theme,
    QQuickWindow *window,
    const QString &outputDir,
    QObject *parent
)
    : QObject(parent)
    , m_bridge(bridge)
    , m_theme(theme)
    , m_window(window)
    , m_outputDir(outputDir) {}

void ScreenshotRunner::start() {
    QDir().mkpath(m_outputDir);
    if (!m_mockServer.start()) {
        std::fprintf(stderr, "[screenshot-demo] Failed to start DemoMockServer\n");
        finish(1);
        return;
    }

    connect(m_bridge, &CoreBridge::accountAdded, this, [this](const QVariantMap &) {
        m_enrollStep++;
        enrollNextAccount();
    });
    connect(m_bridge, &CoreBridge::accountOperationError, this, [this](const QString &err) {
        std::fprintf(stderr, "[screenshot-demo] Account enrollment error at step %d: %s\n",
                     m_enrollStep, qPrintable(err));
        m_failed = true;
        finish(1);
    });
    connect(m_bridge, &CoreBridge::syncCompleted, this, [this](bool ok, const QString &err) {
        if (!ok) {
            std::fprintf(stderr, "[screenshot-demo] Sync error: %s\n", qPrintable(err));
        }
        startCaptureSequence();
    });

    if (m_bridge->isRunning()) {
        enrollNextAccount();
    } else {
        connect(m_bridge, &CoreBridge::engineStarted, this, &ScreenshotRunner::enrollNextAccount,
                Qt::SingleShotConnection);
        m_bridge->start();
    }
}

void ScreenshotRunner::enrollNextAccount() {
    const QString base = m_mockServer.baseUrl();
    switch (m_enrollStep) {
    case 0:
        m_bridge->addAccountPat(
            QStringLiteral("gitlab"),
            base,
            QStringLiteral("glpat-demo-kde-plasma-token-123456")
        );
        break;
    case 1:
        m_bridge->addAccountPat(
            QStringLiteral("bitbucket_dc"),
            base + QStringLiteral("/bbdc"),
            QStringLiteral("bbdc-demo-token-abcdef1234567890")
        );
        break;
    case 2:
        m_bridge->addAccountPat(
            QStringLiteral("sentry"),
            base,
            QStringLiteral("sntrys_demo_token_abcdef1234567890")
        );
        break;
    case 3:
        m_bridge->addAccountPat(
            QStringLiteral("gotify"),
            base + QStringLiteral("/gotify"),
            QStringLiteral("C_gotify_demo_client_token_12345")
        );
        break;
    case 4:
        m_bridge->addAccountPublic(
            QStringLiteral("feed"),
            base + QStringLiteral("/feed.xml")
        );
        break;
    default:
        runSync();
        break;
    }
}

void ScreenshotRunner::runSync() {
    m_bridge->refresh(true);
}

void ScreenshotRunner::waitFramesThen(
    QQuickWindow *win,
    int frameCount,
    int settleMs,
    std::function<void()> next
) {
    if (win == nullptr) {
        QTimer::singleShot(settleMs, this, std::move(next));
        return;
    }

    auto remaining = std::make_shared<int>(frameCount);
    auto done = std::make_shared<bool>(false);
    auto conn = std::make_shared<QMetaObject::Connection>();

    auto trigger = [this, settleMs, done, conn, next = std::move(next)]() mutable {
        if (*done) {
            return;
        }
        *done = true;
        QObject::disconnect(*conn);
        QTimer::singleShot(settleMs, this, std::move(next));
    };

    *conn = connect(win, &QQuickWindow::frameSwapped, this, [win, remaining, trigger]() mutable {
        if (*remaining > 0) {
            --(*remaining);
        }
        if (*remaining <= 0) {
            trigger();
        } else {
            win->requestUpdate();
        }
    });

    // Safety fallback in case software compositor throttles frameSwapped
    QTimer::singleShot(1500, this, [trigger]() mutable {
        trigger();
    });

    win->requestUpdate();
}

bool ScreenshotRunner::saveWindowPng(QQuickWindow *win, const QString &fileName) {
    if (win == nullptr) {
        std::fprintf(stderr, "[screenshot-demo] Null window for %s\n", qPrintable(fileName));
        m_failed = true;
        return false;
    }
    const QImage img = win->grabWindow();
    const QString fullPath = QDir(m_outputDir).filePath(fileName);
    if (img.isNull() || !img.save(fullPath, "PNG")) {
        std::fprintf(stderr, "[screenshot-demo] Failed to save %s\n", qPrintable(fullPath));
        m_failed = true;
        return false;
    }
    std::fprintf(stdout, "[screenshot-demo] Captured %s (%dx%d)\n",
                 qPrintable(fullPath), img.width(), img.height());
    std::fflush(stdout);
    return true;
}

QQuickWindow *ScreenshotRunner::findOpenSecondaryWindow() const {
    const auto windows = QGuiApplication::topLevelWindows();
    for (QWindow *w : windows) {
        auto *qw = qobject_cast<QQuickWindow *>(w);
        if (qw != nullptr && qw != m_window.data() && qw->isVisible()) {
            return qw;
        }
    }
    return nullptr;
}

void ScreenshotRunner::startCaptureSequence() {
    if (!m_window) {
        finish(1);
        return;
    }

    // Select a rich Pull Request / Merge Request notification for the Detail Reader pane
    QString preferredKey;
    const int count = m_bridge->notifications()->rowCount();
    for (int i = 0; i < count; ++i) {
        const auto row = m_bridge->notifications()->get(i);
        if (row.value(QStringLiteral("forge")).toString() == QStringLiteral("bitbucket_dc")) {
            preferredKey = row.value(QStringLiteral("compositeKey")).toString();
            break;
        }
    }
    if (preferredKey.isEmpty() && count > 0) {
        preferredKey = m_bridge->notifications()->get(0).value(QStringLiteral("compositeKey")).toString();
    }
    if (!preferredKey.isEmpty()) {
        m_bridge->selectNotification(preferredKey);
    }

    // 1. Inbox Light (1280x820, BreezeLight)
    m_theme->applyTheme(QStringLiteral("LIGHT"));
    m_window->resize(1280, 820);
    m_window->show();
    m_window->raise();

    waitFramesThen(m_window, 3, 250, [this]() {
        saveWindowPng(m_window, QStringLiteral("kde-inbox-light.png"));

        // 2. Inbox Dark (1280x820, BreezeDark)
        m_theme->applyTheme(QStringLiteral("DARK"));
        waitFramesThen(m_window, 3, 250, [this]() {
            saveWindowPng(m_window, QStringLiteral("kde-inbox-dark.png"));

            // 3. Narrow Light (460x840, BreezeLight, adaptive single-column mode)
            m_theme->applyTheme(QStringLiteral("LIGHT"));
            m_window->resize(460, 840);
            QMetaObject::invokeMethod(m_window, "prepareNarrowDemoView");
            waitFramesThen(m_window, 3, 250, [this]() {
                saveWindowPng(m_window, QStringLiteral("kde-narrow-light.png"));

                // 4. Settings Light (1280x820, BreezeLight, Settings.ConfigurationView open)
                m_window->resize(1280, 820);
                QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
                QMetaObject::invokeMethod(m_window, "openSettings");
                QTimer::singleShot(450, this, [this]() {
                    QQuickWindow *settingsWin = findOpenSecondaryWindow();
                    QQuickWindow *target = settingsWin != nullptr ? settingsWin : m_window.data();
                    if (settingsWin != nullptr) {
                        settingsWin->resize(1280, 820);
                        settingsWin->show();
                        settingsWin->raise();
                    }
                    waitFramesThen(target, 3, 250, [this, target, settingsWin]() {
                        saveWindowPng(target, QStringLiteral("kde-settings-light.png"));
                        if (settingsWin != nullptr) {
                            settingsWin->close();
                        }

                        // 5. Add Account Light (1280x820, BreezeLight, AddAccountDialog showing 15 sources)
                        m_window->resize(1280, 820);
                        QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
                        m_window->raise();
                        QMetaObject::invokeMethod(m_window, "openAddAccount");
                        waitFramesThen(m_window, 3, 250, [this]() {
                            saveWindowPng(m_window, QStringLiteral("kde-add-account-light.png"));
                            finish(m_failed ? 1 : 0);
                        });
                    });
                });
            });
        });
    });
}

void ScreenshotRunner::finish(int exitCode) {
    m_mockServer.stop();
    QCoreApplication::exit(exitCode);
}

} // namespace forgecue

#include "ScreenshotRunner.h"

#include "core/CoreBridge.h"
#include "platform/I18nHelper.h"
#include "platform/ThemeController.h"

#include <QCoreApplication>
#include <QCursor>
#include <QDir>
#include <QGuiApplication>
#include <QImage>
#include <QMetaObject>
#include <QQuickWindow>
#include <QSize>
#include <QStringList>
#include <QTimer>
#include <QVariant>

#include <cstdio>
#include <memory>
#include <utility>

namespace forgecue {

ScreenshotRunner::ScreenshotRunner(
    CoreBridge *bridge,
    ThemeController *theme,
    QQuickWindow *window,
    const QString &outputDir,
    DemoMockServer *externalServer,
    QObject *parent
)
    : QObject(parent)
    , m_bridge(bridge)
    , m_theme(theme)
    , m_window(window)
    , m_outputDir(outputDir)
    , m_activeServer(externalServer != nullptr ? externalServer : &m_ownedServer) {}

void ScreenshotRunner::start() {
    QDir().mkpath(m_outputDir);
    if (!m_activeServer || !m_activeServer->start()) {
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
    const QString base = m_activeServer->baseUrl();
    switch (m_enrollStep) {
    case 0:
        m_bridge->addAccountPat(
            QStringLiteral("github"),
            QStringLiteral("github.com"),
            QStringLiteral("ghp_demo_forgecue_kde_plasma6_token_9876543210")
        );
        break;
    case 1:
        m_bridge->addAccountPat(
            QStringLiteral("gitlab"),
            base,
            QStringLiteral("glpat-demo-kde-plasma-token-123456")
        );
        break;
    case 2:
        m_bridge->addAccountPat(
            QStringLiteral("bitbucket_dc"),
            base + QStringLiteral("/bbdc"),
            QStringLiteral("bbdc-demo-token-abcdef1234567890")
        );
        break;
    case 3:
        m_bridge->addAccountPat(
            QStringLiteral("sentry"),
            base,
            QStringLiteral("sntrys_demo_token_abcdef1234567890")
        );
        break;
    case 4:
        m_bridge->addAccountPat(
            QStringLiteral("gotify"),
            base + QStringLiteral("/gotify"),
            QStringLiteral("C_gotify_demo_client_token_12345")
        );
        break;
    case 5:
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

QString ScreenshotRunner::findNotificationKey(const QString &forge, const QString &identifier) const {
    const int count = m_bridge->notifications()->rowCount();
    for (int i = 0; i < count; ++i) {
        const auto row = m_bridge->notifications()->get(i);
        if (row.value(QStringLiteral("forge")).toString() == forge
            && (identifier.isEmpty() || row.value(QStringLiteral("identifier")).toString() == identifier)) {
            return row.value(QStringLiteral("compositeKey")).toString();
        }
    }
    return {};
}

void ScreenshotRunner::setDemoLanguage(const QString &lang) {
    QVariantMap cfg = m_bridge->config();
    QVariantMap ui = cfg.value(QStringLiteral("ui")).toMap();
    if (lang.isEmpty() || lang == QStringLiteral("system")) {
        ui.remove(QStringLiteral("language"));
    } else {
        ui.insert(QStringLiteral("language"), lang);
    }
    cfg.insert(QStringLiteral("ui"), ui);
    m_bridge->updateConfig(cfg);
    if (auto *i18n = m_bridge->i18nHelper()) {
        i18n->setLanguage(lang);
    }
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

void ScreenshotRunner::enqueueMainCapture(
    const QString &fileName,
    std::function<void()> setup,
    int settleMs
) {
    m_steps.push_back([this, fileName, setup = std::move(setup), settleMs](std::function<void()> next) mutable {
        QCursor::setPos(1435, 955);
        if (setup) {
            setup();
        }
        waitFramesThen(m_window, 3, settleMs, [this, fileName, next = std::move(next)]() mutable {
            saveWindowPng(m_window, fileName);
            next();
        });
    });
}

void ScreenshotRunner::enqueueSettingsCapture(
    const QString &moduleId,
    const QString &fileName,
    std::function<void()> setup,
    std::function<void()> teardown
) {
    m_steps.push_back(
        [this, moduleId, fileName, setup = std::move(setup), teardown = std::move(teardown)](
            std::function<void()> next
        ) mutable {
            QCursor::setPos(1435, 955);
            if (setup) {
                setup();
            }
            QMetaObject::invokeMethod(m_window, "openSettingsModule", Q_ARG(QVariant, moduleId));
            QTimer::singleShot(450, this, [this, fileName, teardown = std::move(teardown), next = std::move(next)]() mutable {
                QQuickWindow *settingsWin = findOpenSecondaryWindow();
                QQuickWindow *target = settingsWin != nullptr ? settingsWin : m_window.data();
                if (settingsWin != nullptr) {
                    QCursor::setPos(1435, 955);
                    settingsWin->setMinimumSize(QSize(720, 520));
                    settingsWin->resize(880, 620);
                    settingsWin->show();
                    settingsWin->raise();
                }
                waitFramesThen(target, 3, 250, [this, target, settingsWin, fileName, teardown = std::move(teardown), next = std::move(next)]() mutable {
                    saveWindowPng(target, fileName);
                    if (settingsWin != nullptr) {
                        settingsWin->close();
                    } else {
                        QMetaObject::invokeMethod(m_window, "closeSettings");
                    }
                    if (teardown) {
                        teardown();
                    }
                    QTimer::singleShot(180, this, std::move(next));
                });
            });
        }
    );
}

void ScreenshotRunner::runNextStep() {
    if (m_stepIndex >= m_steps.size()) {
        // Restore original config cleanly before exiting
        if (!m_savedConfig.isEmpty()) {
            m_bridge->updateConfig(m_savedConfig);
        }
        finish(m_failed ? 1 : 0);
        return;
    }

    auto step = std::move(m_steps[m_stepIndex]);
    ++m_stepIndex;
    step([this]() {
        runNextStep();
    });
}

void ScreenshotRunner::startCaptureSequence() {
    if (!m_window) {
        finish(1);
        return;
    }

    m_savedConfig = m_bridge->config();
    m_steps.clear();
    m_stepIndex = 0;

    // Select the rich real-engine GitHub PR #1186 and Gotify message keys
    QString prKey = findNotificationKey(QStringLiteral("github"), QStringLiteral("#1186"));
    if (prKey.isEmpty()) {
        prKey = findNotificationKey(QStringLiteral("github"));
    }
    if (prKey.isEmpty() && m_bridge->notifications()->rowCount() > 0) {
        prKey = m_bridge->notifications()->get(0).value(QStringLiteral("compositeKey")).toString();
    }
    QString gotifyKey = findNotificationKey(QStringLiteral("gotify"));

    auto selectPr = [this, prKey]() {
        if (!prKey.isEmpty()) {
            m_bridge->selectNotification(prKey);
        }
    };

    // Ensure English locale for deterministic baseline captures
    setDemoLanguage(QStringLiteral("en"));
    selectPr();

    // ---- 1. Inbox Light (1280x820, BreezeLight, Comfortable, PR #1186) ----
    enqueueMainCapture(QStringLiteral("kde-inbox-light.png"), [this, selectPr]() {
        m_bridge->setCompactDensity(false);
        m_theme->applyTheme(QStringLiteral("LIGHT"));
        m_window->resize(1280, 820);
        m_window->show();
        m_window->raise();
        QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
        selectPr();
    });

    // ---- 2. Inbox Dark (1280x820, BreezeDark, Comfortable, PR #1186) ----
    enqueueMainCapture(QStringLiteral("kde-inbox-dark.png"), [this, selectPr]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
        selectPr();
    });

    // ---- 3. Gotify Detail Light (1280x820, BreezeLight, remote delete semantics) ----
    enqueueMainCapture(QStringLiteral("kde-gotify-detail-light.png"), [this, gotifyKey]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
        if (!gotifyKey.isEmpty()) {
            m_bridge->selectNotification(gotifyKey);
        }
    });

    // ---- 4. Narrow Light (460x840, BreezeLight, list view) ----
    enqueueMainCapture(QStringLiteral("kde-narrow-light.png"), [this, selectPr]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
        selectPr();
        m_window->resize(460, 840);
        QMetaObject::invokeMethod(m_window, "prepareNarrowDemoView");
    });

    // ---- 5. Narrow Dark (460x840, BreezeDark, list view) ----
    enqueueMainCapture(QStringLiteral("kde-narrow-dark.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
        m_window->resize(460, 840);
        QMetaObject::invokeMethod(m_window, "prepareNarrowDemoView");
    });

    // ---- 6. Narrow Detail Light (460x840, BreezeLight, narrow detail reader on PR #1186) ----
    enqueueMainCapture(QStringLiteral("kde-narrow-detail-light.png"), [this, selectPr]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
        selectPr();
        m_window->resize(460, 840);
        QMetaObject::invokeMethod(m_window, "prepareNarrowDetailDemoView");
    });

    // ---- 7. Compact + Multi-Select Light (1280x820, BreezeLight) ----
    enqueueMainCapture(QStringLiteral("kde-compact-multiselect-light.png"), [this, selectPr]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
        m_window->resize(1280, 820);
        QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
        selectPr();
        QMetaObject::invokeMethod(m_window, "prepareCompactMultiSelectDemoView");
    });

    // ---- 8. Compact + Multi-Select Dark (1280x820, BreezeDark) ----
    enqueueMainCapture(QStringLiteral("kde-compact-multiselect-dark.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
    });

    // ---- 9. Settings General Light (880x620, BreezeLight) ----
    enqueueSettingsCapture(QStringLiteral("general"), QStringLiteral("kde-settings-light.png"), [this]() {
        QMetaObject::invokeMethod(m_window, "exitCompactMultiSelectDemoView");
        m_theme->applyTheme(QStringLiteral("LIGHT"));
    });

    // ---- 10. Settings General Dark (880x620, BreezeDark) ----
    enqueueSettingsCapture(QStringLiteral("general"), QStringLiteral("kde-settings-dark.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
    });

    // ---- 11. Settings Notifications Light (880x620, BreezeLight) ----
    enqueueSettingsCapture(QStringLiteral("notifications"), QStringLiteral("kde-settings-notifications-light.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
    });

    // ---- 12. Settings Filters Light (880x620, BreezeLight, transiently seeded include/exclude tokens) ----
    enqueueSettingsCapture(
        QStringLiteral("filters"),
        QStringLiteral("kde-settings-filters-light.png"),
        [this]() {
            m_theme->applyTheme(QStringLiteral("LIGHT"));
            QVariantMap cfg = m_bridge->config();
            QVariantMap filters = cfg.value(QStringLiteral("filters")).toMap();
            filters.insert(
                QStringLiteral("includeSearchTokens"),
                QStringList{QStringLiteral("org:kde"), QStringLiteral("urgency:high")}
            );
            filters.insert(
                QStringLiteral("excludeSearchTokens"),
                QStringList{QStringLiteral("source:feed"), QStringLiteral("author:dependabot")}
            );
            cfg.insert(QStringLiteral("filters"), filters);
            m_bridge->updateConfig(cfg);
        },
        [this]() {
            // Restore clean config immediately after capturing Filters tab
            if (!m_savedConfig.isEmpty()) {
                m_bridge->updateConfig(m_savedConfig);
            }
            setDemoLanguage(QStringLiteral("en"));
        }
    );

    // ---- 13. Settings Accounts Dark (880x620, BreezeDark) ----
    enqueueSettingsCapture(QStringLiteral("accounts"), QStringLiteral("kde-settings-accounts-dark.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
    });

    // ---- 14. Settings Data & Storage Light (880x620, BreezeLight) ----
    enqueueSettingsCapture(QStringLiteral("advanced"), QStringLiteral("kde-settings-advanced-light.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("LIGHT"));
    });

    // ---- 15. Add Account Light (1280x820, BreezeLight, GitHub PAT) ----
    enqueueMainCapture(
        QStringLiteral("kde-add-account-light.png"),
        [this, selectPr]() {
            m_theme->applyTheme(QStringLiteral("LIGHT"));
            m_window->resize(1280, 820);
            QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
            selectPr();
            m_window->raise();
            QMetaObject::invokeMethod(
                m_window,
                "openAddAccountDemo",
                Q_ARG(QVariant, QStringLiteral("github")),
                Q_ARG(QVariant, QStringLiteral("pat"))
            );
        },
        320
    );

    // ---- 16. Add Account Dark (1280x820, BreezeDark, GitHub PAT) ----
    enqueueMainCapture(QStringLiteral("kde-add-account-dark.png"), [this]() {
        m_theme->applyTheme(QStringLiteral("DARK"));
    });

    // ---- 17. Add Account Device Flow Light (1280x820, BreezeLight, GitHub Device Flow) ----
    enqueueMainCapture(
        QStringLiteral("kde-add-account-device-light.png"),
        [this]() {
            m_theme->applyTheme(QStringLiteral("LIGHT"));
            QMetaObject::invokeMethod(
                m_window,
                "openAddAccountDemo",
                Q_ARG(QVariant, QStringLiteral("github")),
                Q_ARG(QVariant, QStringLiteral("device"))
            );
        },
        280
    );

    // ---- 18. Add Account Bitbucket Cloud Light (1280x820, BreezeLight) ----
    enqueueMainCapture(
        QStringLiteral("kde-add-account-bitbucket-light.png"),
        [this]() {
            QMetaObject::invokeMethod(
                m_window,
                "openAddAccountDemo",
                Q_ARG(QVariant, QStringLiteral("bitbucket")),
                Q_ARG(QVariant, QStringLiteral("pat"))
            );
        },
        280
    );

    // ---- 19. Keyboard Shortcuts Dark (1280x820, BreezeDark) ----
    enqueueMainCapture(
        QStringLiteral("kde-shortcuts-dark.png"),
        [this]() {
            QMetaObject::invokeMethod(m_window, "closeAddAccount");
            m_theme->applyTheme(QStringLiteral("DARK"));
            QMetaObject::invokeMethod(m_window, "openShortcuts");
        },
        320
    );

    // ---- 20. Inbox zh-Hans Light (1280x820, BreezeLight, Simplified Chinese) ----
    enqueueMainCapture(
        QStringLiteral("kde-inbox-zh-hans-light.png"),
        [this, selectPr]() {
            QMetaObject::invokeMethod(m_window, "closeShortcuts");
            setDemoLanguage(QStringLiteral("zh-Hans"));
            m_theme->applyTheme(QStringLiteral("LIGHT"));
            m_window->resize(1280, 820);
            QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
            selectPr();
        },
        300
    );

    // ---- 21. Narrow zh-Hans Light (460x840, BreezeLight, Simplified Chinese) ----
    enqueueMainCapture(QStringLiteral("kde-narrow-zh-hans-light.png"), [this]() {
        m_window->resize(460, 840);
        QMetaObject::invokeMethod(m_window, "prepareNarrowDemoView");
    });

    // ---- 22. Settings zh-Hans Light (880x620, BreezeLight, Simplified Chinese) ----
    enqueueSettingsCapture(QStringLiteral("general"), QStringLiteral("kde-settings-zh-hans-light.png"), [this]() {
        m_window->resize(1280, 820);
        QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
    });

    // ---- 23. Add Account zh-Hans Light (1280x820, BreezeLight, Simplified Chinese) ----
    enqueueMainCapture(
        QStringLiteral("kde-add-account-zh-hans-light.png"),
        [this]() {
            m_window->resize(1280, 820);
            QMetaObject::invokeMethod(m_window, "restoreWideDemoView");
            m_window->raise();
            QMetaObject::invokeMethod(
                m_window,
                "openAddAccountDemo",
                Q_ARG(QVariant, QStringLiteral("github")),
                Q_ARG(QVariant, QStringLiteral("pat"))
            );
        },
        320
    );

    // Cleanly close dialog before exit
    m_steps.push_back([this](std::function<void()> next) mutable {
        QMetaObject::invokeMethod(m_window, "closeAddAccount");
        QTimer::singleShot(100, this, std::move(next));
    });

    runNextStep();
}

void ScreenshotRunner::finish(int exitCode) {
    if (m_activeServer) {
        m_activeServer->stop();
    }
    QCoreApplication::exit(exitCode);
}

} // namespace forgecue

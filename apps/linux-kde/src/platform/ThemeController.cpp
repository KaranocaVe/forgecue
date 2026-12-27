#include "ThemeController.h"

#include <KColorSchemeManager>
#include <Kirigami/Platform/PlatformTheme>

#include <QApplication>
#include <QCoreApplication>
#include <QEvent>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QIcon>
#include <QModelIndex>
#include <QPalette>
#include <QQuickWindow>
#include <QStyleHints>
#include <QWindow>

namespace forgecue {

namespace {

QModelIndex findSchemeIndex(KColorSchemeManager *mgr, const QStringList &idCandidates, const QStringList &nameCandidates) {
    for (const auto &id : idCandidates) {
        const auto idx = mgr->indexForSchemeId(id);
        if (idx.isValid()) {
            return idx;
        }
    }
    for (const auto &name : nameCandidates) {
        const auto idx = mgr->indexForScheme(name);
        if (idx.isValid()) {
            return idx;
        }
    }
    return {};
}

bool paletteIsDark() {
    if (auto *app = qobject_cast<QGuiApplication *>(QCoreApplication::instance())) {
        return app->palette().color(QPalette::Window).lightness() < 128;
    }
    return false;
}

} // namespace

ThemeController::ThemeController(QObject *parent)
    : QObject(parent) {
    m_isDark = paletteIsDark();

    if (auto *guiApp = qobject_cast<QGuiApplication *>(QCoreApplication::instance())) {
        guiApp->installEventFilter(this);
        if (auto *hints = guiApp->styleHints()) {
            connect(hints, &QStyleHints::colorSchemeChanged, this, [this](Qt::ColorScheme) {
                handleSystemThemeChanged();
            });
        }
    }
}

bool ThemeController::eventFilter(QObject *watched, QEvent *event) {
    if (watched == QCoreApplication::instance()
        && event != nullptr
        && event->type() == QEvent::ApplicationPaletteChange) {
        handleSystemThemeChanged();
    }
    return QObject::eventFilter(watched, event);
}

QFont ThemeController::fixedFont() const {
    return QFontDatabase::systemFont(QFontDatabase::FixedFont);
}

qreal ThemeController::smallFontPointSize() const {
    const QFont base = QGuiApplication::font();
    const qreal pt = base.pointSizeF();
    if (pt > 0.0) {
        return qMax<qreal>(8.0, pt - 1.0);
    }
    return 8.0;
}

void ThemeController::broadcastPaletteChange() {
    auto *app = QCoreApplication::instance();
    if (app != nullptr) {
        QEvent appPalEv(QEvent::ApplicationPaletteChange);
        QCoreApplication::sendEvent(app, &appPalEv);
    }

    const auto windows = QGuiApplication::topLevelWindows();
    for (QWindow *win : windows) {
        if (win == nullptr) {
            continue;
        }
        QEvent palEv(QEvent::ApplicationPaletteChange);
        QCoreApplication::sendEvent(win, &palEv);
        QEvent themeEv(QEvent::ThemeChange);
        QCoreApplication::sendEvent(win, &themeEv);
        // Propagate ApplicationPaletteChange directly to every attached Kirigami PlatformTheme
        // object in the window tree so dynamic ListView/Repeater delegates resync immediately.
        const auto themes = win->findChildren<Kirigami::Platform::PlatformTheme *>();
        for (auto *theme : themes) {
            if (theme != nullptr) {
                QEvent themePalEv(QEvent::ApplicationPaletteChange);
                QCoreApplication::sendEvent(theme, &themePalEv);
            }
        }
        if (auto *qw = qobject_cast<QQuickWindow *>(win)) {
            qw->requestUpdate();
        }
    }
}

void ThemeController::handleSystemThemeChanged() {
    if (m_applyingTheme) {
        return;
    }
    if (m_currentTheme != QStringLiteral("SYSTEM")) {
        return;
    }

    const bool dark = paletteIsDark();
    QIcon::setThemeName(dark ? QStringLiteral("breeze-dark") : QStringLiteral("breeze"));

    if (m_isDark != dark) {
        m_isDark = dark;
        ++m_themeRevision;
        Q_EMIT themeChanged();
    }
}

void ThemeController::applyTheme(const QString &themeName) {
    const QString upper = themeName.trimmed().toUpper();
    const QString normalized = upper.isEmpty() ? QStringLiteral("SYSTEM") : upper;

    struct ReentrancyGuard {
        bool &flag;
        explicit ReentrancyGuard(bool &f) : flag(f) { flag = true; }
        ~ReentrancyGuard() { flag = false; }
    } guard(m_applyingTheme);

    auto *mgr = KColorSchemeManager::instance();
    bool schemeActivated = false;

    if (normalized.startsWith(QStringLiteral("DARK"))) {
        if (mgr != nullptr) {
            const auto idx = findSchemeIndex(
                mgr,
                {QStringLiteral("BreezeDark")},
                {QStringLiteral("Breeze Dark"), QStringLiteral("BreezeDark")}
            );
            if (idx.isValid()) {
                mgr->activateScheme(idx);
                schemeActivated = true;
            }
        }
    } else if (normalized.startsWith(QStringLiteral("LIGHT"))) {
        if (mgr != nullptr) {
            const auto idx = findSchemeIndex(
                mgr,
                {QStringLiteral("BreezeLight")},
                {QStringLiteral("Breeze Light"), QStringLiteral("BreezeLight")}
            );
            if (idx.isValid()) {
                mgr->activateScheme(idx);
                schemeActivated = true;
            }
        }
    } else {
        // System default
        if (mgr != nullptr) {
            mgr->activateScheme(QModelIndex{});
            schemeActivated = true;
        }
    }

    // Derive dark flag from the actual resulting application palette so we never
    // report isDark == true when BreezeDark.colors is unavailable and the UI stays light.
    const bool actualDark = paletteIsDark();
    QIcon::setThemeName(actualDark ? QStringLiteral("breeze-dark") : QStringLiteral("breeze"));

    if (schemeActivated) {
        broadcastPaletteChange();
    }

    m_currentTheme = normalized;
    m_isDark = actualDark;
    ++m_themeRevision;
    Q_EMIT themeChanged();
}

} // namespace forgecue

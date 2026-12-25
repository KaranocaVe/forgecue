#include "ThemeController.h"

#include <KColorSchemeManager>

#include <QApplication>
#include <QIcon>
#include <QModelIndex>
#include <QPalette>
#include <QStyleHints>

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
}

void ThemeController::applyTheme(const QString &themeName) {
    const QString upper = themeName.trimmed().toUpper();
    const QString normalized = upper.isEmpty() ? QStringLiteral("SYSTEM") : upper;

    auto *mgr = KColorSchemeManager::instance();
    bool dark = false;

    if (normalized.startsWith(QStringLiteral("DARK"))) {
        dark = true;
        if (mgr != nullptr) {
            const auto idx = findSchemeIndex(
                mgr,
                {QStringLiteral("BreezeDark")},
                {QStringLiteral("Breeze Dark"), QStringLiteral("BreezeDark")}
            );
            if (idx.isValid()) {
                mgr->activateScheme(idx);
            }
        }
        QIcon::setThemeName(QStringLiteral("breeze-dark"));
    } else if (normalized.startsWith(QStringLiteral("LIGHT"))) {
        dark = false;
        if (mgr != nullptr) {
            const auto idx = findSchemeIndex(
                mgr,
                {QStringLiteral("BreezeLight")},
                {QStringLiteral("Breeze Light"), QStringLiteral("BreezeLight")}
            );
            if (idx.isValid()) {
                mgr->activateScheme(idx);
            }
        }
        QIcon::setThemeName(QStringLiteral("breeze"));
    } else {
        // System default
        if (mgr != nullptr) {
            mgr->activateScheme(QModelIndex{});
        }
        dark = paletteIsDark();
        QIcon::setThemeName(dark ? QStringLiteral("breeze-dark") : QStringLiteral("breeze"));
    }

    m_currentTheme = normalized;
    m_isDark = dark;
    Q_EMIT themeChanged();
}

} // namespace forgecue

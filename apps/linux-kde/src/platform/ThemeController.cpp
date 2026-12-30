#include "ThemeController.h"

#include <KColorSchemeManager>
#include <Kirigami/Platform/PlatformTheme>

#include <QApplication>
#include <QCoreApplication>
#include <QEvent>
#include <QFile>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QHash>
#include <QIcon>
#include <QIconEngine>
#include <QImage>
#include <QModelIndex>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QQuickWindow>
#include <QStyleHints>
#include <QSvgRenderer>
#include <QWindow>

#include <utility>

namespace forgecue {

namespace {

class TintedSvgIconEngine final : public QIconEngine {
public:
    TintedSvgIconEngine(QByteArray svgData, QColor color)
        : m_svgData(std::move(svgData))
        , m_color(color) {}

    void paint(QPainter *painter, const QRect &rect, QIcon::Mode mode, QIcon::State state) override {
        Q_UNUSED(state);
        if (painter == nullptr || rect.isEmpty() || m_svgData.isEmpty()) {
            return;
        }
        const qreal dpr = (painter->device() != nullptr) ? qMax<qreal>(1.0, painter->device()->devicePixelRatioF()) : 1.0;
        const QSize pxSize(qMax(1, qRound(rect.width() * dpr)), qMax(1, qRound(rect.height() * dpr)));
        const QPixmap pm = renderPhysicalPixmap(pxSize, mode, dpr);
        if (!pm.isNull()) {
            painter->drawPixmap(rect, pm);
        }
    }

    QPixmap pixmap(const QSize &size, QIcon::Mode mode, QIcon::State state) override {
        Q_UNUSED(state);
        return renderPhysicalPixmap(size, mode, 1.0);
    }

    QPixmap scaledPixmap(const QSize &size, QIcon::Mode mode, QIcon::State state, qreal scale) override {
        Q_UNUSED(state);
        const qreal dpr = qMax<qreal>(1.0, scale);
        const QSize pxSize(qMax(1, qRound(size.width() * dpr)), qMax(1, qRound(size.height() * dpr)));
        return renderPhysicalPixmap(pxSize, mode, dpr);
    }

    bool isNull() override {
        return m_svgData.isEmpty();
    }

    QIconEngine *clone() const override {
        return new TintedSvgIconEngine(m_svgData, m_color);
    }

    void virtual_hook(int id, void *data) override {
        if (id == QIconEngine::ScaledPixmapHook && data != nullptr) {
            auto *arg = static_cast<QIconEngine::ScaledPixmapArgument *>(data);
            arg->pixmap = scaledPixmap(arg->size, arg->mode, arg->state, arg->scale);
            return;
        }
        if (id == QIconEngine::IsNullHook && data != nullptr) {
            *static_cast<bool *>(data) = isNull();
            return;
        }
        QIconEngine::virtual_hook(id, data);
    }

private:
    QPixmap renderPhysicalPixmap(const QSize &pixelSize, QIcon::Mode mode, qreal scale) const {
        if (m_svgData.isEmpty() || !pixelSize.isValid() || pixelSize.width() <= 0 || pixelSize.height() <= 0) {
            return {};
        }
        const qreal dpr = qMax<qreal>(1.0, scale);
        const int pxW = pixelSize.width();
        const int pxH = pixelSize.height();

        QImage img(pxW, pxH, QImage::Format_ARGB32_Premultiplied);
        img.fill(Qt::transparent);

        QSvgRenderer renderer(m_svgData);
        if (!renderer.isValid()) {
            return {};
        }

        QPainter painter(&img);
        painter.setRenderHint(QPainter::Antialiasing, true);
        painter.setRenderHint(QPainter::SmoothPixmapTransform, true);
        renderer.render(&painter, QRectF(0.0, 0.0, static_cast<qreal>(pxW), static_cast<qreal>(pxH)));

        QColor tint = m_color;
        if (!tint.isValid() || tint.alpha() == 0) {
            tint = QGuiApplication::palette().color(QPalette::WindowText);
        }
        if (mode == QIcon::Disabled) {
            tint.setAlphaF(tint.alphaF() * 0.45f);
        }
        if (tint.isValid() && tint.alpha() > 0) {
            painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
            painter.fillRect(img.rect(), tint);
        }
        painter.end();

        QPixmap pm = QPixmap::fromImage(img);
        pm.setDevicePixelRatio(dpr);
        return pm;
    }

    QByteArray m_svgData;
    QColor m_color;
};

QByteArray loadProviderSvgData(const QString &slug) {
    static QHash<QString, QByteArray> s_cache;
    const auto it = s_cache.constFind(slug);
    if (it != s_cache.constEnd()) {
        return it.value();
    }

    QByteArray bytes;
    const QString resourcePath = QStringLiteral(":/qt/qml/io/forgecue/kde/data/icons/providers/%1.svg").arg(slug);
    QFile file(resourcePath);
    if (file.open(QIODevice::ReadOnly)) {
        bytes = file.readAll();
    }
    s_cache.insert(slug, bytes);
    return bytes;
}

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
    : QObject(parent)
    , m_initialIconTheme(QIcon::themeName()) {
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

bool ThemeController::usesBreezeIconTheme() const {
    return m_initialIconTheme.isEmpty()
        || m_initialIconTheme == QStringLiteral("breeze")
        || m_initialIconTheme == QStringLiteral("breeze-dark");
}

bool ThemeController::eventFilter(QObject *watched, QEvent *event) {
    if (watched == QCoreApplication::instance() && event != nullptr) {
        if (event->type() == QEvent::ApplicationPaletteChange) {
            handleSystemThemeChanged();
        } else if (event->type() == QEvent::ApplicationFontChange) {
            Q_EMIT fontsChanged();
        }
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

QIcon ThemeController::createTintedSvgIcon(const QByteArray &svgData, const QColor &color) {
    if (svgData.isEmpty()) {
        return {};
    }
    return QIcon(new TintedSvgIconEngine(svgData, color));
}

QVariant ThemeController::providerIcon(const QString &slug, const QColor &color) const {
    const QString clean = slug.trimmed().toLower();
    if (clean.isEmpty()) {
        return {};
    }
    const QByteArray svgData = loadProviderSvgData(clean);
    if (svgData.isEmpty()) {
        return {};
    }
    return QVariant::fromValue(createTintedSvgIcon(svgData, color));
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
    if (usesBreezeIconTheme()) {
        QIcon::setThemeName(dark ? QStringLiteral("breeze-dark") : QStringLiteral("breeze"));
    }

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
    if (normalized == QStringLiteral("SYSTEM") && !usesBreezeIconTheme()) {
        QIcon::setThemeName(m_initialIconTheme);
    } else {
        QIcon::setThemeName(actualDark ? QStringLiteral("breeze-dark") : QStringLiteral("breeze"));
    }

    if (schemeActivated) {
        broadcastPaletteChange();
    }

    m_currentTheme = normalized;
    m_isDark = actualDark;
    ++m_themeRevision;
    Q_EMIT themeChanged();
}

} // namespace forgecue

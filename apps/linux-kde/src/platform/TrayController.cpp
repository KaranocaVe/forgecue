#include "TrayController.h"

#include "core/CoreBridge.h"

#include <KStatusNotifierItem>

#include <QAction>
#include <QIcon>
#include <QMenu>
#include <QWindow>

namespace forgecue {

TrayController::TrayController(CoreBridge *bridge, QObject *parent)
    : QObject(parent)
    , m_bridge(bridge) {
    m_sni = new KStatusNotifierItem(QStringLiteral("org.forgecue.kde"), this);
    m_sni->setCategory(KStatusNotifierItem::Communications);
    m_sni->setTitle(QStringLiteral("ForgeCue"));
    m_sni->setStandardActionsEnabled(false);

    const QIcon fallbackIcon(QStringLiteral(":/qt/qml/io/forgecue/kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg"));
    if (QIcon::hasThemeIcon(QStringLiteral("org.forgecue.kde"))) {
        m_sni->setIconByName(QStringLiteral("org.forgecue.kde"));
        m_sni->setToolTipIconByName(QStringLiteral("org.forgecue.kde"));
    } else if (!fallbackIcon.isNull()) {
        m_sni->setIconByPixmap(fallbackIcon);
        m_sni->setToolTipIconByPixmap(fallbackIcon);
    } else {
        m_sni->setIconByName(QStringLiteral("notifications"));
        m_sni->setToolTipIconByName(QStringLiteral("notifications"));
    }

    m_menu = new QMenu();
    auto *showAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("window-restore")), QStringLiteral("Show ForgeCue"));
    connect(showAction, &QAction::triggered, this, [this]() {
        Q_EMIT showWindowRequested();
    });

    auto *refreshAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("view-refresh")), QStringLiteral("Refresh"));
    connect(refreshAction, &QAction::triggered, this, [this]() {
        if (m_bridge) {
            m_bridge->refresh(true);
        }
    });

    auto *markAllReadAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("mail-mark-read")), QStringLiteral("Mark All Read"));
    connect(markAllReadAction, &QAction::triggered, this, [this]() {
        if (m_bridge) {
            m_bridge->markAll(false);
        }
    });

    m_menu->addSeparator();

    auto *settingsAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("configure")), QStringLiteral("Settings…"));
    connect(settingsAction, &QAction::triggered, this, [this]() {
        Q_EMIT settingsRequested();
    });

    m_menu->addSeparator();

    auto *quitAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("application-exit")), QStringLiteral("Quit"));
    connect(quitAction, &QAction::triggered, this, [this]() {
        Q_EMIT quitRequested();
    });

    m_sni->setContextMenu(m_menu);

    connect(m_sni, &KStatusNotifierItem::activateRequested, this, [this](bool, const QPoint &) {
        if (m_window) {
            if (m_window->isVisible() && m_window->isActive()) {
                m_window->hide();
            } else {
                m_window->show();
                m_window->raise();
                m_window->requestActivate();
                if (m_bridge) {
                    m_bridge->notifyWindowFocused();
                }
            }
        } else {
            Q_EMIT showWindowRequested();
        }
    });

    if (m_bridge) {
        connect(m_bridge, &CoreBridge::snapshotUpdated, this, &TrayController::updateState);
        connect(m_bridge, &CoreBridge::configChanged, this, &TrayController::updateState);
    }

    updateState();
}

TrayController::~TrayController() {
    delete m_menu;
}

void TrayController::attachWindow(QWindow *window) {
    m_window = window;
    if (m_sni != nullptr && window != nullptr) {
        // KF6 requires setAssociatedWindow(QWindow*) instead of deprecated setAssociatedWidget
        m_sni->setAssociatedWindow(window);
    }
}

void TrayController::updateState() {
    if (m_sni == nullptr || !m_bridge) {
        return;
    }

    const int unread = m_bridge->badgeCount();
    const bool hasUnread = unread > 0;
    const auto platformCfg = m_bridge->config().value(QStringLiteral("platform")).toMap();
    const bool useActive = platformCfg.value(QStringLiteral("useUnreadActiveIcon"), true).toBool();

    m_sni->setStatus(
        hasUnread && useActive ? KStatusNotifierItem::Active : KStatusNotifierItem::Passive
    );

    m_sni->setToolTipTitle(QStringLiteral("ForgeCue"));
    if (!m_bridge->isOnline()) {
        m_sni->setToolTipSubTitle(QStringLiteral("Offline"));
    } else if (unread == 0) {
        m_sni->setToolTipSubTitle(QStringLiteral("All caught up"));
    } else if (unread == 1) {
        m_sni->setToolTipSubTitle(QStringLiteral("1 unread notification"));
    } else {
        m_sni->setToolTipSubTitle(QStringLiteral("%1 unread notifications").arg(unread));
    }
}

} // namespace forgecue

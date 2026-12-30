#include "TrayController.h"

#include "I18nHelper.h"
#include "core/CoreBridge.h"

#include <KStatusNotifierItem>

#include <QAction>
#include <QIcon>
#include <QMenu>
#include <QWindow>

namespace forgecue {

TrayController::TrayController(CoreBridge *bridge, I18nHelper *i18n, QObject *parent)
    : QObject(parent)
    , m_bridge(bridge)
    , m_i18n(i18n) {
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
    m_showAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("window-restore")), QString());
    connect(m_showAction, &QAction::triggered, this, [this]() {
        Q_EMIT showWindowRequested();
    });

    m_refreshAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("view-refresh")), QString());
    connect(m_refreshAction, &QAction::triggered, this, [this]() {
        if (m_bridge) {
            m_bridge->refresh(true);
        }
    });

    m_markAllReadAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("mail-mark-read")), QString());
    connect(m_markAllReadAction, &QAction::triggered, this, [this]() {
        if (m_bridge) {
            m_bridge->markAll(false);
        }
    });

    m_menu->addSeparator();

    m_settingsAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("configure")), QString());
    connect(m_settingsAction, &QAction::triggered, this, [this]() {
        Q_EMIT settingsRequested();
    });

    m_menu->addSeparator();

    m_quitAction = m_menu->addAction(QIcon::fromTheme(QStringLiteral("application-exit")), QString());
    connect(m_quitAction, &QAction::triggered, this, [this]() {
        Q_EMIT quitRequested();
    });

    m_sni->setContextMenu(m_menu);

    // KF6 KStatusNotifierItem::activate() already toggles associatedWindow before emitting
    // activateRequested(bool active, const QPoint &). Honor `active` so left-clicking does not double-toggle.
    connect(m_sni, &KStatusNotifierItem::activateRequested, this, [this](bool active, const QPoint &) {
        if (active) {
            if (m_window) {
                if (m_window->windowStates() & Qt::WindowMinimized) {
                    m_window->setWindowStates(m_window->windowStates() & ~Qt::WindowMinimized);
                }
                if (!m_window->isVisible()) {
                    m_window->show();
                }
                m_window->raise();
                m_window->requestActivate();
                if (m_bridge) {
                    m_bridge->notifyWindowFocused();
                }
            } else {
                Q_EMIT showWindowRequested();
            }
        } else if (m_window && m_window->isVisible()) {
            m_window->hide();
        }
    });

    if (m_bridge) {
        connect(m_bridge, &CoreBridge::snapshotUpdated, this, &TrayController::updateState);
        connect(m_bridge, &CoreBridge::configChanged, this, &TrayController::updateState);
        connect(m_bridge, &CoreBridge::syncProgressChanged, this, &TrayController::updateState);
    }

    if (m_i18n) {
        connect(m_i18n, &I18nHelper::languageChanged, this, [this]() {
            updateTexts();
            updateState();
        });
    }

    updateTexts();
    updateState();
}

TrayController::~TrayController() {
    // KStatusNotifierItem takes ownership of the context menu assigned via setContextMenu().
    // Delete m_sni first so it tears down its owned QMenu safely, then delete m_menu only if
    // it was not already destroyed (tracked by QPointer<QMenu>).
    delete m_sni;
    m_sni = nullptr;
    delete m_menu;
}

QString TrayController::trStr(const char *key, const char *fallback) const {
    if (m_i18n) {
        return m_i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
    }
    return QString::fromUtf8(fallback);
}

void TrayController::attachWindow(QWindow *window) {
    m_window = window;
    if (m_sni != nullptr && window != nullptr) {
        // KF6 requires setAssociatedWindow(QWindow*) instead of deprecated setAssociatedWidget
        m_sni->setAssociatedWindow(window);
    }
}

void TrayController::updateTexts() {
    if (m_showAction != nullptr) {
        m_showAction->setText(trStr("showForgeCue", "Show ForgeCue"));
    }
    if (m_refreshAction != nullptr) {
        m_refreshAction->setText(trStr("refresh", "Refresh"));
    }
    if (m_markAllReadAction != nullptr) {
        m_markAllReadAction->setText(trStr("markAllRead", "Mark All Read"));
    }
    if (m_settingsAction != nullptr) {
        m_settingsAction->setText(trStr("settingsEllipsis", "Settings…"));
    }
    if (m_quitAction != nullptr) {
        m_quitAction->setText(trStr("quit", "Quit"));
    }
}

void TrayController::updateState() {
    if (m_sni == nullptr || !m_bridge) {
        return;
    }

    if (m_markAllReadAction != nullptr) {
        m_markAllReadAction->setEnabled(m_bridge->unreadCount() > 0);
    }
    if (m_refreshAction != nullptr) {
        m_refreshAction->setEnabled(!m_bridge->syncInProgress());
    }

    const int unread = m_bridge->badgeCount();
    const bool hasUnread = unread > 0;
    const auto platformCfg = m_bridge->config().value(QStringLiteral("platform")).toMap();
    const bool useActive = platformCfg.value(QStringLiteral("useUnreadActiveIcon"), true).toBool();

    m_sni->setStatus(
        hasUnread && useActive ? KStatusNotifierItem::Active : KStatusNotifierItem::Passive
    );

    m_sni->setToolTipTitle(trStr("appName", "ForgeCue"));
    if (!m_bridge->isOnline()) {
        m_sni->setToolTipSubTitle(trStr("trayOffline", "Offline"));
    } else if (unread == 0) {
        m_sni->setToolTipSubTitle(trStr("trayAllCaughtUp", "All caught up"));
    } else if (m_i18n) {
        m_sni->setToolTipSubTitle(m_i18n->trPlural(
            QStringLiteral("%1 unread notification"),
            QStringLiteral("%1 unread notifications"),
            unread
        ));
    } else if (unread == 1) {
        m_sni->setToolTipSubTitle(QStringLiteral("1 unread notification"));
    } else {
        m_sni->setToolTipSubTitle(QStringLiteral("%1 unread notifications").arg(unread));
    }
}

} // namespace forgecue

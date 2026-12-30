import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates

Rectangle {
    id: sidebar

    property real headerBarHeight: 44
    property bool isModalDrawer: false
    property bool smartViewsExpanded: true
    property bool accountsExpanded: true
    property bool sourcesExpanded: true

    signal collapseRequested()
    signal navigationSelected()
    signal addAccountRequested()
    signal settingsRequested()
    signal toggleSmartViewsRequested()
    signal toggleAccountsRequested()
    signal toggleSourcesRequested()

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    readonly property color ruleColor: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.16 : 0.14
    )

    readonly property color negativeFg: {
        void(ThemeCtrl.themeRevision)
        return ThemeCtrl.isDark
            ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
            : Kirigami.Theme.negativeTextColor
    }
    readonly property color fgText: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.textColor
    }
    readonly property color fgMuted: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.disabledTextColor
    }
    readonly property color linkFg: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.linkColor
    }
    readonly property color highlightBg: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.highlightColor
    }

    // Transparent-resting Breeze/NeoChat sidebar row background (prevents white View cards
    // on Window sidebars and updates instantaneously on live Light <-> Dark theme switches)
    component SidebarDelegateBg: Rectangle {
        required property var control
        readonly property int _themeRev: ThemeCtrl.themeRevision
        radius: Kirigami.Units.cornerRadius
        color: {
            void(_themeRev)
            if (!control) return "transparent"
            if (control.highlighted || control.checked || control.down) {
                return Qt.alpha(
                    sidebar.highlightBg,
                    control.hovered
                        ? (ThemeCtrl.isDark ? 0.36 : 0.24)
                        : (ThemeCtrl.isDark ? 0.28 : 0.18)
                )
            }
            if (control.hovered) {
                return Qt.alpha(sidebar.fgText, ThemeCtrl.isDark ? 0.08 : 0.06)
            }
            return "transparent"
        }
        border.width: (control && control.visualFocus) ? 1 : 0
        border.color: sidebar.highlightBg
    }

    // NeoChat-style collapsible section header with thin horizontal stretch hairline
    component SidebarSectionHeader: QQC2.AbstractButton {
        id: secBtn
        property string titleText: ""
        property bool expanded: true
        signal toggleRequested()

        Layout.fillWidth: true
        Layout.topMargin: 6
        Layout.bottomMargin: 1
        implicitHeight: Math.round(Kirigami.Units.gridUnit * 1.25)
        hoverEnabled: true
        onClicked: toggleRequested()

        background: Rectangle {
            anchors {
                fill: parent
                leftMargin: 6
                rightMargin: 6
            }
            radius: Kirigami.Units.cornerRadius
            color: secBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.05) : "transparent"
            border.width: secBtn.visualFocus ? 1 : 0
            border.color: sidebar.highlightBg
        }

        contentItem: RowLayout {
            anchors {
                fill: parent
                leftMargin: Kirigami.Units.largeSpacing + 2
                rightMargin: Kirigami.Units.largeSpacing
            }
            spacing: Kirigami.Units.smallSpacing + 2

            QQC2.Label {
                text: secBtn.titleText
                font.pointSize: ThemeCtrl.smallFontPointSize
                font.weight: Font.DemiBold
                color: Kirigami.Theme.disabledTextColor
                elide: Text.ElideRight
            }

            // NeoChat thin horizontal divider rule
            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 1
                Layout.alignment: Qt.AlignVCenter
                color: sidebar.ruleColor
                opacity: 0.65
            }

            Kirigami.Icon {
                source: secBtn.expanded ? "arrow-down" : "arrow-right"
                implicitWidth: 12
                implicitHeight: 12
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // Unified 44px Kirigami.Theme.Header Band (continuous across all 3 panes!)
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: sidebar.headerBarHeight
            Kirigami.Theme.colorSet: Kirigami.Theme.Header
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor

            RowLayout {
                anchors {
                    fill: parent
                    leftMargin: Kirigami.Units.largeSpacing
                    rightMargin: Kirigami.Units.smallSpacing
                }
                spacing: Kirigami.Units.smallSpacing + 2

                Image {
                    source: "qrc:/qt/qml/io/forgecue/kde/data/icons/hicolor/scalable/apps/org.forgecue.kde.svg"
                    sourceSize: Qt.size(22, 22)
                    Layout.preferredWidth: 22
                    Layout.preferredHeight: 22
                }

                Kirigami.Heading {
                    text: I18n.strings.appName
                    level: 3
                    type: Kirigami.Heading.Primary
                    Layout.fillWidth: true
                    elide: Text.ElideRight
                }

                // Quiet header unread counter (tabular bold accent text — no heavy pill box!)
                QQC2.Label {
                    visible: Core.unreadCount > 0
                    text: String(Core.unreadCount)
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: Kirigami.Theme.linkColor
                    rightPadding: 2
                }

                QQC2.ToolButton {
                    icon.name: sidebar.isModalDrawer
                        ? "dialog-close"
                        : (Qt.application.layoutDirection === Qt.RightToLeft
                            ? "sidebar-collapse-right"
                            : "sidebar-collapse-left")
                    display: QQC2.AbstractButton.IconOnly
                    Accessible.name: sidebar.isModalDrawer ? I18n.strings.close : I18n.strings.toggleSidebar
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: sidebar.isModalDrawer ? I18n.strings.close : I18n.strings.toggleSidebar
                    onClicked: sidebar.collapseRequested()
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // Scrollable Smart Views + Accounts + Repositories & Sources
        QQC2.ScrollView {
            id: sidebarScroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            Kirigami.Theme.colorSet: Kirigami.Theme.Window
            Kirigami.Theme.inherit: false
            background: Item {}
            contentWidth: availableWidth
            QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
            QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

            ColumnLayout {
                width: sidebarScroll.availableWidth
                spacing: 1

                // ---- Section 1: Smart Views ----
                SidebarSectionHeader {
                    titleText: I18n.strings.smartViews
                    expanded: sidebar.smartViewsExpanded
                    onToggleRequested: sidebar.toggleSmartViewsRequested()
                }

                Repeater {
                    model: sidebar.smartViewsExpanded ? [
                        { id: "all", labelKey: "viewAll", icon: "mail-folder-inbox" },
                        { id: "unread", labelKey: "viewUnread", icon: "mail-unread-symbolic" },
                        { id: "reviews", labelKey: "viewReviews", icon: "vcs-merge-request" },
                        { id: "mentions", labelKey: "viewMentions", icon: "im-user" },
                        { id: "alerts", labelKey: "viewAlerts", icon: "error-symbolic" },
                        { id: "tasks", labelKey: "viewTasks", icon: "view-pim-tasks" },
                        { id: "feeds", labelKey: "viewFeeds", icon: "feed-subscribe" }
                    ] : []

                    delegate: Delegates.RoundedItemDelegate {
                        id: smartViewDel
                        required property var modelData
                        readonly property int itemCount: {
                            if (modelData.id === "all") {
                                return Core.categoryCounts["all"] !== undefined
                                    ? Core.categoryCounts["all"]
                                    : Core.totalCount
                            }
                            if (modelData.id === "unread") return Core.unreadCount
                            return Core.categoryCounts[modelData.id] || 0
                        }
                        readonly property bool isCurrent: Core.activeCategory === modelData.id
                            && Core.activeAccountId.length === 0
                            && Core.activeRepository.length === 0

                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        topPadding: 2
                        bottomPadding: 2
                        highlighted: isCurrent
                        background: SidebarDelegateBg { control: smartViewDel }

                        onClicked: {
                            Core.activeAccountId = ""
                            Core.activeRepository = ""
                            Core.activeCategory = modelData.id
                            sidebar.navigationSelected()
                        }

                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing + 3

                            Kirigami.Icon {
                                source: modelData.icon
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: Kirigami.Units.iconSizes.small
                                isMask: true
                                color: isCurrent ? sidebar.linkFg : sidebar.fgText
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings[modelData.labelKey] || modelData.id
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                color: sidebar.fgText
                            }

                            // Quiet NeoChat-style right-aligned plain tabular count (ZERO gray pills!)
                            QQC2.Label {
                                visible: itemCount > 0
                                text: String(itemCount)
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: (isCurrent || (modelData.id === "alerts" && Core.urgentUnreadCount > 0))
                                    ? Font.DemiBold : Font.Normal
                                color: (modelData.id === "alerts" && Core.urgentUnreadCount > 0)
                                    ? sidebar.negativeFg
                                    : (isCurrent ? sidebar.linkFg : sidebar.fgMuted)
                            }
                        }
                    }
                }

                // ---- Section 2: Accounts (Distinct Bundled Monochrome Breeze Provider SVGs!) ----
                SidebarSectionHeader {
                    visible: Core.accounts.count > 0
                    titleText: I18n.strings.accounts
                    expanded: sidebar.accountsExpanded
                    onToggleRequested: sidebar.toggleAccountsRequested()
                }

                Repeater {
                    model: sidebar.accountsExpanded ? Core.accounts : null

                    delegate: Delegates.RoundedItemDelegate {
                        id: accountDel
                        required property var model
                        readonly property bool isCurrent: Core.activeAccountId === model.id
                            && Core.activeRepository.length === 0

                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        topPadding: 2
                        bottomPadding: 2
                        highlighted: isCurrent
                        background: SidebarDelegateBg { control: accountDel }

                        onClicked: {
                            Core.activeCategory = "all"
                            Core.activeAccountId = isCurrent ? "" : model.id
                            sidebar.navigationSelected()
                        }

                        contentItem: RowLayout {
                            id: accountRowLayout
                            spacing: Kirigami.Units.smallSpacing + 3

                            readonly property string localizedPlatform: I18n.localizePlatform(model.platform || "", I18n.language)
                            readonly property string primaryAccountLabel: (model.displayHandle || "").trim()
                                || (model.login || "").trim()
                                || (model.hostname || "").trim()
                                || localizedPlatform

                            ProviderIcon {
                                forge: model.forge || ""
                                size: 16
                                color: isCurrent ? sidebar.linkFg : sidebar.fgText
                                Layout.alignment: Qt.AlignVCenter
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: -1

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: accountRowLayout.primaryAccountLabel
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                    color: sidebar.fgText
                                }

                                QQC2.Label {
                                    visible: accountRowLayout.primaryAccountLabel !== accountRowLayout.localizedPlatform
                                    Layout.fillWidth: true
                                    text: accountRowLayout.localizedPlatform
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    elide: Text.ElideRight
                                    color: sidebar.fgMuted
                                    opacity: 0.88
                                }
                            }

                            Item {
                                visible: model.hasError || model.ssoRequired
                                implicitWidth: 14
                                implicitHeight: 14
                                Layout.alignment: Qt.AlignVCenter

                                Kirigami.Icon {
                                    anchors.fill: parent
                                    source: "error-symbolic"
                                    color: sidebar.negativeFg
                                    isMask: true
                                }

                                HoverHandler { id: accountErrHover }

                                QQC2.ToolTip.visible: accountErrHover.hovered
                                QQC2.ToolTip.text: (model.errorMessage && model.errorMessage.length > 0)
                                    ? model.errorMessage
                                    : (model.ssoRequired ? I18n.strings.accountSsoRequired : I18n.strings.accountError)
                            }

                            QQC2.Label {
                                visible: model.unreadCount > 0
                                text: String(model.unreadCount)
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                color: isCurrent ? sidebar.linkFg : sidebar.fgMuted
                            }
                        }
                    }
                }

                // ---- Section 3: Repositories & Sources (up to 6, crisp & compact) ----
                SidebarSectionHeader {
                    visible: Core.containers.count > 0
                    titleText: I18n.strings.sources
                    expanded: sidebar.sourcesExpanded
                    onToggleRequested: sidebar.toggleSourcesRequested()
                }

                Repeater {
                    model: sidebar.sourcesExpanded ? Core.containers : null

                    delegate: Delegates.RoundedItemDelegate {
                        id: containerDel
                        required property int index
                        required property var model
                        readonly property bool isCurrent: Core.activeRepository === model.fullName
                            && (model.accountId.length === 0 || Core.activeAccountId === model.accountId)

                        visible: index < 6
                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        topPadding: 2
                        bottomPadding: 2
                        highlighted: isCurrent
                        background: SidebarDelegateBg { control: containerDel }

                        onClicked: {
                            if (isCurrent) {
                                Core.selectContainer("", "")
                            } else {
                                Core.selectContainer(model.accountId, model.fullName)
                            }
                            sidebar.navigationSelected()
                        }

                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing + 3

                            Kirigami.Icon {
                                source: model.containerKind === "feed"
                                    ? "feed-subscribe"
                                    : (model.containerKind === "application" ? "notifications-symbolic" : "folder-git")
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: isCurrent ? sidebar.linkFg : sidebar.fgMuted
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: String(model.displayName || model.fullName || "")
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                color: sidebar.fgText
                            }

                            QQC2.Label {
                                visible: model.unreadCount > 0
                                text: String(model.unreadCount)
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                color: isCurrent ? sidebar.linkFg : sidebar.fgMuted
                            }
                        }
                    }
                }

                Item { Layout.preferredHeight: Kirigami.Units.mediumSpacing }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // Clean KDE HIG Sidebar Footer
        ColumnLayout {
            Layout.fillWidth: true
            Layout.margins: 4
            spacing: 1

            Delegates.RoundedItemDelegate {
                id: addAcctFooterDel
                Layout.fillWidth: true
                topPadding: 3
                bottomPadding: 3
                text: I18n.strings.addAccountEllipsis
                icon.name: "list-add"
                background: SidebarDelegateBg { control: addAcctFooterDel }
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.addAccountTooltip
                onClicked: sidebar.addAccountRequested()
            }

            Delegates.RoundedItemDelegate {
                id: settingsFooterDel
                Layout.fillWidth: true
                topPadding: 3
                bottomPadding: 3
                text: I18n.strings.settingsEllipsis
                icon.name: "configure"
                background: SidebarDelegateBg { control: settingsFooterDel }
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.settingsTooltip
                onClicked: sidebar.settingsRequested()
            }
        }
    }
}

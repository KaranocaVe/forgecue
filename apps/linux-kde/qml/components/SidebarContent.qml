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

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    readonly property color ruleColor: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.16 : 0.14
    )

    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    QQC2.Label {
        id: smallProbe
        visible: false
        font: Kirigami.Theme.smallFont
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
                font.family: smallProbe.font.family
                font.pointSize: smallProbe.font.pointSize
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
                    font.family: smallProbe.font.family
                    font.pointSize: smallProbe.font.pointSize
                    font.weight: Font.DemiBold
                    color: Kirigami.Theme.linkColor
                    rightPadding: 2
                }

                QQC2.ToolButton {
                    icon.name: sidebar.isModalDrawer ? "dialog-close" : "sidebar-collapse-left"
                    display: QQC2.AbstractButton.IconOnly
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
                    onToggleRequested: sidebar.smartViewsExpanded = !sidebar.smartViewsExpanded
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
                        required property var modelData
                        readonly property int itemCount: {
                            if (modelData.id === "all") return Core.totalCount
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
                                color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings[modelData.labelKey] || modelData.id
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                color: Kirigami.Theme.textColor
                            }

                            // Quiet NeoChat-style right-aligned plain tabular count (ZERO gray pills!)
                            QQC2.Label {
                                visible: itemCount > 0
                                text: String(itemCount)
                                font.family: smallProbe.font.family
                                font.pointSize: smallProbe.font.pointSize
                                font.weight: (isCurrent || (modelData.id === "alerts" && Core.urgentUnreadCount > 0))
                                    ? Font.DemiBold : Font.Normal
                                color: (modelData.id === "alerts" && Core.urgentUnreadCount > 0)
                                    ? sidebar.negativeFg
                                    : (isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor)
                            }
                        }
                    }
                }

                // ---- Section 2: Accounts (Distinct Bundled Monochrome Breeze Provider SVGs!) ----
                SidebarSectionHeader {
                    visible: Core.accounts.count > 0
                    titleText: I18n.strings.accounts
                    expanded: sidebar.accountsExpanded
                    onToggleRequested: sidebar.accountsExpanded = !sidebar.accountsExpanded
                }

                Repeater {
                    model: sidebar.accountsExpanded ? Core.accounts : null

                    delegate: Delegates.RoundedItemDelegate {
                        required property var model
                        readonly property bool isCurrent: Core.activeAccountId === model.id
                            && Core.activeRepository.length === 0

                        Layout.fillWidth: true
                        Layout.leftMargin: 6
                        Layout.rightMargin: 6
                        topPadding: 2
                        bottomPadding: 2
                        highlighted: isCurrent

                        onClicked: {
                            Core.activeCategory = "all"
                            Core.activeAccountId = isCurrent ? "" : model.id
                            sidebar.navigationSelected()
                        }

                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing + 3

                            ProviderIcon {
                                forge: model.forge || ""
                                size: 16
                                color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                                Layout.alignment: Qt.AlignVCenter
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: -1

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: model.login || I18n.localizePlatform(model.platform || "", I18n.language)
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                    color: Kirigami.Theme.textColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: I18n.localizePlatform(model.platform || "", I18n.language)
                                    textFormat: Text.PlainText
                                    font: Kirigami.Theme.smallFont
                                    elide: Text.ElideRight
                                    color: Kirigami.Theme.disabledTextColor
                                    opacity: 0.88
                                }
                            }

                            Kirigami.Icon {
                                visible: model.hasError || model.ssoRequired
                                source: "error-symbolic"
                                implicitWidth: 14
                                implicitHeight: 14
                                color: sidebar.negativeFg
                                isMask: true
                            }

                            QQC2.Label {
                                visible: model.unreadCount > 0
                                text: String(model.unreadCount)
                                font.family: smallProbe.font.family
                                font.pointSize: smallProbe.font.pointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                            }
                        }
                    }
                }

                // ---- Section 3: Repositories & Sources (up to 6, crisp & compact) ----
                SidebarSectionHeader {
                    visible: Core.containers.count > 0
                    titleText: I18n.strings.sources
                    expanded: sidebar.sourcesExpanded
                    onToggleRequested: sidebar.sourcesExpanded = !sidebar.sourcesExpanded
                }

                Repeater {
                    model: sidebar.sourcesExpanded ? Core.containers : null

                    delegate: Delegates.RoundedItemDelegate {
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
                                color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: String(model.displayName || model.fullName || "")
                                    .replace(/^(?:127\.0\.0\.1|localhost|\[::1\])(?::\d+)?\//, "")
                                textFormat: Text.PlainText
                                font.family: smallProbe.font.family
                                font.pointSize: smallProbe.font.pointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                elide: Text.ElideRight
                                color: Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                visible: model.unreadCount > 0
                                text: String(model.unreadCount)
                                font.family: smallProbe.font.family
                                font.pointSize: smallProbe.font.pointSize
                                font.weight: isCurrent ? Font.DemiBold : Font.Normal
                                color: isCurrent ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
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
                Layout.fillWidth: true
                topPadding: 3
                bottomPadding: 3
                text: I18n.strings.addAccountEllipsis
                icon.name: "list-add"
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.addAccountTooltip
                onClicked: sidebar.addAccountRequested()
            }

            Delegates.RoundedItemDelegate {
                Layout.fillWidth: true
                topPadding: 3
                bottomPadding: 3
                text: I18n.strings.settingsEllipsis
                icon.name: "configure"
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.settingsTooltip
                onClicked: sidebar.settingsRequested()
            }
        }
    }
}

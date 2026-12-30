import QtQuick
import QtQuick.Layouts
import QtQuick.Window
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import org.kde.kirigamiaddons.formcard as FormCard
import "settings" as SettingsPages

Kirigami.ApplicationWindow {
    id: settingsWin

    signal addAccountRequested()

    // Balanced Plasma 6 System Settings FormCard width
    readonly property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor
    readonly property bool isCompactWindow: settingsWin.width < Kirigami.Units.gridUnit * 32
    readonly property bool childOverlayOpen: settingsAddAccountDialog.visible
        || Boolean(pageLoader.item && pageLoader.item.hasOpenDialog === true)
        || (settingsWin.isCompactWindow && navDrawer.drawerOpen)
        || (activeFocusItem !== null && (
            (activeFocusItem instanceof QQC2.Menu)
            || (activeFocusItem instanceof QQC2.MenuItem)
        ))

    property string currentModuleId: "general"

    readonly property var navItems: [
        { id: "general", text: I18n.strings.settingsGeneral, icon: "configure", section: "" },
        { id: "notifications", text: I18n.strings.settingsNotifications, icon: "notifications-symbolic", section: "" },
        { id: "filters", text: I18n.strings.settingsFilters, icon: "view-filter", section: "" },
        { id: "accounts", text: I18n.strings.settingsAccounts, icon: "user-identity", section: "" },
        { id: "advanced", text: I18n.strings.settingsAdvanced, icon: "drive-harddisk-symbolic", section: "" },
        { id: "about", text: I18n.strings.aboutForgeCue, icon: "help-about-symbolic", section: I18n.strings.aboutCategory }
    ]

    title: I18n.strings.settings
    visible: false
    width: 880
    height: 620
    minimumWidth: 720
    minimumHeight: 520

    pageStack.globalToolBar.style: Kirigami.ApplicationHeaderStyle.None
    pageStack.initialPage: settingsHostPage

    function componentForModule(moduleId) {
        switch (moduleId) {
        case "notifications": return notificationsPageComp
        case "filters": return filtersPageComp
        case "accounts": return accountsPageComp
        case "advanced": return advancedPageComp
        case "about": return aboutPageComp
        default: return generalPageComp
        }
    }

    function selectModule(moduleId) {
        const targetMod = moduleId || "general"
        currentModuleId = targetMod
        if (settingsWin.isCompactWindow && navDrawer.drawerOpen) {
            navDrawer.close()
        }
    }

    function openSized(defaultModule) {
        selectModule(defaultModule || "general")
        if (settingsWin.visibility === Window.Minimized) {
            settingsWin.showNormal()
        } else {
            settingsWin.show()
        }
        settingsWin.raise()
        settingsWin.requestActivate()
    }

    function closeSettings() {
        if (settingsAddAccountDialog.visible) {
            settingsAddAccountDialog.close()
        }
        if (pageLoader.item && typeof pageLoader.item.closeDialogs === "function") {
            pageLoader.item.closeDialogs()
        }
        settingsWin.hide()
    }

    onClosing: (close) => {
        close.accepted = false
        settingsWin.closeSettings()
    }

    Connections {
        target: Core
        function onToastRequested(message, level) {
            if (!DemoMode && settingsWin.visible && settingsWin.active) {
                settingsWin.showPassiveNotification(message, level === "error" ? "long" : "short")
            }
        }
    }

    Connections {
        target: Updater
        function onUpdateNotificationRequested(message, level) {
            if (!DemoMode && settingsWin.visible && settingsWin.active) {
                settingsWin.showPassiveNotification(message, level === "error" ? "long" : "short")
            }
        }
    }

    Shortcut {
        sequences: [StandardKey.Cancel]
        enabled: settingsWin.visible && !settingsWin.childOverlayOpen
        onActivated: settingsWin.closeSettings()
    }

    globalDrawer: Kirigami.OverlayDrawer {
        id: navDrawer

        edge: Qt.application.layoutDirection === Qt.RightToLeft ? Qt.RightEdge : Qt.LeftEdge
        modal: settingsWin.isCompactWindow
        drawerOpen: !settingsWin.isCompactWindow
        handleVisible: settingsWin.isCompactWindow
        width: Kirigami.Units.gridUnit * 12
        leftPadding: 0
        rightPadding: 0
        topPadding: 0
        bottomPadding: 0

        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false

        contentItem: ColumnLayout {
            spacing: 0

            QQC2.ScrollView {
                id: navScroll
                Layout.fillWidth: true
                Layout.fillHeight: true
                background: Item {}
                contentWidth: availableWidth
                QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff

                ColumnLayout {
                    width: navScroll.availableWidth
                    spacing: 2

                    Item { Layout.preferredHeight: Kirigami.Units.smallSpacing }

                    Repeater {
                        model: settingsWin.navItems

                        delegate: ColumnLayout {
                            id: navEntry
                            required property var modelData
                            required property int index
                            readonly property bool isCurrent: settingsWin.currentModuleId === modelData.id

                            Layout.fillWidth: true
                            spacing: 2

                            Kirigami.Separator {
                                visible: modelData.section.length > 0
                                Layout.fillWidth: true
                                Layout.topMargin: Kirigami.Units.smallSpacing
                                Layout.bottomMargin: Kirigami.Units.smallSpacing
                                Layout.leftMargin: Kirigami.Units.largeSpacing
                                Layout.rightMargin: Kirigami.Units.largeSpacing
                            }

                            QQC2.Label {
                                visible: modelData.section.length > 0
                                Layout.fillWidth: true
                                Layout.leftMargin: Kirigami.Units.largeSpacing
                                Layout.rightMargin: Kirigami.Units.largeSpacing
                                Layout.bottomMargin: 2
                                text: modelData.section
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: Font.DemiBold
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Delegates.RoundedItemDelegate {
                                Layout.fillWidth: true
                                Layout.leftMargin: Kirigami.Units.smallSpacing
                                Layout.rightMargin: Kirigami.Units.smallSpacing
                                text: navEntry.modelData.text
                                icon.name: navEntry.modelData.icon
                                highlighted: navEntry.isCurrent
                                onClicked: settingsWin.selectModule(navEntry.modelData.id)
                            }
                        }
                    }

                    Item { Layout.fillHeight: true }
                }
            }
        }
    }

    Kirigami.Page {
        id: settingsHostPage

        padding: 0
        topPadding: 0
        bottomPadding: 0
        leftPadding: 0
        rightPadding: 0
        globalToolBarStyle: Kirigami.ApplicationHeaderStyle.None

        ColumnLayout {
            anchors.fill: parent
            spacing: 0

            Rectangle {
                Layout.fillWidth: true
                Layout.preferredHeight: 44
                Kirigami.Theme.colorSet: Kirigami.Theme.Header
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                RowLayout {
                    anchors {
                        fill: parent
                        leftMargin: Kirigami.Units.largeSpacing
                        rightMargin: Kirigami.Units.largeSpacing
                    }
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.ToolButton {
                        visible: settingsWin.isCompactWindow
                        icon.name: "application-menu"
                        display: QQC2.AbstractButton.IconOnly
                        Accessible.name: I18n.strings.toggleSidebar
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.text: I18n.strings.toggleSidebar
                        onClicked: navDrawer.drawerOpen = !navDrawer.drawerOpen
                    }

                    Kirigami.Heading {
                        Layout.fillWidth: true
                        level: 3
                        type: Kirigami.Heading.Primary
                        elide: Text.ElideRight
                        text: (pageLoader.item && pageLoader.item.title) ? pageLoader.item.title : settingsWin.title
                    }
                }
            }

            Kirigami.Separator { Layout.fillWidth: true }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.smallSpacing
                visible: !Core.configValid || Core.configReadOnly || Core.configNewerSchema
                type: !Core.configValid ? Kirigami.MessageType.Error : Kirigami.MessageType.Warning
                text: Core.configError.length > 0
                    ? Core.configError
                    : I18n.strings.configReadOnlyBanner
                actions: [
                    Kirigami.Action {
                        visible: settingsWin.currentModuleId !== "advanced"
                        text: I18n.strings.settingsAdvanced
                        icon.name: "drive-harddisk-symbolic"
                        onTriggered: settingsWin.selectModule("advanced")
                    }
                ]
            }

            Loader {
                id: pageLoader
                Layout.fillWidth: true
                Layout.fillHeight: true
                sourceComponent: settingsWin.componentForModule(settingsWin.currentModuleId)
            }
        }
    }

    readonly property Component generalPageComp: Component {
        SettingsPages.SettingsGeneralPage {
            cardMaxWidth: settingsWin.cardMaxWidth
        }
    }

    readonly property Component notificationsPageComp: Component {
        SettingsPages.SettingsNotificationsPage {
            cardMaxWidth: settingsWin.cardMaxWidth
        }
    }

    readonly property Component filtersPageComp: Component {
        SettingsPages.SettingsFiltersPage {
            cardMaxWidth: settingsWin.cardMaxWidth
        }
    }

    readonly property Component accountsPageComp: Component {
        SettingsPages.SettingsAccountsPage {
            cardMaxWidth: settingsWin.cardMaxWidth
            negativeFg: settingsWin.negativeFg
            onAddAccountRequested: settingsAddAccountDialog.open()
        }
    }

    readonly property Component advancedPageComp: Component {
        SettingsPages.SettingsAdvancedPage {
            cardMaxWidth: settingsWin.cardMaxWidth
            negativeFg: settingsWin.negativeFg
        }
    }

    readonly property Component aboutPageComp: Component {
        FormCard.AboutPage {
            aboutData: AppAbout.aboutData
        }
    }

    AddAccountDialog {
        id: settingsAddAccountDialog
    }
}

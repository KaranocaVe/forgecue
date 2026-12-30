import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: statusBar

    property bool multiSelectMode: false
    property bool compactDensity: false

    signal toggleMultiSelectRequested()
    signal setCompactDensityRequested(bool compact)
    signal openShortcutsRequested()

    implicitHeight: visible ? Math.round(Kirigami.Units.gridUnit * 1.75) : 0
    clip: true

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    Kirigami.Separator {
        anchors {
            top: parent.top
            left: parent.left
            right: parent.right
        }
    }

    RowLayout {
        anchors {
            fill: parent
            topMargin: 1
            leftMargin: Kirigami.Units.largeSpacing
            rightMargin: Kirigami.Units.largeSpacing
        }
        spacing: Kirigami.Units.mediumSpacing

        // ---- Left Zone: Live Sync & Telemetry ----
        QQC2.BusyIndicator {
            visible: Core.syncInProgress
            running: Core.syncInProgress
            implicitWidth: 14
            implicitHeight: 14
            Layout.alignment: Qt.AlignVCenter
        }

        Kirigami.Icon {
            visible: !Core.syncInProgress && (!Core.isOnline || Core.failedAccountCount > 0)
            source: !Core.isOnline ? "network-disconnect" : "error-symbolic"
            implicitWidth: 14
            implicitHeight: 14
            isMask: true
            color: !Core.isOnline ? Kirigami.Theme.neutralTextColor : statusBar.negativeFg
            Layout.alignment: Qt.AlignVCenter
        }

        Rectangle {
            visible: !Core.syncInProgress && Core.isOnline && Core.failedAccountCount === 0
            width: 7
            height: 7
            radius: 3.5
            color: Core.accounts.count > 0 ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.disabledTextColor
            Layout.alignment: Qt.AlignVCenter
        }

        TextMetrics {
            id: syncStatusMetrics
            font: syncStatusLabel.font
            text: syncStatusLabel.text
        }

        QQC2.Label {
            id: syncStatusLabel
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            Layout.maximumWidth: Math.ceil(syncStatusMetrics.advanceWidth) + 4
            font.pointSize: ThemeCtrl.smallFontPointSize
            color: Kirigami.Theme.disabledTextColor
            elide: Text.ElideRight
            text: {
                if (Core.syncInProgress) {
                    const total = Math.max(Core.syncTotalAccounts, Core.accounts.count)
                    return total > 0
                        ? I18n.strings.statusSyncingFmt
                            .replace("%1", String(Core.syncCompletedAccounts))
                            .replace("%2", String(total))
                        : (I18n.strings.statusSyncing + "…")
                }
                if (!Core.isOnline) {
                    return I18n.strings.statusOffline
                }
                let parts = []
                const syncPart = Core.lastSyncRelativeTime.length > 0
                    ? I18n.strings.statusSyncedAt.replace("%1", Core.lastSyncRelativeTime)
                    : I18n.strings.statusSynced
                parts.push(syncPart)
                parts.push(I18n.language.length > 0
                    ? I18n.trPlural("%1 source", "%1 sources", Core.accounts.count)
                    : "")
                parts.push(I18n.strings.statusUnreadFmt.replace("%1", String(Core.unreadCount)))
                return parts.join(" · ")
            }
            Layout.alignment: Qt.AlignVCenter
        }

        QQC2.Label {
            visible: !Core.syncInProgress && Core.isOnline && Core.urgentUnreadCount > 0
            font.pointSize: ThemeCtrl.smallFontPointSize
            font.weight: Font.DemiBold
            color: statusBar.negativeFg
            text: "· " + I18n.strings.statusUrgentFmt.replace("%1", String(Core.urgentUnreadCount))
            Layout.alignment: Qt.AlignVCenter
        }

        QQC2.Label {
            visible: !Core.syncInProgress && Core.isOnline && Core.failedAccountCount > 0
            font.pointSize: ThemeCtrl.smallFontPointSize
            font.weight: Font.DemiBold
            color: statusBar.negativeFg
            text: "· " + I18n.strings.statusFailedFmt.replace("%1", String(Core.failedAccountCount))
            Layout.alignment: Qt.AlignVCenter
        }

        Item {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
        }

        // ---- Middle-Right Zone: Clickable Keyboard Triage Reference ----
        QQC2.ToolButton {
            id: shortcutsBtn
            flat: true
            icon.name: "configure-shortcuts"
            icon.width: 14
            icon.height: 14
            text: I18n.strings.shortcutsHint
            display: statusBar.width < 960 ? QQC2.AbstractButton.IconOnly : QQC2.AbstractButton.TextBesideIcon
            Accessible.name: I18n.strings.keyboardShortcuts
            font.pointSize: ThemeCtrl.smallFontPointSize
            implicitHeight: 24
            topPadding: 2
            bottomPadding: 2
            leftPadding: 6
            rightPadding: 6
            opacity: hovered ? 1.0 : 0.78
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: I18n.strings.shortcutsTooltip
            onClicked: statusBar.openShortcutsRequested()
        }

        Kirigami.Separator {
            Layout.preferredWidth: 1
            Layout.preferredHeight: 14
            Layout.alignment: Qt.AlignVCenter
        }

        // ---- Right Zone: Multi-Select Toggle + Dolphin Density Segmented Switch ----
        QQC2.AbstractButton {
            id: multiSelectBtn
            readonly property bool active: statusBar.multiSelectMode
            hoverEnabled: true
            implicitHeight: 22
            topPadding: 2
            bottomPadding: 2
            leftPadding: 7
            rightPadding: 8
            Layout.alignment: Qt.AlignVCenter
            Accessible.checkable: true
            Accessible.checked: active
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: I18n.strings.selectTooltip
            onClicked: statusBar.toggleMultiSelectRequested()

            background: Rectangle {
                radius: Kirigami.Units.cornerRadius
                color: multiSelectBtn.active
                    ? Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.28 : 0.18)
                    : (multiSelectBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent")
                border.width: (multiSelectBtn.active || multiSelectBtn.visualFocus) ? 1 : 0
                border.color: multiSelectBtn.visualFocus
                    ? Kirigami.Theme.highlightColor
                    : Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.55 : 0.42)
            }

            contentItem: RowLayout {
                spacing: 5

                Kirigami.Icon {
                    source: "edit-select-all"
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: multiSelectBtn.active ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                }

                QQC2.Label {
                    text: I18n.strings.select
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: multiSelectBtn.active ? Font.DemiBold : Font.Normal
                    color: Kirigami.Theme.textColor
                }
            }
        }

        Kirigami.Separator {
            Layout.preferredWidth: 1
            Layout.preferredHeight: 14
            Layout.alignment: Qt.AlignVCenter
        }

        Rectangle {
            Layout.alignment: Qt.AlignVCenter
            implicitWidth: densityRow.implicitWidth + 4
            implicitHeight: 22
            radius: Kirigami.Units.cornerRadius
            color: Qt.alpha(Kirigami.Theme.textColor, 0.04)
            border.width: 1
            border.color: Kirigami.ColorUtils.linearInterpolation(
                Kirigami.Theme.backgroundColor,
                Kirigami.Theme.textColor,
                ThemeCtrl.isDark ? 0.22 : 0.18
            )

            RowLayout {
                id: densityRow
                anchors.centerIn: parent
                spacing: 2

                QQC2.AbstractButton {
                    id: comfortableBtn
                    readonly property bool active: !statusBar.compactDensity
                    implicitWidth: 26
                    implicitHeight: 18
                    hoverEnabled: true
                    Accessible.role: Accessible.RadioButton
                    Accessible.checkable: true
                    Accessible.checked: active
                    Accessible.name: I18n.strings.comfortableDensity
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.comfortableDensity
                    onClicked: statusBar.setCompactDensityRequested(false)

                    background: Rectangle {
                        radius: Math.max(2, Kirigami.Units.cornerRadius - 2)
                        color: comfortableBtn.active
                            ? Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.30 : 0.22)
                            : (comfortableBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent")
                        border.width: comfortableBtn.visualFocus ? 1 : 0
                        border.color: Kirigami.Theme.highlightColor
                    }

                    contentItem: Item {
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            source: "view-list-details"
                            implicitWidth: 14
                            implicitHeight: 14
                            isMask: true
                            color: comfortableBtn.active ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                        }
                    }
                }

                QQC2.AbstractButton {
                    id: compactBtn
                    readonly property bool active: statusBar.compactDensity
                    implicitWidth: 26
                    implicitHeight: 18
                    hoverEnabled: true
                    Accessible.role: Accessible.RadioButton
                    Accessible.checkable: true
                    Accessible.checked: active
                    Accessible.name: I18n.strings.compactDensity
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.compactDensity
                    onClicked: statusBar.setCompactDensityRequested(true)

                    background: Rectangle {
                        radius: Math.max(2, Kirigami.Units.cornerRadius - 2)
                        color: compactBtn.active
                            ? Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.30 : 0.22)
                            : (compactBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent")
                        border.width: compactBtn.visualFocus ? 1 : 0
                        border.color: Kirigami.Theme.highlightColor
                    }

                    contentItem: Item {
                        Kirigami.Icon {
                            anchors.centerIn: parent
                            source: "view-list-text"
                            implicitWidth: 14
                            implicitHeight: 14
                            isMask: true
                            color: compactBtn.active ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                        }
                    }
                }
            }
        }
    }
}

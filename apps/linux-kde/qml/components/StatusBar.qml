import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Item {
    id: statusBar

    property bool multiSelectMode: false
    property bool compactDensity: false
    property real windowWidth: 0

    signal toggleMultiSelectRequested()
    signal setCompactDensityRequested(bool compact)
    signal openShortcutsRequested()

    implicitHeight: visible ? Math.round(Kirigami.Units.gridUnit * 1.75) : 0

    // Compensate for Kirigami AbstractApplicationWindow's `footer.x = -contentItem.x` binding
    // so the status bar spans edge-to-edge cleanly across the entire window width.
    Rectangle {
        x: -statusBar.x
        y: 0
        width: statusBar.windowWidth > 0 ? statusBar.windowWidth : statusBar.width
        height: statusBar.height

        Kirigami.Theme.colorSet: Kirigami.Theme.Window
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor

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
                color: !Core.isOnline ? Kirigami.Theme.neutralTextColor : Kirigami.Theme.negativeTextColor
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

            QQC2.Label {
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.disabledTextColor
                elide: Text.ElideRight
                text: {
                    if (Core.syncInProgress) {
                        const total = Math.max(Core.syncTotalAccounts, Core.accounts.count)
                        return total > 0
                            ? (I18n.strings.statusSyncing + " " + Core.syncCompletedAccounts + " / " + total + " " + I18n.strings.statusSources + "…")
                            : (I18n.strings.statusSyncing + "…")
                    }
                    if (!Core.isOnline) {
                        return I18n.strings.statusOffline
                    }
                    let parts = []
                    const syncPart = Core.lastSyncRelativeTime.length > 0
                        ? (I18n.strings.statusSynced + " " + Core.lastSyncRelativeTime)
                        : I18n.strings.statusSynced
                    parts.push(syncPart)
                    parts.push(Core.accounts.count + " " + I18n.strings.statusSources)
                    parts.push(Core.unreadCount + " " + I18n.strings.statusUnread)
                    return parts.join(" · ")
                }
                Layout.alignment: Qt.AlignVCenter
            }

            QQC2.Label {
                visible: !Core.syncInProgress && Core.isOnline && Core.urgentUnreadCount > 0
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                font.weight: Font.DemiBold
                color: Kirigami.Theme.negativeTextColor
                text: "· " + Core.urgentUnreadCount + " " + I18n.strings.statusUrgent
                Layout.alignment: Qt.AlignVCenter
            }

            QQC2.Label {
                visible: !Core.syncInProgress && Core.isOnline && Core.failedAccountCount > 0
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                font.weight: Font.DemiBold
                color: Kirigami.Theme.negativeTextColor
                text: "· " + Core.failedAccountCount + " " + I18n.strings.statusFailed
                Layout.alignment: Qt.AlignVCenter
            }

            Item { Layout.fillWidth: true }

            // ---- Middle-Right Zone: Clickable Keyboard Triage Chip ----
            QQC2.ToolButton {
                id: shortcutsBtn
                flat: true
                icon.name: "configure-shortcuts"
                icon.width: 14
                icon.height: 14
                text: I18n.strings.shortcutsHint
                font: Kirigami.Theme.smallFont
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

            // ---- Right Zone: Multi-Select Toggle + Density Segmented Capsule ----
            QQC2.ToolButton {
                id: multiSelectBtn
                flat: !checked
                checkable: true
                checked: statusBar.multiSelectMode
                icon.name: "edit-select-all"
                icon.width: 14
                icon.height: 14
                text: I18n.strings.select
                font: Kirigami.Theme.smallFont
                implicitHeight: 24
                topPadding: 2
                bottomPadding: 2
                leftPadding: 6
                rightPadding: 8
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.selectTooltip
                onClicked: statusBar.toggleMultiSelectRequested()
            }

            Kirigami.Separator {
                Layout.preferredWidth: 1
                Layout.preferredHeight: 14
                Layout.alignment: Qt.AlignVCenter
            }

            // Dolphin-style Compact / Comfortable Density Segmented Capsule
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
                    0.18
                )

                RowLayout {
                    id: densityRow
                    anchors.centerIn: parent
                    spacing: 2

                    QQC2.AbstractButton {
                        id: comfortableBtn
                        implicitWidth: 26
                        implicitHeight: 18
                        checkable: true
                        checked: !statusBar.compactDensity
                        hoverEnabled: true
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.text: I18n.strings.comfortableDensity
                        onClicked: statusBar.setCompactDensityRequested(false)

                        background: Rectangle {
                            radius: Math.max(2, Kirigami.Units.cornerRadius - 2)
                            color: comfortableBtn.checked
                                ? Qt.alpha(Kirigami.Theme.highlightColor, 0.24)
                                : (comfortableBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent")
                        }

                        contentItem: Item {
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                source: "view-list-details"
                                implicitWidth: 14
                                implicitHeight: 14
                                isMask: true
                                color: comfortableBtn.checked ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                            }
                        }
                    }

                    QQC2.AbstractButton {
                        id: compactBtn
                        implicitWidth: 26
                        implicitHeight: 18
                        checkable: true
                        checked: statusBar.compactDensity
                        hoverEnabled: true
                        QQC2.ToolTip.visible: hovered
                        QQC2.ToolTip.text: I18n.strings.compactDensity
                        onClicked: statusBar.setCompactDensityRequested(true)

                        background: Rectangle {
                            radius: Math.max(2, Kirigami.Units.cornerRadius - 2)
                            color: compactBtn.checked
                                ? Qt.alpha(Kirigami.Theme.highlightColor, 0.24)
                                : (compactBtn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.08) : "transparent")
                        }

                        contentItem: Item {
                            Kirigami.Icon {
                                anchors.centerIn: parent
                                source: "view-list-text"
                                implicitWidth: 14
                                implicitHeight: 14
                                isMask: true
                                color: compactBtn.checked ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                            }
                        }
                    }
                }
            }
        }
    }
}

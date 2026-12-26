import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Kirigami.Dialog {
    id: shortcutsDialog

    title: I18n.strings.keyboardShortcuts
    preferredWidth: Kirigami.Units.gridUnit * 28
    standardButtons: Kirigami.Dialog.Close

    readonly property var bindings: [
        { keys: "J / ↓", descKey: "shortcutNext" },
        { keys: "K / ↑", descKey: "shortcutPrev" },
        { keys: "R", descKey: "shortcutMarkRead" },
        { keys: "E", descKey: "shortcutDone" },
        { keys: "O / Enter", descKey: "shortcutOpen" },
        { keys: "X", descKey: "shortcutSelect" },
        { keys: "/ · Ctrl+F", descKey: "shortcutSearch" },
        { keys: "Ctrl+R", descKey: "shortcutRefresh" },
        { keys: "Ctrl+,", descKey: "shortcutSettings" },
        { keys: "?", descKey: "shortcutHelp" },
        { keys: "Esc", descKey: "shortcutEscape" }
    ]

    contentItem: ColumnLayout {
        spacing: Kirigami.Units.largeSpacing

        QQC2.Label {
            id: smallProbe
            visible: false
            font: Kirigami.Theme.smallFont
        }

        QQC2.Label {
            Layout.fillWidth: true
            Layout.topMargin: Kirigami.Units.largeSpacing
            Layout.leftMargin: Kirigami.Units.largeSpacing * 1.5
            Layout.rightMargin: Kirigami.Units.largeSpacing * 1.5
            text: I18n.strings.shortcutsSubtitle
            font: Kirigami.Theme.smallFont
            color: Kirigami.Theme.disabledTextColor
            wrapMode: Text.Wrap
        }

        Rectangle {
            Layout.fillWidth: true
            Layout.leftMargin: Kirigami.Units.largeSpacing * 1.5
            Layout.rightMargin: Kirigami.Units.largeSpacing * 1.5
            Layout.bottomMargin: Kirigami.Units.largeSpacing
            implicitHeight: shortcutRows.implicitHeight + 2
            radius: Kirigami.Units.cornerRadius
            Kirigami.Theme.colorSet: Kirigami.Theme.View
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor
            border.width: 1
            border.color: Kirigami.ColorUtils.linearInterpolation(
                Kirigami.Theme.backgroundColor,
                Kirigami.Theme.textColor,
                0.15
            )

            ColumnLayout {
                id: shortcutRows
                anchors {
                    fill: parent
                    margins: 1
                }
                spacing: 0

                Repeater {
                    model: shortcutsDialog.bindings

                    delegate: ColumnLayout {
                        required property var modelData
                        required property int index
                        Layout.fillWidth: true
                        spacing: 0

                        Kirigami.Separator {
                            visible: index > 0
                            Layout.fillWidth: true
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: Kirigami.Units.largeSpacing * 1.25
                            Layout.rightMargin: Kirigami.Units.largeSpacing * 1.25
                            Layout.topMargin: Kirigami.Units.smallSpacing + 2
                            Layout.bottomMargin: Kirigami.Units.smallSpacing + 2
                            spacing: Kirigami.Units.largeSpacing

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings[modelData.descKey] || modelData.descKey
                                color: Kirigami.Theme.textColor
                            }

                            Rectangle {
                                implicitWidth: keyLbl.implicitWidth + Kirigami.Units.largeSpacing * 1.5
                                implicitHeight: keyLbl.implicitHeight + 4
                                radius: Math.max(3, Kirigami.Units.cornerRadius - 1)
                                color: Qt.alpha(Kirigami.Theme.textColor, 0.07)
                                border.width: 1
                                border.color: Qt.alpha(Kirigami.Theme.textColor, 0.18)

                                QQC2.Label {
                                    id: keyLbl
                                    anchors.centerIn: parent
                                    text: modelData.keys
                                    font.family: Kirigami.Theme.fixedWidthFont.family
                                    font.pointSize: smallProbe.font.pointSize
                                    font.weight: Font.DemiBold
                                    color: Kirigami.Theme.textColor
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

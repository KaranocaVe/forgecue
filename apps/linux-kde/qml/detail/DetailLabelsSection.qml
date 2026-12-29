import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "../components" as Ui

ColumnLayout {
    id: labelsSection

    property var item: ({})
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor

    readonly property bool hasContent: Boolean(
        (item.labels && item.labels.length > 0)
        || (item.milestoneTitle || "").length > 0
        || (item.reactions && item.reactions.length > 0)
    )

    visible: hasContent
    Layout.fillWidth: true
    spacing: 0

    Kirigami.Separator {
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        Layout.topMargin: 14
        Layout.bottomMargin: 14
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Kirigami.Icon {
                source: "tag"
                implicitWidth: 15
                implicitHeight: 15
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }

            Kirigami.Heading {
                text: I18n.strings.labelsTitle
                level: 4
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }
        }

        Flow {
            Layout.fillWidth: true
            visible: Boolean(labelsSection.item.labels && labelsSection.item.labels.length > 0)
            spacing: 8

            Repeater {
                model: labelsSection.item.labels || []

                delegate: Ui.FlatLabelTag {
                    required property var modelData
                    text: modelData.name || ""
                    colorHex: modelData.colorHex || "3daee9"
                    textColor: labelsSection.fgText
                }
            }
        }

        // Milestone + Borderless NeoChat Reactions (consumes Core's reaction.emoji directly)
        Flow {
            visible: (labelsSection.item.milestoneTitle || "").length > 0
                || Boolean(labelsSection.item.reactions && labelsSection.item.reactions.length > 0)
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: 10

            Row {
                visible: (labelsSection.item.milestoneTitle || "").length > 0
                spacing: 6
                height: 22

                Kirigami.Icon {
                    source: "flag"
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.strings.milestone + ":"
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: labelsSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: labelsSection.item.milestoneTitle || ""
                    textFormat: Text.PlainText
                    font.weight: Font.DemiBold
                    color: labelsSection.fgText
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Repeater {
                model: labelsSection.item.reactions || []

                delegate: Rectangle {
                    required property var modelData
                    implicitWidth: reactRow.implicitWidth + 12
                    implicitHeight: 22
                    radius: 11
                    border.width: 0
                    color: Qt.alpha(labelsSection.fgText, ThemeCtrl.isDark ? 0.08 : 0.06)

                    RowLayout {
                        id: reactRow
                        anchors.centerIn: parent
                        spacing: 4

                        QQC2.Label {
                            visible: (modelData.emoji || "").length > 0
                            text: modelData.emoji || ""
                            textFormat: Text.PlainText
                            font.pointSize: ThemeCtrl.smallFontPointSize
                        }

                        QQC2.Label {
                            text: String(modelData.count || 0)
                            textFormat: Text.PlainText
                            font.pointSize: ThemeCtrl.smallFontPointSize
                            color: labelsSection.fgText
                        }
                    }
                }
            }
        }
    }
}

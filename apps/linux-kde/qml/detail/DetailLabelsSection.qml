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

    // Map reaction content slugs to crisp monochrome Breeze 6 icons so reactions NEVER
    // render missing-font tofu □ rectangles on Linux systems without color emoji fonts.
    function reactionIconName(content) {
        switch (String(content || "").trim().toLowerCase()) {
        case "thumbs_up":
        case "+1":
            return "go-up"
        case "thumbs_down":
        case "-1":
            return "go-down"
        case "heart":
            return "emblem-favorite-symbolic"
        case "hooray":
            return "favorite"
        case "rocket":
            return "arrow-up-double"
        case "eyes":
            return "view-visible"
        case "laugh":
            return "dialog-messages"
        case "confused":
            return "help-about-symbolic"
        default:
            return "favorite"
        }
    }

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
            id: labelsFlow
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
                    maxWidth: Math.max(120, labelsFlow.width)
                }
            }
        }

        // Milestone + Borderless NeoChat Reactions (crisp Breeze icons, zero emoji tofu)
        Flow {
            id: milestoneFlow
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
                    id: milestonePrefixLbl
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
                    width: Math.min(
                        implicitWidth,
                        Math.max(100, milestoneFlow.width - milestonePrefixLbl.implicitWidth - 34)
                    )
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Repeater {
                model: labelsSection.item.reactions || []

                delegate: Rectangle {
                    required property var modelData
                    implicitWidth: reactRow.implicitWidth + 14
                    implicitHeight: 22
                    radius: 11
                    border.width: 0
                    color: Qt.alpha(labelsSection.fgText, ThemeCtrl.isDark ? 0.08 : 0.06)

                    RowLayout {
                        id: reactRow
                        anchors.centerIn: parent
                        spacing: 4

                        Kirigami.Icon {
                            source: labelsSection.reactionIconName(modelData.content || "")
                            fallback: "favorite"
                            implicitWidth: 12
                            implicitHeight: 12
                            isMask: true
                            color: labelsSection.fgMuted
                            Layout.alignment: Qt.AlignVCenter
                        }

                        QQC2.Label {
                            text: String(modelData.count || 0)
                            textFormat: Text.PlainText
                            font.pointSize: ThemeCtrl.smallFontPointSize
                            font.weight: Font.Medium
                            color: labelsSection.fgText
                            Layout.alignment: Qt.AlignVCenter
                        }
                    }
                }
            }
        }
    }
}

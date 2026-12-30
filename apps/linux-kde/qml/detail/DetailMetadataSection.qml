import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "../components" as Ui

ColumnLayout {
    id: metadataSection

    property var item: ({})
    property string doneSemantics: "none"
    property int specLabelWidth: 136
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor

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
        Layout.bottomMargin: 20
        spacing: 10

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Kirigami.Icon {
                source: "help-about-symbolic"
                implicitWidth: 15
                implicitHeight: 15
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }

            Kirigami.Heading {
                text: I18n.strings.details
                level: 4
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }
        }

        GridLayout {
            Layout.fillWidth: true
            columns: 2
            columnSpacing: 14
            rowSpacing: 7

            QQC2.Label {
                text: I18n.strings.repositoryLabel
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                Layout.topMargin: 1
            }
            Kirigami.SelectableLabel {
                text: (metadataSection.item.displayContainerName || metadataSection.item.repoFullName || "") || "—"
                textFormat: Text.PlainText
                wrapMode: Text.WrapAnywhere
                Layout.fillWidth: true
                color: metadataSection.fgText
            }

            QQC2.Label {
                text: I18n.strings.sourceLabel
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                Ui.ProviderIcon {
                    forge: metadataSection.item.forge || ""
                    size: 14
                    color: metadataSection.fgMuted
                    Layout.alignment: Qt.AlignVCenter
                }

                QQC2.Label {
                    text: I18n.localizePlatform(
                        metadataSection.item.accountPlatform || metadataSection.item.forge || "—",
                        I18n.language
                    ) + (metadataSection.item.accountLogin ? (" (" + metadataSection.item.accountLogin + ")") : "")
                    textFormat: Text.PlainText
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                    color: metadataSection.fgText
                }
            }

            QQC2.Label {
                text: I18n.strings.reasonLabel
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
            }
            QQC2.Label {
                text: I18n.localizeReason(metadataSection.item.reason || "", I18n.language) || "—"
                textFormat: Text.PlainText
                Layout.fillWidth: true
                color: metadataSection.fgText
            }

            QQC2.Label {
                visible: (metadataSection.item.linkedIssuesCount || 0) > 0
                text: I18n.strings.linkedIssues
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
            }
            QQC2.Label {
                visible: (metadataSection.item.linkedIssuesCount || 0) > 0
                text: I18n.language.length > 0
                    ? I18n.trPlural("%1 linked issue", "%1 linked issues", metadataSection.item.linkedIssuesCount || 0)
                    : ""
                textFormat: Text.PlainText
                Layout.fillWidth: true
                color: metadataSection.fgText
            }

            QQC2.Label {
                text: I18n.strings.readStateLabel
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
            }
            RowLayout {
                Layout.fillWidth: true
                spacing: 6

                QQC2.Label {
                    Layout.fillWidth: true
                    text: metadataSection.item.readStateOwnership === "local_watermark"
                        ? I18n.strings.readStateLocalWatermark
                        : I18n.strings.readStateServer
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    color: metadataSection.fgText
                }

                Kirigami.ContextualHelpButton {
                    visible: metadataSection.item.readStateOwnership === "local_watermark"
                    toolTipText: I18n.strings.localWatermarkHint
                }
            }

            QQC2.Label {
                text: I18n.strings.availableActions
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: metadataSection.fgMuted
                horizontalAlignment: Text.AlignLeft
                elide: Text.ElideRight
                Layout.preferredWidth: metadataSection.specLabelWidth
                Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                Layout.topMargin: 2
            }
            QQC2.Label {
                text: I18n.localizeDoneSemantics(metadataSection.doneSemantics, I18n.language)
                    + (metadataSection.item.canResolve ? (" · " + I18n.strings.remoteResolveCap) : "")
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                Layout.fillWidth: true
                color: metadataSection.fgText
            }
        }
    }
}

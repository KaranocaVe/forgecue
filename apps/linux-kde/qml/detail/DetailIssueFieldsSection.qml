import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: fieldsSection

    property var item: ({})
    property int specLabelWidth: 136
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor

    readonly property var issueFields: item.issueFields || []
    readonly property int subIssuesCompletedClamped: Math.max(0, item.subIssuesCompleted || 0)
    readonly property bool hasContent: Boolean(
        issueFields.length > 0
        || (item.subIssuesTotal || 0) > 0
        || (item.issueStatusName || "").length > 0
    )

    readonly property string sectionTitle: {
        const cat = String(item.sourceCategory || "").toLowerCase()
        const fg = String(item.forge || "").toLowerCase()
        if (cat === "observability" || fg === "sentry") return I18n.strings.alertDetailsTitle
        if (cat === "push_relay" || fg === "gotify" || fg === "ntfy") return I18n.strings.messageDetailsTitle
        return I18n.strings.issueFieldsTitle
    }
    readonly property string sectionIcon: {
        const cat = String(item.sourceCategory || "").toLowerCase()
        const fg = String(item.forge || "").toLowerCase()
        if (cat === "observability" || fg === "sentry") return "dialog-warning"
        if (cat === "push_relay" || fg === "gotify" || fg === "ntfy") return "notifications-symbolic"
        return "view-pim-tasks"
    }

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
                source: fieldsSection.sectionIcon
                implicitWidth: 15
                implicitHeight: 15
                isMask: true
                color: fieldsSection.fgMuted
            }

            Kirigami.Heading {
                text: fieldsSection.sectionTitle
                level: 4
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }

            QQC2.Label {
                visible: (fieldsSection.item.issueStatusName || "").length > 0
                text: fieldsSection.item.issueStatusName || ""
                textFormat: Text.PlainText
                font.pointSize: ThemeCtrl.smallFontPointSize
                font.weight: Font.DemiBold
                color: Kirigami.Theme.linkColor
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: fieldsSection.issueFields.length > 0
            spacing: 6

            Repeater {
                model: fieldsSection.issueFields

                delegate: RowLayout {
                    required property var modelData
                    Layout.fillWidth: true
                    spacing: 14

                    QQC2.Label {
                        Layout.preferredWidth: fieldsSection.specLabelWidth
                        Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                        horizontalAlignment: Text.AlignLeft
                        elide: Text.ElideRight
                        text: I18n.localizeIssueFieldName(modelData.name || "", I18n.language)
                        textFormat: Text.PlainText
                        font.pointSize: ThemeCtrl.smallFontPointSize
                        color: fieldsSection.fgMuted
                    }

                    Kirigami.SelectableLabel {
                        Layout.fillWidth: true
                        text: modelData.value || ""
                        textFormat: Text.PlainText
                        wrapMode: Text.Wrap
                        color: fieldsSection.fgText
                    }
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            visible: (fieldsSection.item.subIssuesTotal || 0) > 0
            spacing: 4

            QQC2.Label {
                text: I18n.strings.subIssuesProgress
                    .replace("%1", String(fieldsSection.subIssuesCompletedClamped))
                    .replace("%2", String(fieldsSection.item.subIssuesTotal || 0))
                textFormat: Text.PlainText
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: fieldsSection.fgMuted
            }

            QQC2.ProgressBar {
                Layout.fillWidth: true
                from: 0
                to: Math.max(1, fieldsSection.item.subIssuesTotal || 1)
                value: fieldsSection.subIssuesCompletedClamped
            }
        }
    }
}

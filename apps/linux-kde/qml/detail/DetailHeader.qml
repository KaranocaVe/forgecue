import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import "../components" as Ui

ColumnLayout {
    id: headerSection

    property var item: ({})
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor
    property color negativeFg: Kirigami.Theme.negativeTextColor

    readonly property string excerptText: String(item.excerpt || "")
    readonly property string actorLabel: String(item.displayActorLabel || "")

    Layout.fillWidth: true
    spacing: 0

    function avatarColor(seed) {
        const lightPalette = [
            "#1d6fa5", "#217a4b", "#8e44ad", "#b45309",
            "#c0392b", "#0e7490", "#4f46e5", "#9d174d"
        ]
        const darkPalette = [
            "#7dd3fc", "#6ee7b7", "#d8b4fe", "#fcd34d",
            "#fca5a5", "#67e8f9", "#a5b4fc", "#f9a8d4"
        ]
        const palette = ThemeCtrl.isDark ? darkPalette : lightPalette
        return palette[Core.avatarPaletteIndex(String(seed || "F"), palette.length)]
    }

    function toneColor(tone) {
        switch (tone) {
        case "critical": return headerSection.negativeFg
        case "warning": return Kirigami.Theme.neutralTextColor
        case "positive":
        case "merged": return Kirigami.Theme.positiveTextColor
        case "accent": return Kirigami.Theme.linkColor
        default: return Kirigami.Theme.disabledTextColor
        }
    }

    function stateIcon(tone) {
        switch (tone) {
        case "positive":
        case "merged":
            return "checkmark-symbolic"
        case "critical":
            return "window-close-symbolic"
        case "warning":
            return "chronometer"
        default:
            return ""
        }
    }

    ColumnLayout {
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        Layout.topMargin: 20
        Layout.bottomMargin: 16
        spacing: 10

        Kirigami.Heading {
            Layout.fillWidth: true
            text: headerSection.item.title || ""
            textFormat: Text.PlainText
            level: 2
            type: Kirigami.Heading.Primary
            font.weight: Font.Bold
            wrapMode: Text.Wrap
            lineHeight: 1.22
        }

        // Single Quiet Inline Metadata Strip
        Flow {
            Layout.fillWidth: true
            spacing: 12

            Row {
                visible: (headerSection.item.accountPlatform || headerSection.item.forge || "").length > 0
                spacing: 5

                Ui.ProviderIcon {
                    forge: headerSection.item.forge || ""
                    size: 14
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.localizePlatform(
                        headerSection.item.accountPlatform || headerSection.item.forge || "",
                        I18n.language
                    )
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            QQC2.Label {
                visible: (headerSection.item.identifier || "").length > 0
                text: headerSection.item.identifier || ""
                textFormat: Text.PlainText
                font.family: ThemeCtrl.fixedFont.family
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: headerSection.fgMuted
            }

            Row {
                visible: (headerSection.item.state || "").length > 0
                spacing: 5
                readonly property string effectiveStateTone: headerSection.item.stateTone || "neutral"
                readonly property color resolvedStateColor: headerSection.toneColor(effectiveStateTone)
                readonly property string resolvedStateIcon: headerSection.stateIcon(effectiveStateTone)

                Rectangle {
                    visible: parent.resolvedStateIcon.length === 0
                    width: 7
                    height: 7
                    radius: 3.5
                    color: parent.resolvedStateColor
                    anchors.verticalCenter: parent.verticalCenter
                }

                Kirigami.Icon {
                    visible: parent.resolvedStateIcon.length > 0
                    source: parent.resolvedStateIcon
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: parent.resolvedStateColor
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.localizeState(headerSection.item.state || "", I18n.language)
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: parent.resolvedStateColor
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Row {
                visible: headerSection.item.urgency === "urgent" || headerSection.item.urgency === "high"
                spacing: 4
                readonly property color resolvedUrgencyColor: headerSection.toneColor(
                    headerSection.item.urgencyTone || (headerSection.item.urgency === "urgent" ? "critical" : "warning")
                )

                Kirigami.Icon {
                    source: headerSection.item.urgency === "urgent" ? "error-symbolic" : "security-medium"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: parent.resolvedUrgencyColor
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: headerSection.item.urgency === "urgent"
                        ? I18n.strings.urgent
                        : I18n.strings.highPriority
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: headerSection.item.urgency === "urgent" ? Font.DemiBold : Font.Medium
                    color: parent.resolvedUrgencyColor
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Row {
                visible: Boolean(headerSection.item.isStacked) && (headerSection.item.stackDepth || 0) > 1
                spacing: 4

                Kirigami.Icon {
                    source: "vcs-branch"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.strings.stackLabel + " " + (headerSection.item.stackPosition || 1) + " / " + (headerSection.item.stackDepth || 1)
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }

        // Author & Context Strip (consumes Core's displayActorLabel directly)
        Flow {
            Layout.fillWidth: true
            Layout.topMargin: 2
            spacing: 12

            Row {
                id: authorAvatarRow
                spacing: 8
                height: 26

                readonly property string ownerLogin: headerSection.item.repoOwnerLogin || ""
                readonly property string platformFallback: I18n.localizePlatform(
                    headerSection.item.accountPlatform || headerSection.item.forge || "",
                    I18n.language
                )
                readonly property string avatarUrl: headerSection.item.actorAvatarUrl
                    || headerSection.item.repoOwnerAvatarUrl
                    || ""
                readonly property string avatarSeed: headerSection.item.actorName
                    || headerSection.actorLabel
                    || ownerLogin
                    || platformFallback
                    || "F"
                readonly property color resolvedAvatarColor: headerSection.avatarColor(
                    headerSection.item.actorLogin || avatarSeed
                )
                readonly property bool isHostAvatar: avatarUrl.length === 0
                    && Core.isNetworkHostLabel(avatarSeed)

                Rectangle {
                    visible: authorAvatarRow.isHostAvatar
                    width: 26
                    height: 26
                    radius: 13
                    color: Qt.alpha(authorAvatarRow.resolvedAvatarColor, ThemeCtrl.isDark ? 0.24 : 0.16)
                    anchors.verticalCenter: parent.verticalCenter

                    Kirigami.Icon {
                        anchors.centerIn: parent
                        source: "network-server-symbolic"
                        fallback: "computer-symbolic"
                        implicitWidth: 14
                        implicitHeight: 14
                        isMask: true
                        color: authorAvatarRow.resolvedAvatarColor
                    }
                }

                Components.Avatar {
                    visible: !authorAvatarRow.isHostAvatar
                    name: authorAvatarRow.avatarSeed
                    source: authorAvatarRow.avatarUrl
                    color: authorAvatarRow.resolvedAvatarColor
                    implicitWidth: 26
                    implicitHeight: 26
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: (headerSection.item.actorName
                        || headerSection.actorLabel
                        || authorAvatarRow.ownerLogin
                        || authorAvatarRow.platformFallback)
                        || ""
                    textFormat: Text.PlainText
                    font.weight: Font.DemiBold
                    color: headerSection.fgText
                    width: Math.min(implicitWidth, Math.max(120, headerSection.width - 96))
                    elide: Text.ElideRight
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            QQC2.Label {
                visible: Boolean(headerSection.item.actorName
                    && headerSection.actorLabel.length > 0
                    && headerSection.actorLabel !== headerSection.item.actorName)
                text: headerSection.actorLabel
                textFormat: Text.PlainText
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: headerSection.fgMuted
                width: Math.min(implicitWidth, Math.max(100, headerSection.width - 64))
                elide: Text.ElideRight
                height: 26
                verticalAlignment: Text.AlignVCenter
            }

            QQC2.Label {
                visible: Boolean(headerSection.item.actorIsBot)
                text: I18n.strings.botLabel
                textFormat: Text.PlainText
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: headerSection.fgMuted
                height: 26
                verticalAlignment: Text.AlignVCenter
            }

            Row {
                visible: (headerSection.item.relativeTime || "").length > 0
                spacing: 4
                height: 26

                Kirigami.Icon {
                    source: "chronometer"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: headerSection.item.relativeTime || ""
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Row {
                visible: (headerSection.item.commentCount || 0) > 0
                spacing: 4
                height: 26

                Kirigami.Icon {
                    source: "dialog-messages"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.language.length > 0
                        ? I18n.trPlural("%1 comment", "%1 comments", headerSection.item.commentCount || 0)
                        : ""
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Row {
                visible: (headerSection.item.linkedIssuesCount || 0) > 0
                spacing: 4
                height: 26

                Kirigami.Icon {
                    source: "link"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: I18n.language.length > 0
                        ? I18n.trPlural("%1 linked issue", "%1 linked issues", headerSection.item.linkedIssuesCount || 0)
                        : ""
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: headerSection.fgMuted
                    anchors.verticalCenter: parent.verticalCenter
                }
            }
        }
    }

    // Optional Excerpt / Prose Body directly from Core
    Kirigami.Separator {
        visible: headerSection.excerptText.length > 0
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
    }

    Kirigami.SelectableLabel {
        visible: headerSection.excerptText.length > 0
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
        Layout.topMargin: 14
        Layout.bottomMargin: 14
        text: headerSection.excerptText
        wrapMode: Text.WordWrap
        textFormat: Text.PlainText
        color: headerSection.fgText
    }
}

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

    function isNetworkHostLabel(value) {
        const raw = String(value || "").trim().toLowerCase()
        if (raw.length === 0) return false
        const stripped = raw.replace(/^https?:\/\//, "").split("/")[0].replace(/^\[|\]$/g, "")
        const hostOnly = (stripped.indexOf(":") !== -1 && stripped.indexOf(".") !== -1)
            ? stripped.split(":")[0]
            : stripped
        if (hostOnly === "localhost") return true
        if (/^\d{1,3}(\.\d{1,3}){3}$/.test(hostOnly)) return true
        if (hostOnly.indexOf(":") !== -1 && /^[0-9a-f:]+$/i.test(hostOnly)) return true
        return false
    }

    function avatarColor(seed) {
        const s = String(seed || "F")
        let h = 5381
        for (let i = 0; i < s.length; ++i) {
            h = (((h << 5) + h) + s.charCodeAt(i)) | 0
        }
        const lightPalette = [
            "#1d6fa5", "#217a4b", "#8e44ad", "#b45309",
            "#c0392b", "#0e7490", "#4f46e5", "#9d174d"
        ]
        const darkPalette = [
            "#7dd3fc", "#6ee7b7", "#d8b4fe", "#fcd34d",
            "#fca5a5", "#67e8f9", "#a5b4fc", "#f9a8d4"
        ]
        const palette = ThemeCtrl.isDark ? darkPalette : lightPalette
        return palette[(h >>> 0) % palette.length]
    }

    function stateColor(state) {
        switch (state) {
        case "merged":
        case "completed":
        case "resolved":
        case "success":
            return Kirigami.Theme.positiveTextColor
        case "failure":
        case "action_required":
        case "cancelled":
        case "timed_out":
            return headerSection.negativeFg
        case "open":
        case "reopened":
            return Kirigami.Theme.linkColor
        case "draft":
        case "pending":
        case "in_progress":
            return Kirigami.Theme.neutralTextColor
        default:
            return Kirigami.Theme.disabledTextColor
        }
    }

    function stateIcon(state) {
        switch (state) {
        case "merged":
        case "completed":
        case "resolved":
        case "success":
            return "checkmark-symbolic"
        case "failure":
        case "action_required":
        case "cancelled":
        case "timed_out":
            return "window-close-symbolic"
        case "draft":
        case "pending":
        case "in_progress":
            return "chronometer"
        default:
            return ""
        }
    }

    function stateLabel(state) {
        switch (state) {
        case "open":
        case "reopened": return I18n.strings.stateOpen
        case "merged": return I18n.strings.stateMerged
        case "closed": return I18n.strings.stateClosed
        case "completed": return I18n.strings.stateCompleted
        case "resolved": return I18n.strings.stateResolved
        case "success": return I18n.strings.stateSuccess
        case "failure": return I18n.strings.stateFailure
        case "action_required": return I18n.strings.stateActionRequired
        case "cancelled": return I18n.strings.stateCancelled
        case "timed_out": return I18n.strings.stateTimedOut
        case "draft": return I18n.strings.stateDraft
        case "pending":
        case "in_progress": return I18n.strings.statePending
        default: {
            if (!state) return ""
            const clean = state.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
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

                Rectangle {
                    visible: headerSection.stateIcon(headerSection.item.state || "").length === 0
                    width: 7
                    height: 7
                    radius: 3.5
                    color: headerSection.stateColor(headerSection.item.state || "")
                    anchors.verticalCenter: parent.verticalCenter
                }

                Kirigami.Icon {
                    visible: headerSection.stateIcon(headerSection.item.state || "").length > 0
                    source: headerSection.stateIcon(headerSection.item.state || "")
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.stateColor(headerSection.item.state || "")
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: headerSection.stateLabel(headerSection.item.state || "")
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: headerSection.stateColor(headerSection.item.state || "")
                    anchors.verticalCenter: parent.verticalCenter
                }
            }

            Row {
                visible: headerSection.item.urgency === "urgent" || headerSection.item.urgency === "high"
                spacing: 4

                Kirigami.Icon {
                    source: headerSection.item.urgency === "urgent" ? "error-symbolic" : "security-medium"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: headerSection.item.urgency === "urgent"
                        ? headerSection.negativeFg
                        : Kirigami.Theme.neutralTextColor
                    anchors.verticalCenter: parent.verticalCenter
                }

                QQC2.Label {
                    text: headerSection.item.urgency === "urgent"
                        ? I18n.strings.urgent
                        : I18n.strings.highPriority
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: headerSection.item.urgency === "urgent" ? Font.DemiBold : Font.Medium
                    color: headerSection.item.urgency === "urgent"
                        ? headerSection.negativeFg
                        : Kirigami.Theme.neutralTextColor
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
                    && headerSection.isNetworkHostLabel(avatarSeed)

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

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components

ColumnLayout {
    id: reviewersSection

    property var item: ({})
    property bool isWideLayout: true
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor
    property color negativeFg: Kirigami.Theme.negativeTextColor
    property color subtleRuleColor: Kirigami.Theme.disabledTextColor

    readonly property bool hasReviewers: Boolean(
        (item.reviewers && item.reviewers.length > 0)
        || (item.reviewDecision || "").length > 0
    )

    visible: hasReviewers
    Layout.fillWidth: true
    spacing: 0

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

    function reviewerColor(state) {
        switch (state) {
        case "approved": return Kirigami.Theme.positiveTextColor
        case "changes_requested": return reviewersSection.negativeFg
        case "commented": return Kirigami.Theme.linkColor
        case "dismissed": return Kirigami.Theme.disabledTextColor
        default: return Kirigami.Theme.neutralTextColor
        }
    }

    function reviewerIcon(state) {
        switch (state) {
        case "approved": return "checkmark-symbolic"
        case "changes_requested": return "window-close-symbolic"
        case "commented": return "dialog-messages"
        case "dismissed": return "dialog-cancel"
        default: return "chronometer"
        }
    }

    function reviewerLabel(state) {
        switch (state) {
        case "approved": return I18n.strings.reviewerApproved
        case "changes_requested": return I18n.strings.reviewerChangesRequested
        case "commented": return I18n.strings.reviewerCommented
        case "dismissed": return I18n.strings.reviewerDismissed
        default: return I18n.strings.reviewerPending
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
        spacing: 8

        RowLayout {
            Layout.fillWidth: true
            spacing: 8

            Kirigami.Icon {
                source: "vcs-merge-request"
                implicitWidth: 15
                implicitHeight: 15
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }

            Kirigami.Heading {
                text: I18n.strings.reviewers
                level: 4
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }

            RowLayout {
                visible: (reviewersSection.item.reviewDecision || "").length > 0
                spacing: 5

                Kirigami.Icon {
                    source: reviewersSection.reviewerIcon(reviewersSection.item.reviewDecision || "")
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: reviewersSection.reviewerColor(reviewersSection.item.reviewDecision || "")
                }

                QQC2.Label {
                    text: reviewersSection.reviewerLabel(reviewersSection.item.reviewDecision || "")
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: reviewersSection.reviewerColor(reviewersSection.item.reviewDecision || "")
                }
            }
        }

        ColumnLayout {
            Layout.fillWidth: true
            spacing: 0

            Repeater {
                model: reviewersSection.item.reviewers || []

                delegate: ColumnLayout {
                    required property var modelData
                    required property int index
                    readonly property bool hasUnresolved: (modelData.totalThreads || 0) > (modelData.resolvedThreads || 0)
                    readonly property string revState: modelData.state || "pending"

                    Layout.fillWidth: true
                    spacing: 0

                    Rectangle {
                        visible: index > 0
                        Layout.fillWidth: true
                        Layout.preferredHeight: 1
                        color: reviewersSection.subtleRuleColor
                        opacity: 0.65
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        Layout.topMargin: 6
                        Layout.bottomMargin: 6
                        spacing: 10

                        Components.Avatar {
                            name: modelData.user || "?"
                            color: reviewersSection.avatarColor(modelData.user || "?")
                            implicitWidth: 22
                            implicitHeight: 22
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            Layout.minimumWidth: 60
                            text: "@" + (modelData.user || "")
                            textFormat: Text.PlainText
                            elide: Text.ElideRight
                            font.weight: Font.Medium
                            color: reviewersSection.fgText
                        }

                        RowLayout {
                            visible: (modelData.totalThreads || 0) > 0
                            spacing: 4

                            Kirigami.Icon {
                                source: "dialog-messages"
                                implicitWidth: 13
                                implicitHeight: 13
                                isMask: true
                                color: hasUnresolved ? Kirigami.Theme.neutralTextColor : reviewersSection.fgMuted
                            }

                            QQC2.Label {
                                text: I18n.language.length > 0
                                    ? I18n.trPluralRatio(
                                        "%1/%2 thread",
                                        "%1/%2 threads",
                                        modelData.resolvedThreads || 0,
                                        modelData.totalThreads || 0
                                    )
                                    : ""
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: hasUnresolved ? Kirigami.Theme.neutralTextColor : reviewersSection.fgMuted
                            }
                        }

                        RowLayout {
                            Layout.minimumWidth: reviewersSection.width >= 440 ? 116 : 0
                            Layout.maximumWidth: Math.max(96, Math.round(reviewersSection.width * 0.42))
                            spacing: 5

                            Item {
                                visible: reviewersSection.width >= 440
                                Layout.fillWidth: true
                            }

                            Kirigami.Icon {
                                source: reviewersSection.reviewerIcon(revState)
                                implicitWidth: 14
                                implicitHeight: 14
                                isMask: true
                                color: reviewersSection.reviewerColor(revState)
                            }

                            QQC2.Label {
                                Layout.maximumWidth: Math.max(76, Math.round(reviewersSection.width * 0.36))
                                elide: Text.ElideRight
                                text: reviewersSection.reviewerLabel(revState)
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: revState === "changes_requested" ? Font.DemiBold : Font.Medium
                                color: reviewersSection.reviewerColor(revState)
                            }
                        }
                    }
                }
            }
        }
    }
}

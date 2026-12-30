import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

ColumnLayout {
    id: checksSection

    property var item: ({})
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor
    property color negativeFg: Kirigami.Theme.negativeTextColor

    readonly property bool hasChecks: (item.checksTotal || 0) > 0 || (item.checksStatus || "").length > 0
    readonly property int checksPending: Math.max(
        0,
        (item.checksTotal || 0) - (item.checksPassed || 0) - (item.checksFailed || 0)
    )

    visible: hasChecks
    Layout.fillWidth: true
    spacing: 0

    function checkStateLabel(state) {
        switch (state) {
        case "success": return I18n.strings.stateSuccess
        case "failure": return I18n.strings.stateFailure
        case "action_required": return I18n.strings.stateActionRequired
        case "cancelled": return I18n.strings.stateCancelled
        case "timed_out": return I18n.strings.stateTimedOut
        case "pending":
        case "in_progress": return I18n.strings.statePending
        default: {
            if (!state) return I18n.strings.statePending
            const clean = state.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
        }
    }

    function isFailureStatus(status) {
        return status === "failure"
            || status === "action_required"
            || status === "cancelled"
            || status === "timed_out"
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
                source: "run-build"
                implicitWidth: 15
                implicitHeight: 15
                isMask: true
                color: Kirigami.Theme.disabledTextColor
            }

            Kirigami.Heading {
                text: I18n.strings.ciChecks
                level: 4
                font.weight: Font.DemiBold
                Layout.fillWidth: true
            }

            RowLayout {
                spacing: 4

                Kirigami.Icon {
                    source: checksSection.isFailureStatus(checksSection.item.checksStatus || "")
                        ? "window-close-symbolic"
                        : (checksSection.item.checksStatus === "success" ? "checkmark-symbolic" : "chronometer")
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: checksSection.isFailureStatus(checksSection.item.checksStatus || "")
                        ? checksSection.negativeFg
                        : (checksSection.item.checksStatus === "success"
                            ? Kirigami.Theme.positiveTextColor
                            : Kirigami.Theme.neutralTextColor)
                }

                QQC2.Label {
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: checksSection.isFailureStatus(checksSection.item.checksStatus || "")
                        ? checksSection.negativeFg
                        : (checksSection.item.checksStatus === "success"
                            ? Kirigami.Theme.positiveTextColor
                            : Kirigami.Theme.neutralTextColor)
                    text: {
                        const total = checksSection.item.checksTotal || 0
                        const passed = checksSection.item.checksPassed || 0
                        const failed = checksSection.item.checksFailed || 0
                        if (total > 0) {
                            const ratio = I18n.strings.checksPassedRatioFmt
                                .replace("%1", String(passed))
                                .replace("%2", String(total))
                            if (failed > 0 && I18n.language.length > 0) {
                                return ratio + " · " + I18n.trPluralCtx("CI checks status", "%1 failed", "%1 failed", failed)
                            }
                            return ratio
                        }
                        return checksSection.checkStateLabel(checksSection.item.checksStatus || "pending")
                    }
                }
            }
        }

        Rectangle {
            id: progressTrack
            Layout.fillWidth: true
            implicitHeight: 6
            radius: 3
            color: Qt.alpha(Kirigami.Theme.textColor, 0.10)
            clip: true

            readonly property int totalChecks: checksSection.item.checksTotal || 0
            readonly property int passedWidth: totalChecks > 0
                ? Math.round(width * ((checksSection.item.checksPassed || 0) / totalChecks))
                : 0
            readonly property int failedWidth: totalChecks > 0
                ? Math.round(width * ((checksSection.item.checksFailed || 0) / totalChecks))
                : 0

            // Rollup-only status fill when checksTotal <= 0 but checksStatus is reported
            Rectangle {
                visible: progressTrack.totalChecks <= 0
                anchors.fill: parent
                radius: parent.radius
                color: checksSection.isFailureStatus(checksSection.item.checksStatus || "")
                    ? checksSection.negativeFg
                    : (checksSection.item.checksStatus === "success"
                        ? Kirigami.Theme.positiveTextColor
                        : Qt.alpha(Kirigami.Theme.neutralTextColor, 0.55))
            }

            // Rounded passed segment
            Rectangle {
                visible: progressTrack.totalChecks > 0 && progressTrack.passedWidth > 0
                x: 0
                width: progressTrack.passedWidth
                height: parent.height
                radius: parent.radius
                color: Kirigami.Theme.positiveTextColor
            }

            // Square off inner right corner of passed segment when immediately followed by failed segment
            Rectangle {
                visible: progressTrack.totalChecks > 0
                    && progressTrack.passedWidth >= progressTrack.radius
                    && progressTrack.failedWidth > 0
                x: progressTrack.passedWidth - progressTrack.radius
                width: progressTrack.radius
                height: parent.height
                color: Kirigami.Theme.positiveTextColor
            }

            // Rounded failed segment
            Rectangle {
                visible: progressTrack.totalChecks > 0 && progressTrack.failedWidth > 0
                x: progressTrack.passedWidth
                width: progressTrack.failedWidth
                height: parent.height
                radius: parent.radius
                color: checksSection.negativeFg
            }

            // Square off inner left corner of failed segment when immediately preceded by passed segment
            Rectangle {
                visible: progressTrack.totalChecks > 0
                    && progressTrack.passedWidth > 0
                    && progressTrack.failedWidth >= progressTrack.radius
                x: progressTrack.passedWidth
                width: progressTrack.radius
                height: parent.height
                color: checksSection.negativeFg
            }
        }

        RowLayout {
            visible: (checksSection.item.checksTotal || 0) > 0
            Layout.fillWidth: true
            spacing: Kirigami.Units.largeSpacing

            RowLayout {
                spacing: 4
                Kirigami.Icon {
                    source: "checkmark-symbolic"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: Kirigami.Theme.positiveTextColor
                }
                QQC2.Label {
                    text: I18n.language.length > 0
                        ? I18n.trPlural("%1 passed", "%1 passed", checksSection.item.checksPassed || 0)
                        : ""
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: checksSection.fgText
                }
            }

            RowLayout {
                visible: (checksSection.item.checksFailed || 0) > 0
                spacing: 4
                Kirigami.Icon {
                    source: "window-close-symbolic"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: checksSection.negativeFg
                }
                QQC2.Label {
                    text: I18n.language.length > 0
                        ? I18n.trPluralCtx("CI checks status", "%1 failed", "%1 failed", checksSection.item.checksFailed || 0)
                        : ""
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: checksSection.negativeFg
                }
            }

            RowLayout {
                visible: checksSection.checksPending > 0
                spacing: 4
                Kirigami.Icon {
                    source: "chronometer"
                    implicitWidth: 13
                    implicitHeight: 13
                    isMask: true
                    color: Kirigami.Theme.neutralTextColor
                }
                QQC2.Label {
                    text: I18n.language.length > 0
                        ? I18n.trPlural("%1 pending", "%1 pending", checksSection.checksPending)
                        : ""
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: checksSection.fgMuted
                }
            }

            Item { Layout.fillWidth: true }

            QQC2.Label {
                text: I18n.language.length > 0
                    ? I18n.trPlural("%1 check total", "%1 checks total", checksSection.item.checksTotal || 0)
                    : ""
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: checksSection.fgMuted
            }
        }
    }
}

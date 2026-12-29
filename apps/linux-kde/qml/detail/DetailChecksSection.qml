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
        case "pending":
        case "in_progress": return I18n.strings.statePending
        default: {
            if (!state) return I18n.strings.statePending
            const clean = state.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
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
                    source: checksSection.item.checksStatus === "failure"
                        ? "window-close-symbolic"
                        : (checksSection.item.checksStatus === "success" ? "checkmark-symbolic" : "chronometer")
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: checksSection.item.checksStatus === "failure"
                        ? checksSection.negativeFg
                        : (checksSection.item.checksStatus === "success"
                            ? Kirigami.Theme.positiveTextColor
                            : Kirigami.Theme.neutralTextColor)
                }

                QQC2.Label {
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: checksSection.item.checksStatus === "failure"
                        ? checksSection.negativeFg
                        : (checksSection.item.checksStatus === "success"
                            ? Kirigami.Theme.positiveTextColor
                            : Kirigami.Theme.neutralTextColor)
                    text: {
                        const total = checksSection.item.checksTotal || 0
                        const passed = checksSection.item.checksPassed || 0
                        const failed = checksSection.item.checksFailed || 0
                        if (total > 0 && failed === 0 && checksSection.checksPending === 0) {
                            return passed + " / " + total + " " + I18n.strings.passed
                        }
                        if (total > 0 && failed > 0) {
                            return passed + " / " + total + " " + I18n.strings.passed + " · " + failed + " " + I18n.strings.failed
                        }
                        if (total > 0) {
                            return passed + " / " + total + " " + I18n.strings.passed
                        }
                        return checksSection.checkStateLabel(checksSection.item.checksStatus || "pending")
                    }
                }
            }
        }

        Rectangle {
            Layout.fillWidth: true
            implicitHeight: 6
            radius: 3
            color: Qt.alpha(Kirigami.Theme.textColor, 0.10)
            clip: true

            Row {
                anchors.fill: parent
                readonly property int totalChecks: Math.max(1, checksSection.item.checksTotal || 1)

                Rectangle {
                    width: Math.round(parent.width * ((checksSection.item.checksPassed || 0) / parent.totalChecks))
                    height: parent.height
                    color: Kirigami.Theme.positiveTextColor
                }

                Rectangle {
                    width: Math.round(parent.width * ((checksSection.item.checksFailed || 0) / parent.totalChecks))
                    height: parent.height
                    color: checksSection.negativeFg
                }
            }
        }

        RowLayout {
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
                    text: (checksSection.item.checksPassed || 0) + " " + I18n.strings.passed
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
                    text: (checksSection.item.checksFailed || 0) + " " + I18n.strings.failed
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
                    text: checksSection.checksPending + " " + I18n.strings.pending
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: checksSection.fgMuted
                }
            }

            Item { Layout.fillWidth: true }

            QQC2.Label {
                text: (checksSection.item.checksTotal || 0) + " " + I18n.strings.checksTotal
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: checksSection.fgMuted
            }
        }
    }
}

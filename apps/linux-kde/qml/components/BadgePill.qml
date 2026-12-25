import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: pill

    property string text: ""
    property bool urgent: false
    property bool active: false
    property color customBackground: "transparent"
    property color customTextColor: "transparent"

    implicitWidth: Math.max(label.implicitWidth + Kirigami.Units.smallSpacing * 2.5, Kirigami.Units.gridUnit * 1.15)
    implicitHeight: Math.max(label.implicitHeight + 2, Math.round(Kirigami.Units.gridUnit * 0.95))
    radius: height / 2

    color: {
        if (customBackground != Qt.rgba(0, 0, 0, 0)) {
            return customBackground
        }
        if (urgent) {
            return Qt.alpha(Kirigami.Theme.negativeTextColor, 0.16)
        }
        if (active) {
            return Kirigami.Theme.highlightColor
        }
        return Qt.alpha(Kirigami.Theme.textColor, 0.10)
    }

    QQC2.Label {
        id: label
        anchors.centerIn: parent
        text: pill.text
        font.pointSize: Kirigami.Theme.smallFont.pointSize
        font.bold: pill.active || pill.urgent
        color: {
            if (pill.customTextColor != Qt.rgba(0, 0, 0, 0)) {
                return pill.customTextColor
            }
            if (pill.urgent) {
                return Kirigami.Theme.negativeTextColor
            }
            if (pill.active) {
                return Kirigami.Theme.highlightedTextColor
            }
            return Kirigami.Theme.textColor
        }
    }
}

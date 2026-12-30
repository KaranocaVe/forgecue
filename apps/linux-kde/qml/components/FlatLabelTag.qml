import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: tag

    property string text: ""
    property string colorHex: "3daee9"
    property real maxWidth: 240
    property color textColor: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.textColor
    }

    // WCAG 2.1 AA contrast adjustment delegated to Rust Core Bridge 0.8.0 so extreme
    // label hex colors (#000000 / #ffffff / neon) remain legible on Breeze Light & Dark.
    readonly property color safeAccentColor: {
        void(ThemeCtrl.themeRevision)
        const rgb = Core.wcagAdjustedLabelRgb(colorHex || "", ThemeCtrl.isDark)
        if (rgb && rgb.valid && rgb.color !== undefined) {
            return rgb.color
        }
        return Kirigami.Theme.highlightColor
    }

    implicitWidth: Math.min(Math.max(48, maxWidth), row.implicitWidth + 14)
    implicitHeight: 20
    radius: 3
    border.width: 1
    border.color: Qt.alpha(safeAccentColor, ThemeCtrl.isDark ? 0.36 : 0.24)
    color: Qt.alpha(safeAccentColor, ThemeCtrl.isDark ? 0.22 : 0.12)
    clip: true

    RowLayout {
        id: row
        anchors {
            fill: parent
            leftMargin: 7
            rightMargin: 7
        }
        spacing: 5

        Rectangle {
            Layout.preferredWidth: 6
            Layout.preferredHeight: 6
            Layout.alignment: Qt.AlignVCenter
            radius: 3
            color: tag.safeAccentColor
        }

        QQC2.Label {
            Layout.fillWidth: true
            Layout.minimumWidth: 0
            text: tag.text
            textFormat: Text.PlainText
            font.pointSize: ThemeCtrl.smallFontPointSize
            font.weight: Font.Medium
            color: tag.textColor
            elide: Text.ElideRight
        }
    }
}

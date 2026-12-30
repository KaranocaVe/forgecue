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

    readonly property color resolvedColor: {
        const clean = (colorHex || "").replace(/^#/, "").trim()
        if (/^[0-9a-fA-F]{6}$/.test(clean)) {
            return "#" + clean
        }
        return Kirigami.Theme.highlightColor
    }

    // Clamp lightness so extreme GitHub label colors (#000000 / #ffffff / neon) remain
    // legible and balanced across both Breeze Light and Breeze Dark themes.
    readonly property color safeAccentColor: {
        void(ThemeCtrl.themeRevision)
        const base = resolvedColor
        const h = base.hslHue >= 0 ? base.hslHue : 0
        const s = base.hslHue >= 0 ? base.hslSaturation : 0
        const minL = ThemeCtrl.isDark ? 0.55 : 0.28
        const maxL = ThemeCtrl.isDark ? 0.78 : 0.52
        const l = Math.max(minL, Math.min(maxL, base.hslLightness))
        return Qt.hsla(h, s, l, 1.0)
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

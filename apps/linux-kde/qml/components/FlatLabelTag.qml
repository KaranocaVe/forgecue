import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: tag

    property string text: ""
    property string colorHex: "3daee9"

    readonly property color resolvedColor: {
        const clean = (colorHex || "").replace(/^#/, "").trim()
        if (/^[0-9a-fA-F]{6}$/.test(clean)) {
            return "#" + clean
        }
        return Kirigami.Theme.highlightColor
    }

    QQC2.Label {
        id: smallProbe
        visible: false
        font: Kirigami.Theme.smallFont
    }

    implicitWidth: row.implicitWidth + 14
    implicitHeight: 20
    radius: 3
    border.width: 0
    color: Qt.alpha(resolvedColor, ThemeCtrl.isDark ? 0.22 : 0.11)

    RowLayout {
        id: row
        anchors.centerIn: parent
        spacing: 5

        Rectangle {
            Layout.preferredWidth: 6
            Layout.preferredHeight: 6
            Layout.alignment: Qt.AlignVCenter
            radius: 3
            color: tag.resolvedColor
        }

        QQC2.Label {
            text: tag.text
            textFormat: Text.PlainText
            font.family: smallProbe.font.family
            font.pointSize: smallProbe.font.pointSize
            font.weight: Font.Medium
            color: Kirigami.Theme.textColor
            elide: Text.ElideRight
        }
    }
}

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: chip

    property string text: ""
    property string iconName: ""
    // "neutral" | "positive" | "warning" | "negative" | "accent"
    property string tone: "neutral"

    readonly property color toneColor: {
        switch (tone) {
        case "positive": return Kirigami.Theme.positiveTextColor
        case "warning": return Kirigami.Theme.neutralTextColor
        case "negative": return Kirigami.Theme.negativeTextColor
        case "accent": return Kirigami.Theme.linkColor
        default: return Kirigami.Theme.textColor
        }
    }

    implicitWidth: row.implicitWidth + Kirigami.Units.smallSpacing * 3
    implicitHeight: Math.max(row.implicitHeight + 4, Math.round(Kirigami.Units.gridUnit * 1.15))
    radius: Kirigami.Units.cornerRadius
    color: Qt.alpha(toneColor, tone === "neutral" ? 0.08 : 0.15)
    border.width: 1
    border.color: Qt.alpha(toneColor, tone === "neutral" ? 0.18 : 0.35)

    RowLayout {
        id: row
        anchors.centerIn: parent
        spacing: Kirigami.Units.smallSpacing / 2

        Kirigami.Icon {
            visible: chip.iconName.length > 0
            source: chip.iconName
            implicitWidth: Kirigami.Units.iconSizes.small * 0.85
            implicitHeight: Kirigami.Units.iconSizes.small * 0.85
            color: chip.toneColor
            isMask: true
        }

        QQC2.Label {
            text: chip.text
            font.pointSize: Kirigami.Theme.smallFont.pointSize
            font.weight: Font.Medium
            color: chip.toneColor
        }
    }
}

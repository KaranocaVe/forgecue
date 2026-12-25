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
    // Optional hex color (with or without leading '#') for GitHub/feed labels
    property string dotColor: ""
    property bool monospace: false
    property bool subtle: false

    readonly property bool hasDotColor: dotColor.trim().length > 0
    readonly property color resolvedDotColor: {
        if (!hasDotColor) return Kirigami.Theme.highlightColor
        const trimmed = dotColor.trim()
        return trimmed.startsWith("#") ? trimmed : ("#" + trimmed)
    }

    readonly property color toneColor: {
        if (hasDotColor) return resolvedDotColor
        switch (tone) {
        case "positive": return Kirigami.Theme.positiveTextColor
        case "warning": return Kirigami.Theme.neutralTextColor
        case "negative": return Kirigami.Theme.negativeTextColor
        case "accent": return Kirigami.Theme.linkColor
        default: return Kirigami.Theme.textColor
        }
    }

    implicitWidth: row.implicitWidth + Kirigami.Units.smallSpacing * (subtle ? 2.5 : 3)
    implicitHeight: Math.max(row.implicitHeight + (subtle ? 2 : 4), Math.round(Kirigami.Units.gridUnit * (subtle ? 1.0 : 1.15)))
    radius: Kirigami.Units.cornerRadius

    color: {
        if (hasDotColor) {
            return Kirigami.ColorUtils.tintWithAlpha(
                Kirigami.Theme.backgroundColor,
                resolvedDotColor,
                ThemeCtrl.isDark ? 0.24 : 0.14
            )
        }
        if (subtle) {
            return Qt.alpha(toneColor, tone === "neutral" ? 0.08 : 0.13)
        }
        return Qt.alpha(toneColor, tone === "neutral" ? 0.07 : 0.14)
    }

    border.width: subtle ? 0 : 1
    border.color: {
        if (hasDotColor) {
            return Qt.alpha(resolvedDotColor, 0.35)
        }
        return Qt.alpha(toneColor, tone === "neutral" ? 0.15 : 0.30)
    }

    RowLayout {
        id: row
        anchors.centerIn: parent
        spacing: Kirigami.Units.smallSpacing

        Rectangle {
            visible: chip.hasDotColor
            width: 7
            height: 7
            radius: 3.5
            color: chip.resolvedDotColor
            Layout.alignment: Qt.AlignVCenter
        }

        Kirigami.Icon {
            visible: !chip.hasDotColor && chip.iconName.length > 0
            source: chip.iconName
            implicitWidth: Math.round(Kirigami.Units.iconSizes.small * 0.8)
            implicitHeight: Math.round(Kirigami.Units.iconSizes.small * 0.8)
            color: chip.toneColor
            isMask: true
            Layout.alignment: Qt.AlignVCenter
        }

        QQC2.Label {
            text: chip.text
            font.family: chip.monospace ? Kirigami.Theme.fixedWidthFont.family : Kirigami.Theme.smallFont.family
            font.pointSize: Kirigami.Theme.smallFont.pointSize
            font.weight: chip.hasDotColor ? Font.Medium : Font.DemiBold
            color: chip.hasDotColor
                ? Kirigami.Theme.textColor
                : (chip.tone === "neutral" ? Qt.alpha(Kirigami.Theme.textColor, 0.85) : chip.toneColor)
            Layout.alignment: Qt.AlignVCenter
        }
    }
}

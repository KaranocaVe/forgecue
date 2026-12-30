import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: seg

    // Each element: { id: string, text: string, iconName?: string }
    property var options: []
    property int currentIndex: 0

    signal activated(int index, string optionId)

    implicitHeight: 34
    radius: Kirigami.Units.cornerRadius
    color: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.06 : 0.04
    )
    border.width: 1
    border.color: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.20 : 0.16
    )

    RowLayout {
        anchors {
            fill: parent
            margins: 2
        }
        spacing: 0

        Repeater {
            model: seg.options

            delegate: Item {
                id: slot
                required property var modelData
                required property int index
                readonly property bool isSelected: index === seg.currentIndex
                readonly property bool showLeftSep: index > 0 && !isSelected && (index - 1) !== seg.currentIndex

                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Layout.fillHeight: true
                clip: true

                Rectangle {
                    visible: slot.showLeftSep
                    anchors {
                        left: parent.left
                        verticalCenter: parent.verticalCenter
                    }
                    width: 1
                    height: Math.round(parent.height * 0.56)
                    color: Kirigami.ColorUtils.linearInterpolation(
                        Kirigami.Theme.backgroundColor,
                        Kirigami.Theme.textColor,
                        ThemeCtrl.isDark ? 0.22 : 0.16
                    )
                }

                QQC2.AbstractButton {
                    id: btn
                    anchors.fill: parent
                    clip: true
                    hoverEnabled: true
                    leftPadding: 6
                    rightPadding: 6
                    Accessible.role: Accessible.RadioButton
                    Accessible.checkable: true
                    Accessible.name: slot.modelData.text || ""
                    Accessible.checked: slot.isSelected
                    onClicked: seg.activated(slot.index, slot.modelData.id || "")

                    background: Rectangle {
                        radius: Math.max(2, Kirigami.Units.cornerRadius - 1)
                        color: slot.isSelected
                            ? Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.28 : 0.18)
                            : (btn.hovered ? Qt.alpha(Kirigami.Theme.textColor, 0.06) : "transparent")
                        border.width: (slot.isSelected || btn.visualFocus) ? 1 : 0
                        border.color: btn.visualFocus
                            ? Kirigami.Theme.highlightColor
                            : Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.65 : 0.50)
                    }

                    contentItem: Item {
                        clip: true

                        RowLayout {
                            anchors.centerIn: parent
                            width: Math.min(implicitWidth, parent.width)
                            spacing: Kirigami.Units.smallSpacing

                            Kirigami.Icon {
                                visible: (slot.modelData.iconName || "").length > 0
                                source: slot.modelData.iconName || ""
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: slot.isSelected ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
                                Layout.fillWidth: false
                            }

                            QQC2.Label {
                                text: slot.modelData.text || ""
                                font: {
                                    const base = Kirigami.Theme.defaultFont
                                    let spec = { family: base.family, weight: slot.isSelected ? Font.DemiBold : Font.Normal }
                                    if (base.pointSize > 0) spec.pointSize = base.pointSize
                                    else if (base.pixelSize > 0) spec.pixelSize = base.pixelSize
                                    return Qt.font(spec)
                                }
                                color: slot.isSelected ? Kirigami.Theme.textColor : Kirigami.Theme.disabledTextColor
                                elide: Text.ElideRight
                                horizontalAlignment: Text.AlignHCenter
                                Layout.fillWidth: true
                                Layout.minimumWidth: 0
                            }
                        }
                    }
                }
            }
        }
    }
}

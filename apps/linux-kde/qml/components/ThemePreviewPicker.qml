import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

RowLayout {
    id: picker

    // "SYSTEM" | "LIGHT" | "DARK"
    property string currentTheme: "SYSTEM"
    property string labelSystem: "Follow Plasma"
    property string labelLight: "Breeze Light"
    property string labelDark: "Breeze Dark"

    signal themeSelected(string themeId)

    readonly property color hairlineColor: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.20 : 0.16
    )

    spacing: Kirigami.Units.largeSpacing

    // Pure-QML vector miniature Breeze 3-pane desktop window
    component BreezeMiniWindow: Rectangle {
        id: mini
        property bool dark: false

        readonly property color headerBg: dark ? "#2a2e32" : "#e3e5e7"
        readonly property color sidebarBg: dark ? "#202326" : "#eff0f1"
        readonly property color viewBg: dark ? "#141618" : "#ffffff"
        readonly property color borderClr: dark ? "#3b4045" : "#cfd3d7"
        readonly property color titleClr: dark ? "#eff0f1" : "#232629"
        readonly property color mutedClr: dark ? "#535a61" : "#c4c9ce"
        readonly property color subtleClr: dark ? "#31363b" : "#dde1e5"
        readonly property color activeWash: dark ? "#1d415a" : "#d6edfa"
        readonly property color accentClr: "#3daee9"
        readonly property color positiveClr: "#27ae60"
        readonly property color negativeClr: "#da4453"

        color: viewBg

        // Top Breeze Headerbar (15px)
        Rectangle {
            id: miniHeader
            anchors {
                top: parent.top
                left: parent.left
                right: parent.right
            }
            height: 15
            color: mini.headerBg

            // Tiny app emblem + title bar line
            Rectangle {
                x: 6
                anchors.verticalCenter: parent.verticalCenter
                width: 6
                height: 6
                radius: 1.5
                color: mini.accentClr
            }

            Rectangle {
                x: 15
                anchors.verticalCenter: parent.verticalCenter
                width: 20
                height: 3
                radius: 1.5
                color: mini.titleClr
                opacity: 0.72
            }

            // Right-aligned Breeze window dots
            Row {
                anchors {
                    right: parent.right
                    rightMargin: 6
                    verticalCenter: parent.verticalCenter
                }
                spacing: 3

                Rectangle { width: 4; height: 4; radius: 2; color: mini.mutedClr }
                Rectangle { width: 4; height: 4; radius: 2; color: mini.mutedClr }
                Rectangle { width: 4; height: 4; radius: 2; color: mini.negativeClr; opacity: 0.85 }
            }

            Rectangle {
                anchors {
                    left: parent.left
                    right: parent.right
                    bottom: parent.bottom
                }
                height: 1
                color: mini.borderClr
            }
        }

        // Body: 3-pane Breeze workspace
        Item {
            anchors {
                top: miniHeader.bottom
                left: parent.left
                right: parent.right
                bottom: parent.bottom
            }

            // Pane 1: Sidebar (27%)
            Rectangle {
                id: miniSidebar
                anchors {
                    top: parent.top
                    bottom: parent.bottom
                    left: parent.left
                }
                width: Math.round(parent.width * 0.27)
                color: mini.sidebarBg

                Column {
                    anchors {
                        fill: parent
                        margins: 5
                    }
                    spacing: 4

                    // Active smart view pill
                    Rectangle {
                        width: parent.width
                        height: 8
                        radius: 2
                        color: mini.activeWash

                        Rectangle {
                            x: 3
                            anchors.verticalCenter: parent.verticalCenter
                            width: 3
                            height: 3
                            radius: 1.5
                            color: mini.accentClr
                        }

                        Rectangle {
                            x: 8
                            anchors.verticalCenter: parent.verticalCenter
                            width: parent.width - 12
                            height: 2.5
                            radius: 1
                            color: mini.titleClr
                            opacity: 0.8
                        }
                    }

                    Rectangle { width: parent.width * 0.78; height: 3; radius: 1.5; color: mini.mutedClr }
                    Rectangle { width: parent.width * 0.65; height: 3; radius: 1.5; color: mini.mutedClr }
                    Rectangle { width: parent.width * 0.72; height: 3; radius: 1.5; color: mini.mutedClr }

                    Rectangle { width: parent.width; height: 1; color: mini.borderClr; opacity: 0.6 }

                    Rectangle { width: parent.width * 0.82; height: 3; radius: 1.5; color: mini.mutedClr; opacity: 0.8 }
                    Rectangle { width: parent.width * 0.68; height: 3; radius: 1.5; color: mini.mutedClr; opacity: 0.8 }
                }
            }

            Rectangle {
                id: sep1
                anchors {
                    top: parent.top
                    bottom: parent.bottom
                    left: miniSidebar.right
                }
                width: 1
                color: mini.borderClr
            }

            // Pane 2: List (31%)
            Rectangle {
                id: miniList
                anchors {
                    top: parent.top
                    bottom: parent.bottom
                    left: sep1.right
                }
                width: Math.round(parent.width * 0.31)
                color: mini.viewBg

                Column {
                    anchors {
                        fill: parent
                        margins: 4
                    }
                    spacing: 4

                    // Active selected row
                    Rectangle {
                        width: parent.width
                        height: 13
                        radius: 2
                        color: mini.activeWash

                        Rectangle {
                            x: 2
                            y: 2
                            width: 2
                            height: parent.height - 4
                            radius: 1
                            color: mini.accentClr
                        }

                        Rectangle {
                            x: 6
                            y: 3
                            width: parent.width - 10
                            height: 2.5
                            radius: 1
                            color: mini.titleClr
                            opacity: 0.85
                        }

                        Rectangle {
                            x: 6
                            y: 7.5
                            width: parent.width * 0.55
                            height: 2
                            radius: 1
                            color: mini.mutedClr
                        }
                    }

                    // Resting rows
                    Repeater {
                        model: 3
                        delegate: Item {
                            width: miniList.width - 8
                            height: 11

                            Rectangle {
                                x: 3
                                y: 2
                                width: parent.width - 6
                                height: 2.5
                                radius: 1
                                color: mini.titleClr
                                opacity: 0.48
                            }

                            Rectangle {
                                x: 3
                                y: 6.5
                                width: parent.width * 0.62
                                height: 2
                                radius: 1
                                color: mini.mutedClr
                                opacity: 0.75
                            }

                            Rectangle {
                                anchors {
                                    left: parent.left
                                    right: parent.right
                                    bottom: parent.bottom
                                }
                                height: 1
                                color: mini.subtleClr
                            }
                        }
                    }
                }
            }

            Rectangle {
                id: sep2
                anchors {
                    top: parent.top
                    bottom: parent.bottom
                    left: miniList.right
                }
                width: 1
                color: mini.borderClr
            }

            // Pane 3: Unified View Document Reader (remaining width)
            Rectangle {
                anchors {
                    top: parent.top
                    bottom: parent.bottom
                    left: sep2.right
                    right: parent.right
                }
                color: mini.viewBg

                Column {
                    anchors {
                        fill: parent
                        margins: 6
                    }
                    spacing: 4

                    // Bold Title FIRST
                    Rectangle {
                        width: parent.width * 0.92
                        height: 3.5
                        radius: 1.5
                        color: mini.titleClr
                        opacity: 0.88
                    }
                    Rectangle {
                        width: parent.width * 0.58
                        height: 2.5
                        radius: 1
                        color: mini.mutedClr
                    }

                    Rectangle { width: parent.width; height: 1; color: mini.subtleClr }

                    // Mini CI bar (green + red tip)
                    Rectangle {
                        width: parent.width
                        height: 3
                        radius: 1.5
                        color: mini.subtleClr
                        clip: true

                        Rectangle {
                            width: Math.round(parent.width * 0.84)
                            height: parent.height
                            color: mini.positiveClr
                        }
                        Rectangle {
                            x: Math.round(parent.width * 0.84)
                            width: Math.round(parent.width * 0.12)
                            height: parent.height
                            color: mini.negativeClr
                        }
                    }

                    // Body prose bars
                    Rectangle { width: parent.width * 0.88; height: 2.5; radius: 1; color: mini.mutedClr }
                    Rectangle { width: parent.width * 0.74; height: 2.5; radius: 1; color: mini.mutedClr }
                    Rectangle { width: parent.width * 0.62; height: 2.5; radius: 1; color: mini.mutedClr; opacity: 0.75 }
                }
            }
        }
    }

    Repeater {
        model: [
            { id: "SYSTEM", label: picker.labelSystem },
            { id: "LIGHT", label: picker.labelLight },
            { id: "DARK", label: picker.labelDark }
        ]

        delegate: QQC2.AbstractButton {
            id: cardBtn
            required property var modelData
            readonly property bool isSelected: {
                const cur = (picker.currentTheme || "SYSTEM").toUpperCase()
                if (modelData.id === "LIGHT") return cur.indexOf("LIGHT") === 0
                if (modelData.id === "DARK") return cur.indexOf("DARK") === 0
                return cur.indexOf("LIGHT") !== 0 && cur.indexOf("DARK") !== 0
            }

            Layout.fillWidth: true
            Layout.preferredWidth: 1
            implicitHeight: cardCol.implicitHeight
            padding: 0
            hoverEnabled: true
            Accessible.role: Accessible.RadioButton
            Accessible.checkable: true
            Accessible.name: modelData.label
            Accessible.checked: isSelected
            onClicked: picker.themeSelected(modelData.id)

            background: null

            contentItem: ColumnLayout {
                id: cardCol
                spacing: 6

                // Plasma 6 System Settings 2px highlight selection ring frame
                Rectangle {
                    Layout.fillWidth: true
                    implicitHeight: 86
                    radius: Kirigami.Units.cornerRadius + 2
                    color: cardBtn.isSelected
                        ? Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.14 : 0.08)
                        : "transparent"
                    border.width: (cardBtn.isSelected || cardBtn.visualFocus) ? 2 : 1
                    border.color: (cardBtn.isSelected || cardBtn.visualFocus)
                        ? Kirigami.Theme.highlightColor
                        : (cardBtn.hovered
                            ? Qt.alpha(Kirigami.Theme.highlightColor, 0.55)
                            : picker.hairlineColor)

                    // Inner clipped miniature window
                    Rectangle {
                        id: previewInner
                        anchors {
                            fill: parent
                            margins: 4
                        }
                        radius: Math.max(2, Kirigami.Units.cornerRadius - 1)
                        clip: true
                        color: "transparent"

                        // Light or Dark full preview
                        BreezeMiniWindow {
                            visible: cardBtn.modelData.id !== "SYSTEM"
                            anchors.fill: parent
                            dark: cardBtn.modelData.id === "DARK"
                        }

                        // Follow Plasma: Split Light / Dark preview (Breeze Twilight signature)
                        Item {
                            visible: cardBtn.modelData.id === "SYSTEM"
                            anchors.fill: parent

                            Item {
                                id: leftHalf
                                anchors {
                                    top: parent.top
                                    bottom: parent.bottom
                                    left: parent.left
                                }
                                width: Math.floor(parent.width / 2)
                                clip: true

                                BreezeMiniWindow {
                                    x: 0
                                    y: 0
                                    width: previewInner.width
                                    height: previewInner.height
                                    dark: false
                                }
                            }

                            Item {
                                id: rightHalf
                                anchors {
                                    top: parent.top
                                    bottom: parent.bottom
                                    left: leftHalf.right
                                    right: parent.right
                                }
                                clip: true

                                BreezeMiniWindow {
                                    x: -leftHalf.width
                                    y: 0
                                    width: previewInner.width
                                    height: previewInner.height
                                    dark: true
                                }
                            }

                            // Crisp 1px vertical center split seam
                            Rectangle {
                                x: leftHalf.width
                                anchors {
                                    top: parent.top
                                    bottom: parent.bottom
                                }
                                width: 1
                                color: "#7f8c8d"
                                opacity: 0.65
                            }
                        }

                        // Subtle inner hairline frame around miniature window
                        Rectangle {
                            anchors.fill: parent
                            radius: parent.radius
                            color: "transparent"
                            border.width: 1
                            border.color: cardBtn.modelData.id === "DARK"
                                ? "#3b4045"
                                : (cardBtn.modelData.id === "LIGHT" ? "#c8ccd0" : "#8c939a")
                            opacity: 0.75
                        }
                    }
                }

                // Centered Plasma 6 caption below thumbnail
                QQC2.Label {
                    Layout.fillWidth: true
                    horizontalAlignment: Text.AlignHCenter
                    text: cardBtn.modelData.label
                    font: {
                        const base = Kirigami.Theme.defaultFont
                        let spec = { family: base.family, weight: cardBtn.isSelected ? Font.DemiBold : Font.Normal }
                        if (base.pointSize > 0) spec.pointSize = base.pointSize
                        else if (base.pixelSize > 0) spec.pixelSize = base.pixelSize
                        return Qt.font(spec)
                    }
                    color: Kirigami.Theme.textColor
                    opacity: cardBtn.isSelected ? 1.0 : 0.78
                    elide: Text.ElideRight
                }
            }
        }
    }
}

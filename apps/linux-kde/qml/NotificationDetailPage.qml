import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "detail" as Detail

Rectangle {
    id: detailPage

    property real headerBarHeight: 44
    property bool isWideLayout: true

    signal backRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)

    readonly property var item: Core.selectedNotification || ({})
    readonly property bool hasSelection: item && (item.compositeKey || "").length > 0
    readonly property string doneSemantics: item.doneSemantics || "none"
    readonly property bool hasDoneAction: Boolean(item && item.canMarkDone)
    readonly property bool isDestructiveDone: Boolean(item && item.isDestructiveDone)

    readonly property color subtleRuleColor: Kirigami.ColorUtils.linearInterpolation(
        Kirigami.Theme.backgroundColor,
        Kirigami.Theme.textColor,
        ThemeCtrl.isDark ? 0.14 : 0.11
    )

    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    readonly property color fgText: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.textColor
    }
    readonly property color fgMuted: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.disabledTextColor
    }

    readonly property bool isCompactCjk: I18n.language === "zh-Hans"
        || I18n.language === "zh-Hant"
        || I18n.language === "ja"
        || I18n.language === "ko"
    readonly property int specLabelWidth: isCompactCjk ? 96 : 136

    // Unified Merkuro Mail / Marknote Breeze View Document Surface
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Detail.DetailActionsBar {
            headerBarHeight: detailPage.headerBarHeight
            isWideLayout: detailPage.isWideLayout
            item: detailPage.item
            hasSelection: detailPage.hasSelection
            doneSemantics: detailPage.doneSemantics
            hasDoneAction: detailPage.hasDoneAction
            isDestructiveDone: detailPage.isDestructiveDone
            onBackRequested: detailPage.backRequested()
            onDeleteMessageRequested: (accountId, notificationId, title) => {
                detailPage.deleteMessageRequested(accountId, notificationId, title)
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        Item {
            Layout.fillWidth: true
            Layout.fillHeight: true

            Kirigami.PlaceholderMessage {
                anchors.centerIn: parent
                width: parent.width - Kirigami.Units.largeSpacing * 4
                visible: !detailPage.hasSelection
                icon.name: "mail-read"
                text: I18n.strings.detailEmptyTitle
                explanation: I18n.strings.detailEmptyDesc
            }

            QQC2.ScrollView {
                id: detailScroll
                anchors.fill: parent
                visible: detailPage.hasSelection
                background: Item {}
                contentWidth: availableWidth
                QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

                ColumnLayout {
                    width: detailScroll.availableWidth
                    spacing: 0

                    Detail.DetailHeader {
                        item: detailPage.item
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                        negativeFg: detailPage.negativeFg
                    }

                    Detail.DetailChecksSection {
                        item: detailPage.item
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                        negativeFg: detailPage.negativeFg
                    }

                    Detail.DetailReviewersSection {
                        item: detailPage.item
                        isWideLayout: detailPage.isWideLayout
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                        negativeFg: detailPage.negativeFg
                        subtleRuleColor: detailPage.subtleRuleColor
                    }

                    Detail.DetailLabelsSection {
                        item: detailPage.item
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                    }

                    Detail.DetailIssueFieldsSection {
                        item: detailPage.item
                        specLabelWidth: detailPage.specLabelWidth
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                    }

                    Detail.DetailMetadataSection {
                        item: detailPage.item
                        doneSemantics: detailPage.doneSemantics
                        specLabelWidth: detailPage.specLabelWidth
                        fgText: detailPage.fgText
                        fgMuted: detailPage.fgMuted
                    }
                }
            }
        }
    }
}

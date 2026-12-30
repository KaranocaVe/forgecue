import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import "detail" as Detail

Rectangle {
    id: detailPage

    property real headerBarHeight: 44
    property bool isWideLayout: true
    property bool multiSelectMode: false
    property int checkedCount: 0
    property bool batchCanMarkRead: false
    property bool batchCanMarkDone: false
    property string lastSelectedKey: ""

    signal backRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)
    signal batchMarkReadRequested()
    signal batchMarkDoneRequested()
    signal clearBatchSelectionRequested()

    readonly property var item: Core.selectedNotification || ({})
    readonly property bool hasSelection: item && (item.compositeKey || "").length > 0
    readonly property bool showingBatchSummary: multiSelectMode && checkedCount > 0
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
    readonly property int specLabelWidth: Math.round(Kirigami.Units.gridUnit * (isCompactCjk ? 6.0 : 8.5))

    // Unified Merkuro Mail / Marknote Breeze View Document Surface
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    Connections {
        target: Core
        function onSelectionChanged() {
            const key = Core.selectedCompositeKey
            if (key !== detailPage.lastSelectedKey) {
                detailPage.lastSelectedKey = key
                if (detailScroll.contentItem) {
                    detailScroll.contentItem.contentY = 0
                }
            }
        }
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        Detail.DetailActionsBar {
            headerBarHeight: detailPage.headerBarHeight
            isWideLayout: detailPage.isWideLayout
            item: detailPage.item
            hasSelection: detailPage.hasSelection && !detailPage.showingBatchSummary
            showingBatchSummary: detailPage.showingBatchSummary
            checkedCount: detailPage.checkedCount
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
                visible: !detailPage.hasSelection && !detailPage.showingBatchSummary
                icon.name: "mail-read"
                text: I18n.strings.detailEmptyTitle
                explanation: I18n.strings.detailEmptyDesc
            }

            ColumnLayout {
                anchors.centerIn: parent
                width: Math.min(parent.width - Kirigami.Units.largeSpacing * 4, Kirigami.Units.gridUnit * 28)
                visible: detailPage.showingBatchSummary
                spacing: Kirigami.Units.largeSpacing

                Kirigami.PlaceholderMessage {
                    Layout.fillWidth: true
                    icon.name: "edit-select-all"
                    text: I18n.language.length > 0
                        ? I18n.trPlural("%1 notification selected", "%1 notifications selected", detailPage.checkedCount)
                        : ""
                    explanation: I18n.strings.batchSummaryDesc
                }

                Flow {
                    Layout.alignment: Qt.AlignHCenter
                    Layout.maximumWidth: parent.width
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.Button {
                        text: I18n.strings.markRead
                        icon.name: "mail-mark-read"
                        enabled: detailPage.batchCanMarkRead
                        onClicked: detailPage.batchMarkReadRequested()
                    }

                    QQC2.Button {
                        text: I18n.strings.markDone
                        icon.name: "dialog-ok-apply"
                        enabled: detailPage.batchCanMarkDone
                        onClicked: detailPage.batchMarkDoneRequested()
                    }

                    QQC2.Button {
                        text: I18n.strings.deselectAllVisible
                        icon.name: "edit-clear"
                        onClicked: detailPage.clearBatchSelectionRequested()
                    }
                }
            }

            QQC2.ScrollView {
                id: detailScroll
                anchors.fill: parent
                visible: detailPage.hasSelection && !detailPage.showingBatchSummary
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

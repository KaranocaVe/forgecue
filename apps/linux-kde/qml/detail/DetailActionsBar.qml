import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

Rectangle {
    id: actionsBar

    property real headerBarHeight: 44
    property bool isWideLayout: true
    property var item: ({})
    property bool hasSelection: false
    property bool showingBatchSummary: false
    property int checkedCount: 0
    property string doneSemantics: "none"
    property bool hasDoneAction: false
    property bool isDestructiveDone: false

    signal backRequested()
    signal deleteMessageRequested(string accountId, string notificationId, string title)

    readonly property bool itemInFlight: Boolean(actionsBar.item && actionsBar.item.isInFlight)
    readonly property bool itemCanMarkRead: Boolean(actionsBar.item && (actionsBar.item.canMarkRead || actionsBar.item.unread))
    readonly property string doneButtonLabel: I18n.doneActionLabel(
        actionsBar.doneSemantics,
        actionsBar.isDestructiveDone,
        I18n.language
    )

    Layout.fillWidth: true
    Layout.preferredHeight: headerBarHeight
    Kirigami.Theme.colorSet: Kirigami.Theme.Header
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    TextMetrics {
        id: markReadMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.markRead || ""
    }
    TextMetrics {
        id: doneBtnMetrics
        font: Kirigami.Theme.defaultFont
        text: actionsBar.doneButtonLabel || ""
    }
    TextMetrics {
        id: resolveBtnMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.resolve || ""
    }
    TextMetrics {
        id: openBtnMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.openInBrowser || ""
    }

    readonly property bool toolBarFitsText: {
        if (!actionsBar.isWideLayout || actionsBar.width < 520) return false
        const titleBudget = Math.min(detailTitleHeading.implicitWidth, Math.max(96, Math.round(detailHeaderRow.width * 0.36)))
        const avail = detailHeaderRow.width - titleBudget - 24
        let needed = 34 // overflow button
        if (actionsBar.hasSelection && Boolean(actionsBar.item.unread)) {
            needed += markReadMetrics.advanceWidth + 52
        }
        if (actionsBar.hasSelection && actionsBar.hasDoneAction) {
            needed += doneBtnMetrics.advanceWidth + 52
        }
        if (actionsBar.hasSelection && Boolean(actionsBar.item.canResolve)) {
            needed += resolveBtnMetrics.advanceWidth + 52
        }
        if (actionsBar.hasSelection) {
            needed += openBtnMetrics.advanceWidth + 52
        }
        return avail >= needed
    }

    RowLayout {
        id: detailHeaderRow
        anchors {
            fill: parent
            leftMargin: actionsBar.isWideLayout ? 20 : Kirigami.Units.smallSpacing
            rightMargin: Kirigami.Units.smallSpacing
        }
        spacing: Kirigami.Units.smallSpacing

        QQC2.ToolButton {
            visible: !actionsBar.isWideLayout
            icon.name: "go-previous"
            display: QQC2.AbstractButton.IconOnly
            Accessible.name: I18n.strings.back
            QQC2.ToolTip.visible: hovered
            QQC2.ToolTip.text: I18n.strings.back
            onClicked: actionsBar.backRequested()
        }

        Kirigami.Heading {
            id: detailTitleHeading
            Layout.fillWidth: false
            Layout.minimumWidth: 72
            Layout.maximumWidth: actionsBar.isWideLayout
                ? Math.max(96, Math.round(detailHeaderRow.width * 0.36))
                : Math.max(88, detailHeaderRow.width - 172)
            level: 4
            type: Kirigami.Heading.Secondary
            elide: Text.ElideMiddle
            textFormat: Text.PlainText
            text: {
                if (actionsBar.showingBatchSummary) {
                    return I18n.language.length > 0
                        ? I18n.trPlural("%1 selected", "%1 selected", actionsBar.checkedCount)
                        : ""
                }
                if (!actionsBar.hasSelection) return I18n.strings.detailEmptyTitle
                const container = actionsBar.item.displayContainerName || actionsBar.item.repoFullName || ""
                const id = actionsBar.item.identifier || ""
                if (container.length > 0 && id.length > 0) return container + " · " + id
                return container || id || actionsBar.item.title || ""
            }
        }

        Kirigami.ActionToolBar {
            id: detailToolBar
            Layout.fillWidth: true
            alignment: Qt.AlignRight
            display: actionsBar.toolBarFitsText ? QQC2.Button.TextBesideIcon : QQC2.Button.IconOnly

            actions: [
                Kirigami.Action {
                    visible: actionsBar.hasSelection && actionsBar.itemCanMarkRead
                    enabled: !actionsBar.itemInFlight
                    text: I18n.strings.markRead
                    icon.name: "mail-mark-read"
                    displayHint: Kirigami.DisplayHint.KeepVisible
                    onTriggered: Core.markAsRead(actionsBar.item.accountId, actionsBar.item.id)
                },
                Kirigami.Action {
                    visible: actionsBar.hasSelection && actionsBar.hasDoneAction
                    enabled: !actionsBar.itemInFlight
                    text: actionsBar.doneButtonLabel
                    icon.name: actionsBar.isDestructiveDone
                        ? "edit-delete"
                        : (actionsBar.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
                    displayHint: Kirigami.DisplayHint.KeepVisible
                    onTriggered: {
                        if (actionsBar.isDestructiveDone) {
                            actionsBar.deleteMessageRequested(actionsBar.item.accountId, actionsBar.item.id, actionsBar.item.title || "")
                        } else {
                            Core.markAsDone(actionsBar.item.accountId, actionsBar.item.id)
                        }
                    }
                },
                Kirigami.Action {
                    visible: actionsBar.hasSelection && Boolean(actionsBar.item.canResolve)
                    enabled: !actionsBar.itemInFlight
                    text: I18n.strings.resolve
                    icon.name: "task-complete"
                    displayHint: Kirigami.DisplayHint.KeepVisible
                    onTriggered: Core.resolveNotification(actionsBar.item.accountId, actionsBar.item.id)
                },
                Kirigami.Action {
                    visible: actionsBar.hasSelection
                    enabled: !actionsBar.itemInFlight
                    text: I18n.strings.openInBrowser
                    icon.name: "globe"
                    displayHint: Kirigami.DisplayHint.KeepVisible
                    onTriggered: Core.openNotification(actionsBar.item.accountId, actionsBar.item.id)
                },
                Kirigami.Action {
                    visible: actionsBar.hasSelection
                    text: I18n.strings.copyLink
                    icon.name: "edit-copy"
                    displayHint: Kirigami.DisplayHint.AlwaysHide
                    onTriggered: Core.copyNotificationLink(actionsBar.item.accountId, actionsBar.item.id)
                },
                Kirigami.Action {
                    visible: actionsBar.hasSelection && Boolean(actionsBar.item.canUnsubscribe)
                    enabled: !actionsBar.itemInFlight
                    text: I18n.strings.unsubscribe
                    icon.name: "notifications-disabled"
                    displayHint: Kirigami.DisplayHint.AlwaysHide
                    onTriggered: Core.unsubscribeNotification(actionsBar.item.accountId, actionsBar.item.id)
                }
            ]
        }
    }
}

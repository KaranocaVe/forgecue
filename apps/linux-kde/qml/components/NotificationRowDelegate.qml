import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates

Delegates.RoundedItemDelegate {
    id: rowDelegate

    required property int index
    required property var model
    property bool selected: false
    property bool compactDensity: false
    property bool multiSelectMode: false
    property bool batchChecked: false

    signal activated(string compositeKey)
    signal toggleBatchChecked(string compositeKey)
    signal markReadClicked(string accountId, string notificationId)
    signal doneClicked(string accountId, string notificationId, string doneSemantics)
    signal resolveClicked(string accountId, string notificationId)
    signal openClicked(string accountId, string notificationId)
    signal copyLinkClicked(string accountId, string notificationId)
    signal unsubscribeClicked(string accountId, string notificationId)

    readonly property bool hasDoneAction: model.doneSemantics === "archive_inbox"
        || model.doneSemantics === "mark_done"
        || model.doneSemantics === "local_dismiss"
        || model.doneSemantics === "delete_remote"

    highlighted: selected || (multiSelectMode && batchChecked)
    hoverEnabled: true
    topPadding: compactDensity ? 5 : 7
    bottomPadding: compactDensity ? 5 : 7
    leftPadding: 6
    rightPadding: 8

    function subjectIconName(subjectType, forge) {
        switch (subjectType) {
        case "PullRequest": return "vcs-merge-request"
        case "Issue": return "view-pim-tasks"
        case "Alert": return "error-symbolic"
        case "CheckSuite":
        case "WorkflowRun": return "run-build"
        case "Release": return "tag"
        case "FeedEntry": return "feed-subscribe"
        case "Message": return "notifications-symbolic"
        case "ChangeList": return "vcs-diff"
        default:
            if (forge === "sentry") return "error-symbolic"
            if (forge === "feed") return "feed-subscribe"
            if (forge === "gotify" || forge === "ntfy") return "notifications-symbolic"
            return "vcs-branch"
        }
    }

    function subjectIconColor(subjectType, state, urgency, unread) {
        if (urgency === "urgent" || state === "failure") {
            return Kirigami.Theme.negativeTextColor
        }
        if (urgency === "high") {
            return Kirigami.Theme.neutralTextColor
        }
        if (state === "merged" || state === "completed" || state === "resolved" || state === "success") {
            return Kirigami.Theme.positiveTextColor
        }
        if (state === "open" || state === "reopened") {
            return unread ? Kirigami.Theme.linkColor : Kirigami.Theme.disabledTextColor
        }
        return Kirigami.Theme.disabledTextColor
    }

    function reasonLabel(reason) {
        switch (reason) {
        case "review_requested": return "Review"
        case "approval_requested": return "Approval"
        case "mention": return "Mention"
        case "team_mention": return "Team"
        case "assign": return "Assigned"
        case "ci_activity": return "CI"
        case "alert": return "Alert"
        case "security_alert": return "Security"
        case "broadcast": return "Broadcast"
        case "comment": return "Comment"
        case "subscribed": return "Subscribed"
        default: return reason ? reason.replace(/_/g, " ") : ""
        }
    }

    function urgencyTone(urgency, reason) {
        if (urgency === "urgent" || reason === "security_alert") return "negative"
        if (urgency === "high" || reason === "ci_activity") return "warning"
        if (reason === "review_requested" || reason === "approval_requested") return "accent"
        return "neutral"
    }

    onClicked: {
        if (multiSelectMode) {
            toggleBatchChecked(model.compositeKey)
        } else {
            activated(model.compositeKey)
        }
    }

    // Right-click KDE context menu (never interferes with left-click)
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.RightButton
        onClicked: (mouse) => {
            contextMenu.popup()
            mouse.accepted = true
        }
    }

    QQC2.Menu {
        id: contextMenu

        QQC2.MenuItem {
            visible: Boolean(model.unread)
            height: visible ? implicitHeight : 0
            text: I18n.strings.markRead
            icon.name: "mail-mark-read"
            onTriggered: rowDelegate.markReadClicked(model.accountId, model.id)
        }

        QQC2.MenuItem {
            visible: rowDelegate.hasDoneAction
            height: visible ? implicitHeight : 0
            text: model.doneSemantics === "delete_remote"
                ? (I18n.strings.deleteMessage + "…")
                : (model.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
            icon.name: model.doneSemantics === "delete_remote"
                ? "edit-delete"
                : (model.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
            onTriggered: rowDelegate.doneClicked(model.accountId, model.id, model.doneSemantics)
        }

        QQC2.MenuItem {
            visible: Boolean(model.canResolve)
            height: visible ? implicitHeight : 0
            text: I18n.strings.resolve
            icon.name: "task-complete"
            onTriggered: rowDelegate.resolveClicked(model.accountId, model.id)
        }

        QQC2.MenuSeparator {}

        QQC2.MenuItem {
            text: I18n.strings.openInBrowser
            icon.name: "external-link-symbolic"
            onTriggered: rowDelegate.openClicked(model.accountId, model.id)
        }

        QQC2.MenuItem {
            text: I18n.strings.copyLink
            icon.name: "edit-copy"
            onTriggered: rowDelegate.copyLinkClicked(model.accountId, model.id)
        }

        QQC2.MenuItem {
            visible: Boolean(model.canUnsubscribe)
            height: visible ? implicitHeight : 0
            text: I18n.strings.unsubscribe
            icon.name: "notifications-disabled"
            onTriggered: rowDelegate.unsubscribeClicked(model.accountId, model.id)
        }

        QQC2.MenuSeparator {}

        QQC2.MenuItem {
            text: I18n.strings.selectForBatch
            icon.name: "edit-select-all"
            onTriggered: rowDelegate.toggleBatchChecked(model.compositeKey)
        }
    }

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing + 2

        // Merkuro Mail 3px vertical left unread accent bar
        Rectangle {
            Layout.preferredWidth: 3
            Layout.fillHeight: true
            Layout.topMargin: 2
            Layout.bottomMargin: 2
            radius: 1.5
            color: model.unread ? Kirigami.Theme.highlightColor : "transparent"
        }

        // Contextual multi-select CheckBox
        QQC2.CheckBox {
            visible: rowDelegate.multiSelectMode
            checked: rowDelegate.batchChecked
            Layout.alignment: Qt.AlignVCenter
            topPadding: 0
            bottomPadding: 0
            leftPadding: 0
            rightPadding: 0
            onToggled: rowDelegate.toggleBatchChecked(model.compositeKey)
        }

        // Breeze monochrome/semantic subject icon
        Kirigami.Icon {
            Layout.alignment: rowDelegate.compactDensity ? Qt.AlignVCenter : Qt.AlignTop
            Layout.topMargin: rowDelegate.compactDensity ? 0 : 2
            source: rowDelegate.subjectIconName(model.subjectType, model.forge)
            implicitWidth: rowDelegate.compactDensity ? Kirigami.Units.iconSizes.small : 20
            implicitHeight: rowDelegate.compactDensity ? Kirigami.Units.iconSizes.small : 20
            color: rowDelegate.subjectIconColor(model.subjectType, model.state, model.urgency, Boolean(model.unread))
            isMask: true
        }

        // ---- Mode A: Comfortable 2-Line Density ----
        ColumnLayout {
            visible: !rowDelegate.compactDensity
            Layout.fillWidth: true
            spacing: 3

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    Layout.fillWidth: true
                    text: model.title
                    font.weight: model.unread ? Font.DemiBold : Font.Normal
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                    color: Kirigami.Theme.textColor
                }

                QQC2.Label {
                    text: model.relativeTime
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    visible: !hoverActions.visible
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 2
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 1

                QQC2.Label {
                    visible: (model.identifier || "").length > 0
                    text: model.identifier || ""
                    font.family: Kirigami.Theme.fixedWidthFont.family
                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                    color: Kirigami.Theme.disabledTextColor
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    text: {
                        let parts = []
                        if (model.groupBy !== "REPOSITORY" && model.repoFullName) {
                            parts.push(model.repoFullName)
                        }
                        if (model.actorLogin) {
                            parts.push("@" + model.actorLogin)
                        } else if (model.groupBy === "REPOSITORY" && model.accountPlatform) {
                            parts.push(model.accountPlatform)
                        }
                        return parts.join(" · ")
                    }
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                    color: Kirigami.Theme.disabledTextColor
                }

                // Compact inline CI indicator when enriched checks exist
                RowLayout {
                    visible: !hoverActions.visible && (model.checksTotal || 0) > 0
                    spacing: 2

                    Kirigami.Icon {
                        source: model.checksStatus === "failure" ? "window-close-symbolic" : "checkmark-symbolic"
                        implicitWidth: 12
                        implicitHeight: 12
                        isMask: true
                        color: model.checksStatus === "failure"
                            ? Kirigami.Theme.negativeTextColor
                            : (model.checksStatus === "success" ? Kirigami.Theme.positiveTextColor : Kirigami.Theme.neutralTextColor)
                    }

                    QQC2.Label {
                        text: (model.checksPassed || 0) + "/" + (model.checksTotal || 0)
                        font: Kirigami.Theme.smallFont
                        color: model.checksStatus === "failure"
                            ? Kirigami.Theme.negativeTextColor
                            : Kirigami.Theme.disabledTextColor
                    }
                }

                StatusChip {
                    visible: !hoverActions.visible && (model.urgency === "urgent" || model.urgency === "high" || (model.reason || "").length > 0)
                    text: model.urgency === "urgent" ? "Urgent" : rowDelegate.reasonLabel(model.reason)
                    tone: rowDelegate.urgencyTone(model.urgency, model.reason)
                    subtle: true
                }

                RowLayout {
                    visible: !hoverActions.visible && (model.commentCount || 0) > 0
                    spacing: 2

                    Kirigami.Icon {
                        source: "dialog-messages"
                        implicitWidth: 12
                        implicitHeight: 12
                        color: Kirigami.Theme.disabledTextColor
                        isMask: true
                    }

                    QQC2.Label {
                        text: String(model.commentCount)
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.disabledTextColor
                    }
                }
            }
        }

        // ---- Mode B: Compact 1-Line High-Density Row ----
        RowLayout {
            visible: rowDelegate.compactDensity
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing + 2

            QQC2.Label {
                visible: (model.identifier || "").length > 0
                text: model.identifier || ""
                font.family: Kirigami.Theme.fixedWidthFont.family
                font.pointSize: Kirigami.Theme.smallFont.pointSize
                color: Kirigami.Theme.disabledTextColor
            }

            QQC2.Label {
                Layout.fillWidth: true
                text: model.title
                font.weight: model.unread ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
                maximumLineCount: 1
                color: Kirigami.Theme.textColor
            }

            StatusChip {
                visible: !hoverActions.visible && (model.urgency === "urgent" || model.urgency === "high" || (model.reason || "").length > 0)
                text: model.urgency === "urgent" ? "Urgent" : rowDelegate.reasonLabel(model.reason)
                tone: rowDelegate.urgencyTone(model.urgency, model.reason)
                subtle: true
            }

            QQC2.Label {
                visible: !hoverActions.visible
                text: model.relativeTime
                font: Kirigami.Theme.smallFont
                color: Kirigami.Theme.disabledTextColor
            }
        }

        // Hover quick actions (strictly <= 2 monochrome icons per KDE HIG; hidden in DemoMode & Multi-Select)
        RowLayout {
            id: hoverActions
            visible: rowDelegate.hovered && !DemoMode && !rowDelegate.multiSelectMode
            spacing: 2

            QQC2.ToolButton {
                visible: Boolean(model.unread)
                icon.name: "mail-mark-read"
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.markRead
                onClicked: rowDelegate.markReadClicked(model.accountId, model.id)
            }

            QQC2.ToolButton {
                visible: rowDelegate.hasDoneAction
                icon.name: model.doneSemantics === "delete_remote"
                    ? "edit-delete"
                    : (model.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: model.doneSemantics === "delete_remote"
                    ? (I18n.strings.deleteMessage + "…")
                    : (model.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
                onClicked: rowDelegate.doneClicked(model.accountId, model.id, model.doneSemantics)
            }
        }
    }
}

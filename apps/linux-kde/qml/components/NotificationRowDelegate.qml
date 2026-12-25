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

    signal activated(string compositeKey)
    signal markReadClicked(string accountId, string notificationId)
    signal doneClicked(string accountId, string notificationId, string doneSemantics)
    signal openClicked(string accountId, string notificationId)

    highlighted: selected
    hoverEnabled: true
    padding: Kirigami.Units.smallSpacing + 2

    function subjectIconName(subjectType, forge) {
        switch (subjectType) {
        case "PullRequest": return "vcs-merge-request"
        case "Issue": return "view-pim-tasks"
        case "Alert": return "dialog-warning-symbolic"
        case "CheckSuite":
        case "WorkflowRun": return "run-build"
        case "Release": return "package-x-generic"
        case "FeedEntry": return "application-rss+xml"
        case "Message": return "notifications"
        case "ChangeList": return "vcs-diff"
        default:
            if (forge === "sentry") return "dialog-warning-symbolic"
            if (forge === "feed") return "application-rss+xml"
            if (forge === "gotify" || forge === "ntfy") return "notifications"
            return "vcs-branch"
        }
    }

    function subjectIconColor(subjectType, state, urgency) {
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
            return Kirigami.Theme.linkColor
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
        default: return reason ? reason.replace(/_/g, " ") : ""
        }
    }

    function urgencyTone(urgency, reason) {
        if (urgency === "urgent" || reason === "security_alert") return "negative"
        if (urgency === "high" || reason === "ci_activity") return "warning"
        if (reason === "review_requested" || reason === "approval_requested") return "accent"
        return "neutral"
    }

    onClicked: activated(model.compositeKey)

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing + 2

        // Unread indicator dot (Breeze accent linkColor for high contrast on both Light & Dark)
        Rectangle {
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: Kirigami.Units.smallSpacing + 3
            width: 8
            height: 8
            radius: 4
            color: Kirigami.Theme.linkColor
            opacity: model.unread ? 1.0 : 0.0
        }

        // Breeze symbolic subject icon
        Kirigami.Icon {
            Layout.alignment: Qt.AlignTop
            Layout.topMargin: 2
            source: rowDelegate.subjectIconName(model.subjectType, model.forge)
            implicitWidth: Kirigami.Units.iconSizes.smallMedium
            implicitHeight: Kirigami.Units.iconSizes.smallMedium
            color: rowDelegate.subjectIconColor(model.subjectType, model.state, model.urgency)
            isMask: true
        }

        // Main two-line content column
        ColumnLayout {
            Layout.fillWidth: true
            spacing: 3

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    Layout.fillWidth: true
                    text: model.title
                    font.bold: model.unread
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
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    visible: model.identifier && model.identifier.length > 0
                    text: model.identifier
                    font.pointSize: Kirigami.Theme.smallFont.pointSize
                    font.family: "monospace"
                    color: Kirigami.Theme.disabledTextColor
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    text: {
                        let parts = []
                        if (model.repoFullName) parts.push(model.repoFullName)
                        if (model.actorLogin) parts.push("@" + model.actorLogin)
                        return parts.join(" · ")
                    }
                    font: Kirigami.Theme.smallFont
                    elide: Text.ElideRight
                    color: Kirigami.Theme.disabledTextColor
                }

                StatusChip {
                    visible: !hoverActions.visible && (model.urgency === "urgent" || model.urgency === "high" || model.reason.length > 0)
                    text: model.urgency === "urgent" ? "Urgent" : rowDelegate.reasonLabel(model.reason)
                    tone: rowDelegate.urgencyTone(model.urgency, model.reason)
                }

                RowLayout {
                    visible: !hoverActions.visible && model.commentCount > 0
                    spacing: 2

                    Kirigami.Icon {
                        source: "dialog-messages"
                        implicitWidth: Kirigami.Units.iconSizes.small * 0.75
                        implicitHeight: Kirigami.Units.iconSizes.small * 0.75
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

        // Hover quick actions
        RowLayout {
            id: hoverActions
            visible: rowDelegate.hovered && !DemoMode
            spacing: 2

            QQC2.ToolButton {
                visible: model.unread
                icon.name: "mail-mark-read"
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.markRead
                onClicked: rowDelegate.markReadClicked(model.accountId, model.id)
            }

            QQC2.ToolButton {
                visible: model.doneSemantics === "archive_inbox"
                    || model.doneSemantics === "mark_done"
                    || model.doneSemantics === "local_dismiss"
                    || model.doneSemantics === "delete_remote"
                icon.name: model.doneSemantics === "delete_remote"
                    ? "edit-delete"
                    : (model.doneSemantics === "local_dismiss" ? "list-remove" : "dialog-ok-apply")
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: model.doneSemantics === "delete_remote"
                    ? I18n.strings.deleteMessage
                    : (model.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
                onClicked: rowDelegate.doneClicked(model.accountId, model.id, model.doneSemantics)
            }

            QQC2.ToolButton {
                icon.name: "internet-web-browser"
                display: QQC2.AbstractButton.IconOnly
                QQC2.ToolTip.visible: hovered
                QQC2.ToolTip.text: I18n.strings.openInBrowser
                onClicked: rowDelegate.openClicked(model.accountId, model.id)
            }
        }
    }
}

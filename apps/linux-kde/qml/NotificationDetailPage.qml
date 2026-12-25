import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import "components" as Ui

Kirigami.ScrollablePage {
    id: detailPage

    signal deleteMessageRequested(string accountId, string notificationId, string title)

    readonly property var item: Core.selectedNotification || ({})
    readonly property bool hasSelection: item && (item.compositeKey || "").length > 0
    readonly property string doneSemantics: item.doneSemantics || "none"
    readonly property bool hasDoneAction: doneSemantics === "archive_inbox"
        || doneSemantics === "mark_done"
        || doneSemantics === "local_dismiss"
        || doneSemantics === "delete_remote"

    title: hasSelection
        ? ((item.identifier && item.identifier.length > 0 ? item.identifier + " · " : "") + (item.repoFullName || item.title))
        : I18n.strings.detailEmptyTitle

    Kirigami.Theme.colorSet: Kirigami.Theme.Window

    function stateTone(state) {
        switch (state) {
        case "merged":
        case "completed":
        case "resolved":
        case "success":
            return "positive"
        case "failure":
        case "action_required":
        case "cancelled":
        case "timed_out":
            return "negative"
        case "open":
        case "reopened":
            return "accent"
        case "draft":
        case "pending":
        case "in_progress":
            return "warning"
        default:
            return "neutral"
        }
    }

    function reviewerTone(state) {
        switch (state) {
        case "approved": return "positive"
        case "changes_requested": return "negative"
        case "commented": return "accent"
        default: return "warning"
        }
    }

    function reviewerLabel(state) {
        switch (state) {
        case "approved": return "Approved"
        case "changes_requested": return "Changes Requested"
        case "commented": return "Commented"
        case "dismissed": return "Dismissed"
        default: return "Pending Review"
        }
    }

    function reactionGlyph(content) {
        switch (content) {
        case "thumbs_up": return "👍"
        case "thumbs_down": return "👎"
        case "laugh": return "😄"
        case "hooray": return "🎉"
        case "confused": return "😕"
        case "heart": return "❤️"
        case "rocket": return "🚀"
        case "eyes": return "👀"
        default: return content
        }
    }

    // Capability-driven flat KF6 actions (zero misleading buttons!)
    actions: [
        Kirigami.Action {
            visible: detailPage.hasSelection && Boolean(detailPage.item.unread)
            text: I18n.strings.markRead
            icon.name: "mail-mark-read"
            onTriggered: Core.markAsRead(detailPage.item.accountId, detailPage.item.id)
        },
        Kirigami.Action {
            visible: detailPage.hasSelection && detailPage.hasDoneAction
            text: detailPage.doneSemantics === "delete_remote"
                ? I18n.strings.deleteMessage
                : (detailPage.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
            icon.name: detailPage.doneSemantics === "delete_remote"
                ? "edit-delete"
                : (detailPage.doneSemantics === "local_dismiss" ? "list-remove" : "dialog-ok-apply")
            onTriggered: {
                if (detailPage.doneSemantics === "delete_remote") {
                    detailPage.deleteMessageRequested(detailPage.item.accountId, detailPage.item.id, detailPage.item.title)
                } else {
                    Core.markAsDone(detailPage.item.accountId, detailPage.item.id)
                }
            }
        },
        Kirigami.Action {
            visible: detailPage.hasSelection && Boolean(detailPage.item.canResolve)
            text: I18n.strings.resolve
            icon.name: "checkmark"
            onTriggered: Core.resolveNotification(detailPage.item.accountId, detailPage.item.id)
        },
        Kirigami.Action {
            visible: detailPage.hasSelection
            text: I18n.strings.openInBrowser
            icon.name: "internet-web-browser"
            onTriggered: Core.openNotification(detailPage.item.accountId, detailPage.item.id)
        },
        Kirigami.Action {
            visible: detailPage.hasSelection
            text: I18n.strings.copyLink
            icon.name: "edit-copy"
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: Core.copyNotificationLink(detailPage.item.accountId, detailPage.item.id)
        },
        Kirigami.Action {
            visible: detailPage.hasSelection && Boolean(detailPage.item.canUnsubscribe)
            text: I18n.strings.unsubscribe
            icon.name: "notifications-disabled"
            displayHint: Kirigami.DisplayHint.AlwaysHide
            onTriggered: Core.unsubscribeNotification(detailPage.item.accountId, detailPage.item.id)
        }
    ]

    Kirigami.PlaceholderMessage {
        anchors.centerIn: parent
        width: parent.width - Kirigami.Units.largeSpacing * 4
        visible: !detailPage.hasSelection
        icon.name: "mail-read"
        text: I18n.strings.detailEmptyTitle
        explanation: I18n.strings.detailEmptyDesc
    }

    ColumnLayout {
        visible: detailPage.hasSelection
        width: parent.width
        spacing: Kirigami.Units.largeSpacing

        // 1. Hero Header Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing + 2

                // Top badges row: Identifier + State + Urgency + Platform
                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Ui.StatusChip {
                        visible: (detailPage.item.identifier || "").length > 0
                        text: detailPage.item.identifier || ""
                        tone: "neutral"
                    }

                    Ui.StatusChip {
                        visible: (detailPage.item.state || "").length > 0
                        text: (detailPage.item.state || "").replace(/_/g, " ").toUpperCase()
                        tone: detailPage.stateTone(detailPage.item.state || "")
                    }

                    Ui.StatusChip {
                        visible: detailPage.item.urgency === "urgent" || detailPage.item.urgency === "high"
                        text: (detailPage.item.urgency || "").toUpperCase()
                        iconName: "dialog-warning-symbolic"
                        tone: detailPage.item.urgency === "urgent" ? "negative" : "warning"
                    }

                    Ui.StatusChip {
                        visible: Boolean(detailPage.item.isStacked) && (detailPage.item.stackDepth || 0) > 1
                        text: "Stack " + (detailPage.item.stackPosition || 1) + " / " + (detailPage.item.stackDepth || 1)
                        iconName: "vcs-branch"
                        tone: "accent"
                    }

                    Ui.StatusChip {
                        visible: (detailPage.item.accountPlatform || "").length > 0
                        text: detailPage.item.accountPlatform || ""
                        tone: "neutral"
                    }
                }

                // Title
                Kirigami.Heading {
                    Layout.fillWidth: true
                    text: detailPage.item.title || ""
                    level: 2
                    wrapMode: Text.Wrap
                }

                // Actor + Repository + Timestamp Row
                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing + 2

                    Components.Avatar {
                        name: detailPage.item.actorName || detailPage.item.actorLogin || detailPage.item.repoOwnerLogin || "F"
                        source: detailPage.item.actorAvatarUrl || detailPage.item.repoOwnerAvatarUrl || ""
                        implicitWidth: Kirigami.Units.iconSizes.medium
                        implicitHeight: Kirigami.Units.iconSizes.medium
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 2

                        RowLayout {
                            spacing: Kirigami.Units.smallSpacing

                            QQC2.Label {
                                text: (detailPage.item.actorName
                                    || (detailPage.item.actorLogin ? "@" + detailPage.item.actorLogin : (detailPage.item.repoOwnerLogin || detailPage.item.forge)))
                                    || ""
                                font.bold: true
                            }

                            Ui.StatusChip {
                                visible: Boolean(detailPage.item.actorIsBot)
                                text: "BOT"
                                tone: "neutral"
                            }

                            QQC2.Label {
                                text: detailPage.item.relativeTime ? ("· " + detailPage.item.relativeTime) : ""
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: (detailPage.item.repoFullName || "") + (detailPage.item.commentCount > 0 ? (" · " + detailPage.item.commentCount + " comments") : "")
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                            elide: Text.ElideRight
                        }
                    }
                }

                // Local watermark read-state disclosure
                Kirigami.InlineMessage {
                    Layout.fillWidth: true
                    visible: detailPage.item.readStateOwnership === "local_watermark"
                    type: Kirigami.MessageType.Information
                    text: I18n.strings.localWatermarkHint
                }
            }
        }

        // 2. Excerpt / Summary Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: (detailPage.item.excerpt || "").length > 0
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Heading {
                    text: I18n.strings.summary
                    level: 4
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    text: detailPage.item.excerpt || ""
                    wrapMode: Text.Wrap
                    textFormat: Text.PlainText
                }
            }
        }

        // 3. CI Checks Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: (detailPage.item.checksTotal || 0) > 0 || (detailPage.item.checksStatus || "").length > 0
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                RowLayout {
                    Layout.fillWidth: true

                    Kirigami.Heading {
                        text: I18n.strings.ciChecks
                        level: 4
                        Layout.fillWidth: true
                    }

                    Ui.StatusChip {
                        text: (detailPage.item.checksStatus || "pending").toUpperCase()
                        tone: detailPage.item.checksStatus === "success"
                            ? "positive"
                            : (detailPage.item.checksStatus === "failure" ? "negative" : "warning")
                    }
                }

                QQC2.ProgressBar {
                    Layout.fillWidth: true
                    from: 0
                    to: Math.max(1, detailPage.item.checksTotal || 1)
                    value: detailPage.item.checksPassed || 0
                }

                QQC2.Label {
                    text: (detailPage.item.checksPassed || 0) + " passed · "
                        + (detailPage.item.checksFailed || 0) + " failed · "
                        + (detailPage.item.checksTotal || 0) + " total"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                }
            }
        }

        // 4. Reviewers Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: Boolean((detailPage.item.reviewers && detailPage.item.reviewers.length > 0)
                || (detailPage.item.reviewDecision || "").length > 0)
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                RowLayout {
                    Layout.fillWidth: true

                    Kirigami.Heading {
                        text: I18n.strings.reviewers
                        level: 4
                        Layout.fillWidth: true
                    }

                    Ui.StatusChip {
                        visible: (detailPage.item.reviewDecision || "").length > 0
                        text: (detailPage.item.reviewDecision || "").replace(/_/g, " ")
                        tone: detailPage.reviewerTone(detailPage.item.reviewDecision || "")
                    }
                }

                Repeater {
                    model: detailPage.item.reviewers || []

                    delegate: RowLayout {
                        required property var modelData
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing + 2

                        Components.Avatar {
                            name: modelData.user || "?"
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: "@" + (modelData.user || "")
                        }

                        QQC2.Label {
                            visible: (modelData.totalThreads || 0) > 0
                            text: (modelData.resolvedThreads || 0) + "/" + (modelData.totalThreads || 0) + " threads"
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                        }

                        Ui.StatusChip {
                            text: detailPage.reviewerLabel(modelData.state || "pending")
                            tone: detailPage.reviewerTone(modelData.state || "pending")
                        }
                    }
                }
            }
        }

        // 5. Labels & Milestone Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: Boolean((detailPage.item.labels && detailPage.item.labels.length > 0)
                || (detailPage.item.milestoneTitle || "").length > 0)
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Heading {
                    text: I18n.strings.labelsAndMilestone
                    level: 4
                }

                Flow {
                    Layout.fillWidth: true
                    visible: Boolean(detailPage.item.labels && detailPage.item.labels.length > 0)
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: detailPage.item.labels || []

                        delegate: Kirigami.Chip {
                            required property var modelData
                            text: modelData.name || ""
                            checkable: false
                            closable: false
                        }
                    }
                }

                RowLayout {
                    visible: (detailPage.item.milestoneTitle || "").length > 0
                    spacing: Kirigami.Units.smallSpacing

                    Kirigami.Icon {
                        source: "flag"
                        implicitWidth: Kirigami.Units.iconSizes.small
                        implicitHeight: Kirigami.Units.iconSizes.small
                        isMask: true
                    }

                    QQC2.Label {
                        text: detailPage.item.milestoneTitle || ""
                    }
                }
            }
        }

        // 6. Structured Issue Fields & Sub-Issues Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: Boolean((detailPage.item.issueFields && detailPage.item.issueFields.length > 0)
                || (detailPage.item.subIssuesTotal || 0) > 0
                || (detailPage.item.issueStatusName || "").length > 0)
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Heading {
                    text: I18n.strings.details
                    level: 4
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: Kirigami.Units.largeSpacing
                    rowSpacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: detailPage.item.issueFields || []

                        delegate: RowLayout {
                            required property var modelData
                            Layout.columnSpan: 2
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.largeSpacing

                            QQC2.Label {
                                text: modelData.name || ""
                                font.pointSize: Kirigami.Theme.smallFont.pointSize
                                font.bold: true
                                color: Kirigami.Theme.disabledTextColor
                                Layout.preferredWidth: Kirigami.Units.gridUnit * 6
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: modelData.value || ""
                                wrapMode: Text.Wrap
                            }
                        }
                    }
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    visible: (detailPage.item.subIssuesTotal || 0) > 0
                    spacing: 4

                    QQC2.Label {
                        text: "Sub-issues: " + (detailPage.item.subIssuesCompleted || 0) + " / " + (detailPage.item.subIssuesTotal || 0)
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.disabledTextColor
                    }

                    QQC2.ProgressBar {
                        Layout.fillWidth: true
                        from: 0
                        to: Math.max(1, detailPage.item.subIssuesTotal || 1)
                        value: detailPage.item.subIssuesCompleted || 0
                    }
                }
            }
        }

        // 7. Reactions Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            visible: Boolean(detailPage.item.reactions && detailPage.item.reactions.length > 0)
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Heading {
                    text: I18n.strings.reactions
                    level: 4
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: detailPage.item.reactions || []

                        delegate: Ui.StatusChip {
                            required property var modelData
                            text: detailPage.reactionGlyph(modelData.content || "") + " " + (modelData.count || 0)
                            tone: "neutral"
                        }
                    }
                }
            }
        }

        // 8. Source & Metadata Summary Card
        Kirigami.AbstractCard {
            Layout.fillWidth: true
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Heading {
                    text: I18n.strings.details
                    level: 4
                }

                GridLayout {
                    Layout.fillWidth: true
                    columns: 2
                    columnSpacing: Kirigami.Units.largeSpacing
                    rowSpacing: Kirigami.Units.smallSpacing

                    QQC2.Label {
                        text: "Repository"
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: detailPage.item.repoFullName || "—"
                        elide: Text.ElideRight
                    }

                    QQC2.Label {
                        text: "Source"
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: (detailPage.item.accountPlatform || detailPage.item.forge || "—")
                            + (detailPage.item.accountLogin ? (" (@" + detailPage.item.accountLogin + ")") : "")
                        elide: Text.ElideRight
                    }

                    QQC2.Label {
                        text: "Reason"
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: (detailPage.item.reason || "—").replace(/_/g, " ")
                    }

                    QQC2.Label {
                        text: "Read State"
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.bold: true
                        color: Kirigami.Theme.disabledTextColor
                    }
                    QQC2.Label {
                        Layout.fillWidth: true
                        text: detailPage.item.readStateOwnership === "local_watermark"
                            ? "Local watermark (non-destructive)"
                            : "Synchronized with server"
                    }
                }
            }
        }

        Item { Layout.preferredHeight: Kirigami.Units.largeSpacing }
    }
}

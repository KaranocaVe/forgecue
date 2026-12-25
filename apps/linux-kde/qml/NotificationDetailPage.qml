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
    readonly property int checksPending: Math.max(
        0,
        (item.checksTotal || 0) - (item.checksPassed || 0) - (item.checksFailed || 0)
    )

    title: hasSelection
        ? ((item.identifier && item.identifier.length > 0 ? item.identifier + " · " : "") + (item.repoFullName || item.title))
        : I18n.strings.detailEmptyTitle

    Kirigami.Theme.colorSet: Kirigami.Theme.Window
    Kirigami.Theme.inherit: false
    leftPadding: Kirigami.Units.largeSpacing * 1.5
    rightPadding: Kirigami.Units.largeSpacing * 1.5
    topPadding: Kirigami.Units.largeSpacing * 1.5
    bottomPadding: Kirigami.Units.largeSpacing * 1.5

    // Reusable Breeze View-surface card over Window canvas
    component DetailCard: Rectangle {
        default property alias body: cardCol.data
        Layout.fillWidth: true
        implicitHeight: cardCol.implicitHeight + Kirigami.Units.largeSpacing * 3
        radius: Kirigami.Units.cornerRadius
        Kirigami.Theme.colorSet: Kirigami.Theme.View
        Kirigami.Theme.inherit: false
        color: Kirigami.Theme.backgroundColor
        border.width: 1
        border.color: Kirigami.ColorUtils.linearInterpolation(
            Kirigami.Theme.backgroundColor,
            Kirigami.Theme.textColor,
            ThemeCtrl.isDark ? 0.16 : 0.14
        )

        ColumnLayout {
            id: cardCol
            anchors {
                fill: parent
                margins: Kirigami.Units.largeSpacing * 1.5
            }
            spacing: Kirigami.Units.smallSpacing + 4
        }
    }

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

    function doneSemanticsDescription(sem) {
        switch (sem) {
        case "archive_inbox": return "Archive / Mark as Done"
        case "mark_done": return "Mark as Done"
        case "local_dismiss": return "Local dismiss (non-destructive)"
        case "delete_remote": return "Remote delete (confirmation required)"
        default: return "Read-only / browser open"
        }
    }

    function reactionIcon(content) {
        switch (content) {
        case "thumbs_up": return "go-up"
        case "thumbs_down": return "go-down"
        case "hooray": return "draw-star"
        case "heart": return "favorite"
        case "rocket": return "run-build"
        case "eyes": return "view-visible"
        case "laugh": return "face-smile"
        default: return "favorite"
        }
    }

    function reactionText(content, count) {
        switch (content) {
        case "thumbs_up": return "+1 · " + count
        case "thumbs_down": return "-1 · " + count
        default: return String(count)
        }
    }

    // 100% Verified Monochrome Breeze Actions (red edit-delete ONLY for Gotify delete_remote)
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
                ? (I18n.strings.deleteMessage + "…")
                : (detailPage.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
            icon.name: detailPage.doneSemantics === "delete_remote"
                ? "edit-delete"
                : (detailPage.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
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
            icon.name: "task-complete"
            onTriggered: Core.resolveNotification(detailPage.item.accountId, detailPage.item.id)
        },
        Kirigami.Action {
            visible: detailPage.hasSelection
            text: I18n.strings.openInBrowser
            icon.name: "external-link-symbolic"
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

        // ---- Card 1: Hero Summary + Excerpt + Subtle Watermark Provenance ----
        DetailCard {
            // Meta badge strip
            Flow {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Ui.StatusChip {
                    visible: (detailPage.item.identifier || "").length > 0
                    text: detailPage.item.identifier || ""
                    tone: "neutral"
                    monospace: true
                }

                Ui.StatusChip {
                    visible: (detailPage.item.state || "").length > 0
                    text: (detailPage.item.state || "").replace(/_/g, " ").toUpperCase()
                    tone: detailPage.stateTone(detailPage.item.state || "")
                }

                Ui.StatusChip {
                    visible: detailPage.item.urgency === "urgent" || detailPage.item.urgency === "high"
                    text: (detailPage.item.urgency || "").toUpperCase()
                    iconName: "security-medium"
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
                    subtle: true
                }
            }

            // Title
            Kirigami.Heading {
                Layout.fillWidth: true
                text: detailPage.item.title || ""
                level: 2
                type: Kirigami.Heading.Primary
                font.weight: Font.DemiBold
                wrapMode: Text.Wrap
            }

            // Author & Context Row
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.mediumSpacing + 2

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
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.Label {
                            text: (detailPage.item.actorName
                                || (detailPage.item.actorLogin ? "@" + detailPage.item.actorLogin : (detailPage.item.repoOwnerLogin || detailPage.item.forge)))
                                || ""
                            font.weight: Font.DemiBold
                            color: Kirigami.Theme.textColor
                        }

                        QQC2.Label {
                            visible: Boolean(detailPage.item.actorName && detailPage.item.actorLogin)
                            text: "@" + (detailPage.item.actorLogin || "")
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                        }

                        Ui.StatusChip {
                            visible: Boolean(detailPage.item.actorIsBot)
                            text: "BOT"
                            tone: "neutral"
                            subtle: true
                        }

                        QQC2.Label {
                            visible: (detailPage.item.relativeTime || "").length > 0
                            text: "· " + (detailPage.item.relativeTime || "")
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                        }

                        Item { Layout.fillWidth: true }
                    }

                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        Kirigami.Icon {
                            source: detailPage.item.containerKind === "feed"
                                ? "feed-subscribe"
                                : (detailPage.item.containerKind === "application" ? "notifications-symbolic" : "folder-git")
                            implicitWidth: 14
                            implicitHeight: 14
                            isMask: true
                            color: Kirigami.Theme.disabledTextColor
                        }

                        QQC2.Label {
                            text: detailPage.item.repoFullName || ""
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                            elide: Text.ElideRight
                        }

                        RowLayout {
                            visible: (detailPage.item.commentCount || 0) > 0
                            spacing: 3

                            QQC2.Label {
                                text: "·"
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Kirigami.Icon {
                                source: "dialog-messages"
                                implicitWidth: 13
                                implicitHeight: 13
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                            }

                            QQC2.Label {
                                text: (detailPage.item.commentCount || 0) + " comments"
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }

                        QQC2.Label {
                            visible: (detailPage.item.linkedIssuesCount || 0) > 0
                            text: "· " + (detailPage.item.linkedIssuesCount || 0) + " linked"
                            font: Kirigami.Theme.smallFont
                            color: Kirigami.Theme.disabledTextColor
                        }

                        Item { Layout.fillWidth: true }
                    }
                }
            }

            // Integrated Excerpt / Body Preview (shown cleanly whenever available)
            Kirigami.Separator {
                visible: (detailPage.item.excerpt || "").length > 0
                Layout.fillWidth: true
            }

            Kirigami.SelectableLabel {
                visible: (detailPage.item.excerpt || "").length > 0
                Layout.fillWidth: true
                text: detailPage.item.excerpt || ""
                wrapMode: Text.WordWrap
                textFormat: Text.PlainText
                color: Kirigami.Theme.textColor
            }

            // Quiet 1-line Local Watermark provenance footer (replaces loud blue InlineMessage box!)
            Kirigami.Separator {
                visible: detailPage.item.readStateOwnership === "local_watermark"
                Layout.fillWidth: true
            }

            RowLayout {
                visible: detailPage.item.readStateOwnership === "local_watermark"
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing

                Kirigami.Icon {
                    source: "help-hint"
                    implicitWidth: 14
                    implicitHeight: 14
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    text: I18n.strings.localWatermarkShort
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    elide: Text.ElideRight
                }

                Kirigami.ContextualHelpButton {
                    toolTipText: I18n.strings.localWatermarkHint
                }
            }
        }

        // ---- Card 2: CI Checks & Build Status ----
        DetailCard {
            visible: (detailPage.item.checksTotal || 0) > 0 || (detailPage.item.checksStatus || "").length > 0

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                Kirigami.Icon {
                    source: "run-build"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: Kirigami.Units.iconSizes.small
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                Kirigami.Heading {
                    text: I18n.strings.ciChecks
                    level: 4
                    Layout.fillWidth: true
                }

                Ui.StatusChip {
                    text: {
                        const total = detailPage.item.checksTotal || 0
                        const passed = detailPage.item.checksPassed || 0
                        const failed = detailPage.item.checksFailed || 0
                        if (total > 0 && failed === 0 && detailPage.checksPending === 0) {
                            return "ALL CHECKS PASSED"
                        }
                        if (total > 0) {
                            return passed + " / " + total + " PASSED"
                        }
                        return (detailPage.item.checksStatus || "pending").toUpperCase()
                    }
                    tone: detailPage.item.checksStatus === "success"
                        ? "positive"
                        : (detailPage.item.checksStatus === "failure" ? "negative" : "warning")
                }
            }

            // Crisp segmented Breeze check bar (passed green + failed red + muted pending track)
            Rectangle {
                Layout.fillWidth: true
                implicitHeight: 7
                radius: 3.5
                color: Qt.alpha(Kirigami.Theme.textColor, 0.12)
                clip: true

                Row {
                    anchors.fill: parent
                    readonly property int totalChecks: Math.max(1, detailPage.item.checksTotal || 1)

                    Rectangle {
                        width: Math.round(parent.width * ((detailPage.item.checksPassed || 0) / parent.totalChecks))
                        height: parent.height
                        color: Kirigami.Theme.positiveTextColor
                    }

                    Rectangle {
                        width: Math.round(parent.width * ((detailPage.item.checksFailed || 0) / parent.totalChecks))
                        height: parent.height
                        color: Kirigami.Theme.negativeTextColor
                    }
                }
            }

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing

                RowLayout {
                    spacing: 4
                    Kirigami.Icon {
                        source: "checkmark-symbolic"
                        implicitWidth: 14
                        implicitHeight: 14
                        isMask: true
                        color: Kirigami.Theme.positiveTextColor
                    }
                    QQC2.Label {
                        text: (detailPage.item.checksPassed || 0) + " " + I18n.strings.passed
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.textColor
                    }
                }

                RowLayout {
                    visible: (detailPage.item.checksFailed || 0) > 0
                    spacing: 4
                    Kirigami.Icon {
                        source: "window-close-symbolic"
                        implicitWidth: 14
                        implicitHeight: 14
                        isMask: true
                        color: Kirigami.Theme.negativeTextColor
                    }
                    QQC2.Label {
                        text: (detailPage.item.checksFailed || 0) + " " + I18n.strings.failed
                        font.pointSize: Kirigami.Theme.smallFont.pointSize
                        font.weight: Font.DemiBold
                        color: Kirigami.Theme.negativeTextColor
                    }
                }

                RowLayout {
                    visible: detailPage.checksPending > 0
                    spacing: 4
                    Kirigami.Icon {
                        source: "chronometer"
                        implicitWidth: 14
                        implicitHeight: 14
                        isMask: true
                        color: Kirigami.Theme.neutralTextColor
                    }
                    QQC2.Label {
                        text: detailPage.checksPending + " " + I18n.strings.pending
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.disabledTextColor
                    }
                }

                Item { Layout.fillWidth: true }

                QQC2.Label {
                    text: (detailPage.item.checksTotal || 0) + " " + I18n.strings.checksTotal
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                }
            }
        }

        // ---- Card 3: Reviewers & Review Threads ----
        DetailCard {
            visible: Boolean((detailPage.item.reviewers && detailPage.item.reviewers.length > 0)
                || (detailPage.item.reviewDecision || "").length > 0)

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                Kirigami.Icon {
                    source: "vcs-merge-request"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: Kirigami.Units.iconSizes.small
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                Kirigami.Heading {
                    text: I18n.strings.reviewers
                    level: 4
                    Layout.fillWidth: true
                }

                Ui.StatusChip {
                    visible: (detailPage.item.reviewDecision || "").length > 0
                    text: detailPage.reviewerLabel(detailPage.item.reviewDecision || "")
                    tone: detailPage.reviewerTone(detailPage.item.reviewDecision || "")
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                spacing: 0

                Repeater {
                    model: detailPage.item.reviewers || []

                    delegate: ColumnLayout {
                        required property var modelData
                        required property int index
                        readonly property bool hasUnresolved: (modelData.totalThreads || 0) > (modelData.resolvedThreads || 0)

                        Layout.fillWidth: true
                        spacing: 0

                        Kirigami.Separator {
                            visible: index > 0
                            Layout.fillWidth: true
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            Layout.topMargin: Kirigami.Units.smallSpacing + 2
                            Layout.bottomMargin: Kirigami.Units.smallSpacing + 2
                            spacing: Kirigami.Units.mediumSpacing + 2

                            Components.Avatar {
                                name: modelData.user || "?"
                                implicitWidth: 24
                                implicitHeight: 24
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: "@" + (modelData.user || "")
                                font.weight: Font.Medium
                                color: Kirigami.Theme.textColor
                            }

                            Ui.StatusChip {
                                visible: (modelData.totalThreads || 0) > 0
                                text: (modelData.resolvedThreads || 0) + "/" + (modelData.totalThreads || 0) + " " + I18n.strings.threads
                                iconName: "dialog-messages"
                                tone: hasUnresolved ? "warning" : "neutral"
                                subtle: true
                            }

                            Ui.StatusChip {
                                text: detailPage.reviewerLabel(modelData.state || "pending")
                                tone: detailPage.reviewerTone(modelData.state || "pending")
                                subtle: true
                            }
                        }
                    }
                }
            }
        }

        // ---- Card 4: Consolidated Labels, Milestone & Reactions ----
        DetailCard {
            visible: Boolean(
                (detailPage.item.labels && detailPage.item.labels.length > 0)
                || (detailPage.item.milestoneTitle || "").length > 0
                || (detailPage.item.reactions && detailPage.item.reactions.length > 0)
            )

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                Kirigami.Icon {
                    source: "tag"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: Kirigami.Units.iconSizes.small
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                Kirigami.Heading {
                    text: I18n.strings.labelsAndMilestone
                    level: 4
                    Layout.fillWidth: true
                }
            }

            // Colored GitHub / Feed labels (blended WCAG-AA chips with leading color dots)
            Flow {
                Layout.fillWidth: true
                visible: Boolean(detailPage.item.labels && detailPage.item.labels.length > 0)
                spacing: Kirigami.Units.smallSpacing + 2

                Repeater {
                    model: detailPage.item.labels || []

                    delegate: Ui.StatusChip {
                        required property var modelData
                        text: modelData.name || ""
                        dotColor: modelData.colorHex || "3daee9"
                    }
                }
            }

            // Milestone + Reactions footer row
            Kirigami.Separator {
                visible: Boolean(detailPage.item.labels && detailPage.item.labels.length > 0)
                    && ((detailPage.item.milestoneTitle || "").length > 0
                        || (detailPage.item.reactions && detailPage.item.reactions.length > 0))
                Layout.fillWidth: true
            }

            RowLayout {
                visible: (detailPage.item.milestoneTitle || "").length > 0
                    || Boolean(detailPage.item.reactions && detailPage.item.reactions.length > 0)
                Layout.fillWidth: true
                spacing: Kirigami.Units.largeSpacing

                RowLayout {
                    visible: (detailPage.item.milestoneTitle || "").length > 0
                    spacing: Kirigami.Units.smallSpacing

                    Kirigami.Icon {
                        source: "flag"
                        implicitWidth: Kirigami.Units.iconSizes.small
                        implicitHeight: Kirigami.Units.iconSizes.small
                        isMask: true
                        color: Kirigami.Theme.disabledTextColor
                    }

                    QQC2.Label {
                        text: I18n.strings.milestone + ":"
                        font: Kirigami.Theme.smallFont
                        color: Kirigami.Theme.disabledTextColor
                    }

                    QQC2.Label {
                        text: detailPage.item.milestoneTitle || ""
                        font.weight: Font.DemiBold
                        color: Kirigami.Theme.textColor
                    }
                }

                Item { Layout.fillWidth: true }

                RowLayout {
                    visible: Boolean(detailPage.item.reactions && detailPage.item.reactions.length > 0)
                    spacing: Kirigami.Units.smallSpacing

                    Repeater {
                        model: detailPage.item.reactions || []

                        delegate: Ui.StatusChip {
                            required property var modelData
                            iconName: detailPage.reactionIcon(modelData.content || "")
                            text: detailPage.reactionText(modelData.content || "", modelData.count || 0)
                            tone: "neutral"
                        }
                    }
                }
            }
        }

        // ---- Card 5: Structured Issue Fields & Sub-Issues (Sentry / GitHub Issues / Linear) ----
        DetailCard {
            visible: Boolean(
                (detailPage.item.issueFields && detailPage.item.issueFields.length > 0)
                || (detailPage.item.subIssuesTotal || 0) > 0
                || (detailPage.item.issueStatusName || "").length > 0
            )

            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                Kirigami.Icon {
                    source: "view-pim-tasks"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: Kirigami.Units.iconSizes.small
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                Kirigami.Heading {
                    text: I18n.strings.issueFieldsTitle
                    level: 4
                    Layout.fillWidth: true
                }

                Ui.StatusChip {
                    visible: (detailPage.item.issueStatusName || "").length > 0
                    text: detailPage.item.issueStatusName || ""
                    tone: "accent"
                    subtle: true
                }
            }

            Kirigami.FormLayout {
                Layout.fillWidth: true
                wideMode: true
                visible: Boolean(detailPage.item.issueFields && detailPage.item.issueFields.length > 0)

                Repeater {
                    model: detailPage.item.issueFields || []

                    delegate: Kirigami.SelectableLabel {
                        required property var modelData
                        Kirigami.FormData.label: (modelData.name || "") + ":"
                        text: modelData.value || ""
                        wrapMode: Text.Wrap
                        Layout.fillWidth: true
                    }
                }
            }

            ColumnLayout {
                Layout.fillWidth: true
                visible: (detailPage.item.subIssuesTotal || 0) > 0
                spacing: 4

                QQC2.Label {
                    text: "Sub-issues: " + (detailPage.item.subIssuesCompleted || 0) + " of " + (detailPage.item.subIssuesTotal || 0) + " completed"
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

        // ---- Card 6: Source & Synchronization Details (Kirigami.FormLayout) ----
        DetailCard {
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                Kirigami.Icon {
                    source: "help-about-symbolic"
                    implicitWidth: Kirigami.Units.iconSizes.small
                    implicitHeight: Kirigami.Units.iconSizes.small
                    isMask: true
                    color: Kirigami.Theme.disabledTextColor
                }

                Kirigami.Heading {
                    text: I18n.strings.details
                    level: 4
                    Layout.fillWidth: true
                }
            }

            GridLayout {
                Layout.fillWidth: true
                columns: 2
                columnSpacing: Kirigami.Units.largeSpacing * 2
                rowSpacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    text: "Repository:"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                Kirigami.SelectableLabel {
                    text: detailPage.item.repoFullName || "—"
                    Layout.fillWidth: true
                }

                QQC2.Label {
                    text: "Source:"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC2.Label {
                    text: (detailPage.item.accountPlatform || detailPage.item.forge || "—")
                        + (detailPage.item.accountLogin ? (" (@" + detailPage.item.accountLogin + ")") : "")
                    elide: Text.ElideRight
                    Layout.fillWidth: true
                }

                QQC2.Label {
                    text: "Reason:"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC2.Label {
                    text: {
                        const raw = (detailPage.item.reason || "—").replace(/_/g, " ")
                        return raw.length > 0 ? raw.charAt(0).toUpperCase() + raw.slice(1) : "—"
                    }
                    Layout.fillWidth: true
                }

                QQC2.Label {
                    visible: (detailPage.item.linkedIssuesCount || 0) > 0
                    text: I18n.strings.linkedIssues + ":"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC2.Label {
                    visible: (detailPage.item.linkedIssuesCount || 0) > 0
                    text: (detailPage.item.linkedIssuesCount || 0) + " linked issue(s)"
                    Layout.fillWidth: true
                }

                QQC2.Label {
                    text: "Read state:"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC2.Label {
                    text: detailPage.item.readStateOwnership === "local_watermark"
                        ? "Local watermark (non-destructive)"
                        : "Synchronized with server"
                    Layout.fillWidth: true
                }

                QQC2.Label {
                    text: I18n.strings.availableActions + ":"
                    font: Kirigami.Theme.smallFont
                    color: Kirigami.Theme.disabledTextColor
                    Layout.minimumWidth: Kirigami.Units.gridUnit * 5.5
                    Layout.alignment: Qt.AlignVCenter
                }
                QQC2.Label {
                    text: detailPage.doneSemanticsDescription(detailPage.doneSemantics)
                        + (detailPage.item.canResolve ? " · Remote resolve" : "")
                    wrapMode: Text.Wrap
                    Layout.fillWidth: true
                }
            }
        }

        Item { Layout.preferredHeight: Kirigami.Units.smallSpacing }
    }
}

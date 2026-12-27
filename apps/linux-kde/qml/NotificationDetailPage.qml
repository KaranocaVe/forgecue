import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import "components" as Ui

Rectangle {
    id: detailPage

    property real headerBarHeight: 44
    property bool isWideLayout: true

    signal backRequested()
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

    // Deduplicate excerpt vs identical issueFields (Gotify Message, Sentry Culprit, Feed Summary)
    readonly property string rawExcerpt: String(item.excerpt || "")
    readonly property bool excerptIsCulpritField: {
        const ex = rawExcerpt.trim()
        if (ex.length === 0) return false
        const fields = item.issueFields || []
        for (let i = 0; i < fields.length; ++i) {
            const name = String(fields[i].name || "").trim().toLowerCase()
            const val = String(fields[i].value || "").trim()
            if (name === "culprit" && val === ex) {
                return true
            }
        }
        return false
    }
    readonly property string displayExcerpt: excerptIsCulpritField ? "" : rawExcerpt
    readonly property var displayIssueFields: {
        const fields = item.issueFields || []
        const ex = displayExcerpt.trim()
        if (ex.length === 0) return fields
        let out = []
        for (let i = 0; i < fields.length; ++i) {
            const val = String(fields[i].value || "").trim()
            if (val === ex) continue
            out.push(fields[i])
        }
        return out
    }
    readonly property int subIssuesCompletedClamped: Math.max(0, item.subIssuesCompleted || 0)

    readonly property string structuredFieldsTitle: {
        const cat = String(item.sourceCategory || "").toLowerCase()
        const fg = String(item.forge || "").toLowerCase()
        if (cat === "observability" || fg === "sentry") return I18n.strings.alertDetailsTitle
        if (cat === "push_relay" || fg === "gotify" || fg === "ntfy") return I18n.strings.messageDetailsTitle
        return I18n.strings.issueFieldsTitle
    }
    readonly property string structuredFieldsIcon: {
        const cat = String(item.sourceCategory || "").toLowerCase()
        const fg = String(item.forge || "").toLowerCase()
        if (cat === "observability" || fg === "sentry") return "dialog-warning"
        if (cat === "push_relay" || fg === "gotify" || fg === "ntfy") return "notifications-symbolic"
        return "view-pim-tasks"
    }

    readonly property string doneButtonLabel: detailPage.doneSemantics === "delete_remote"
        ? (I18n.strings.deleteMessage + "…")
        : (detailPage.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)

    TextMetrics {
        id: markReadMetrics
        font: Kirigami.Theme.defaultFont
        text: I18n.strings.markRead || ""
    }
    TextMetrics {
        id: doneBtnMetrics
        font: Kirigami.Theme.defaultFont
        text: detailPage.doneButtonLabel || ""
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

    readonly property bool detailToolBarFitsText: {
        if (!detailPage.isWideLayout || detailPage.width < 520) return false
        const titleBudget = Math.min(detailTitleHeading.implicitWidth, Math.max(96, Math.round(detailHeaderRow.width * 0.36)))
        const avail = detailHeaderRow.width - titleBudget - 24
        let needed = 34 // overflow button
        if (detailPage.hasSelection && Boolean(detailPage.item.unread)) {
            needed += markReadMetrics.advanceWidth + 40
        }
        if (detailPage.hasSelection && detailPage.hasDoneAction) {
            needed += doneBtnMetrics.advanceWidth + 40
        }
        if (detailPage.hasSelection && Boolean(detailPage.item.canResolve)) {
            needed += resolveBtnMetrics.advanceWidth + 40
        }
        if (detailPage.hasSelection) {
            needed += openBtnMetrics.advanceWidth + 40
        }
        return avail >= needed
    }

    // Unified Merkuro Mail / Marknote Breeze View Document Surface (NO gray card soup!)
    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false
    color: Kirigami.Theme.backgroundColor

    function cleanDemoHost(raw) {
        if (!raw) return ""
        return String(raw).replace(/^(?:127\.0\.0\.1|localhost|\[::1\])(?::\d+)?\//, "")
    }

    function isLoopbackHost(raw) {
        if (!raw) return false
        return /^(?:127\.0\.0\.1|localhost|\[::1\])(?::\d+)?$/.test(String(raw).trim())
    }

    // Deterministic theme-aware avatar palette guaranteeing >= 4.5:1 contrast in Light & Dark modes
    function avatarColor(seed) {
        const s = String(seed || "F")
        let h = 5381
        for (let i = 0; i < s.length; ++i) {
            h = (((h << 5) + h) + s.charCodeAt(i)) | 0
        }
        const lightPalette = [
            "#1d6fa5", "#217a4b", "#8e44ad", "#b45309",
            "#c0392b", "#0e7490", "#4f46e5", "#9d174d"
        ]
        const darkPalette = [
            "#7dd3fc", "#6ee7b7", "#d8b4fe", "#fcd34d",
            "#fca5a5", "#67e8f9", "#a5b4fc", "#f9a8d4"
        ]
        const palette = ThemeCtrl.isDark ? darkPalette : lightPalette
        return palette[(h >>> 0) % palette.length]
    }

    function stateColor(state) {
        switch (state) {
        case "merged":
        case "completed":
        case "resolved":
        case "success":
            return Kirigami.Theme.positiveTextColor
        case "failure":
        case "action_required":
        case "cancelled":
        case "timed_out":
            return detailPage.negativeFg
        case "open":
        case "reopened":
            return Kirigami.Theme.linkColor
        case "draft":
        case "pending":
        case "in_progress":
            return Kirigami.Theme.neutralTextColor
        default:
            return Kirigami.Theme.disabledTextColor
        }
    }

    function stateIcon(state) {
        switch (state) {
        case "merged":
        case "completed":
        case "resolved":
        case "success":
            return "checkmark-symbolic"
        case "failure":
        case "action_required":
        case "cancelled":
        case "timed_out":
            return "window-close-symbolic"
        case "draft":
        case "pending":
        case "in_progress":
            return "chronometer"
        default:
            return ""
        }
    }

    function stateLabel(state) {
        switch (state) {
        case "open":
        case "reopened": return I18n.strings.stateOpen
        case "merged": return I18n.strings.stateMerged
        case "closed": return I18n.strings.stateClosed
        case "completed": return I18n.strings.stateCompleted
        case "resolved": return I18n.strings.stateResolved
        case "success": return I18n.strings.stateSuccess
        case "failure": return I18n.strings.stateFailure
        case "draft": return I18n.strings.stateDraft
        case "pending":
        case "in_progress": return I18n.strings.statePending
        default: {
            if (!state) return ""
            const clean = state.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
        }
    }

    function reviewerColor(state) {
        switch (state) {
        case "approved": return Kirigami.Theme.positiveTextColor
        case "changes_requested": return detailPage.negativeFg
        case "commented": return Kirigami.Theme.linkColor
        case "dismissed": return Kirigami.Theme.disabledTextColor
        default: return Kirigami.Theme.neutralTextColor
        }
    }

    function reviewerIcon(state) {
        switch (state) {
        case "approved": return "checkmark-symbolic"
        case "changes_requested": return "window-close-symbolic"
        case "commented": return "dialog-messages"
        case "dismissed": return "dialog-cancel"
        default: return "chronometer"
        }
    }

    function reviewerLabel(state) {
        switch (state) {
        case "approved": return I18n.strings.reviewerApproved
        case "changes_requested": return I18n.strings.reviewerChangesRequested
        case "commented": return I18n.strings.reviewerCommented
        case "dismissed": return I18n.strings.reviewerDismissed
        default: return I18n.strings.reviewerPending
        }
    }

    function reasonText(reason) {
        switch (reason) {
        case "review_requested": return I18n.strings.reasonReviewRequested
        case "approval_requested": return I18n.strings.reasonApprovalRequested
        case "mention": return I18n.strings.reasonMention
        case "team_mention": return I18n.strings.reasonTeamMention
        case "assign": return I18n.strings.reasonAssign
        case "ci_activity": return I18n.strings.reasonCiActivity
        case "alert": return I18n.strings.reasonAlert
        case "security_alert": return I18n.strings.reasonSecurityAlert
        case "broadcast": return I18n.strings.reasonBroadcast
        case "comment": return I18n.strings.reasonComment
        case "subscribed": return I18n.strings.reasonSubscribed
        default: {
            if (!reason) return "—"
            const clean = reason.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
        }
    }

    function doneSemanticsDescription(sem) {
        switch (sem) {
        case "archive_inbox": return I18n.strings.doneSemArchive
        case "mark_done": return I18n.strings.doneSemMarkDone
        case "local_dismiss": return I18n.strings.doneSemLocalDismiss
        case "delete_remote": return I18n.strings.doneSemDeleteRemote
        default: return I18n.strings.doneSemNone
        }
    }

    function reactionIcon(content) {
        switch (content) {
        case "thumbs_up": return "go-up"
        case "thumbs_down": return "go-down"
        case "hooray": return "draw-star"
        case "heart": return "favorite"
        case "rocket": return ""
        case "eyes": return "view-visible"
        case "laugh": return "face-smile"
        default: return "favorite"
        }
    }

    function reactionEmoji(content) {
        if (content === "rocket") return "🚀"
        return ""
    }

    function reactionText(content, count) {
        switch (content) {
        case "thumbs_up": return "+1 · " + count
        case "thumbs_down": return "-1 · " + count
        default: return String(count)
        }
    }

    // Reusable inset document section divider
    component SectionDivider: Kirigami.Separator {
        Layout.fillWidth: true
        Layout.leftMargin: 24
        Layout.rightMargin: 24
    }

    ColumnLayout {
        anchors.fill: parent
        spacing: 0

        // ---- Unified 44px Kirigami.Theme.Header Band ----
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: detailPage.headerBarHeight
            Kirigami.Theme.colorSet: Kirigami.Theme.Header
            Kirigami.Theme.inherit: false
            color: Kirigami.Theme.backgroundColor

            RowLayout {
                id: detailHeaderRow
                anchors {
                    fill: parent
                    leftMargin: detailPage.isWideLayout ? 20 : Kirigami.Units.smallSpacing
                    rightMargin: Kirigami.Units.smallSpacing
                }
                spacing: Kirigami.Units.smallSpacing

                QQC2.ToolButton {
                    visible: !detailPage.isWideLayout
                    icon.name: "go-previous"
                    display: QQC2.AbstractButton.IconOnly
                    onClicked: detailPage.backRequested()
                }

                Kirigami.Heading {
                    id: detailTitleHeading
                    Layout.fillWidth: false
                    Layout.minimumWidth: 72
                    Layout.maximumWidth: detailPage.isWideLayout
                        ? Math.max(96, Math.round(detailHeaderRow.width * 0.36))
                        : Math.max(88, detailHeaderRow.width - 172)
                    level: 4
                    type: Kirigami.Heading.Secondary
                    elide: Text.ElideMiddle
                    textFormat: Text.PlainText
                    text: {
                        if (!detailPage.hasSelection) return I18n.strings.detailEmptyTitle
                        const repo = detailPage.cleanDemoHost(detailPage.item.repoFullName || "")
                        const id = detailPage.item.identifier || ""
                        if (repo.length > 0 && id.length > 0) return repo + " · " + id
                        return repo || id || detailPage.item.title || ""
                    }
                }

                Kirigami.ActionToolBar {
                    id: detailToolBar
                    Layout.fillWidth: true
                    alignment: Qt.AlignRight
                    display: detailPage.detailToolBarFitsText ? QQC2.Button.TextBesideIcon : QQC2.Button.IconOnly

                    actions: [
                        Kirigami.Action {
                            visible: detailPage.hasSelection && Boolean(detailPage.item.unread)
                            text: I18n.strings.markRead
                            icon.name: "mail-mark-read"
                            displayHint: Kirigami.DisplayHint.KeepVisible
                            onTriggered: Core.markAsRead(detailPage.item.accountId, detailPage.item.id)
                        },
                        Kirigami.Action {
                            visible: detailPage.hasSelection && detailPage.hasDoneAction
                            text: detailPage.doneButtonLabel
                            icon.name: detailPage.doneSemantics === "delete_remote"
                                ? "edit-delete"
                                : (detailPage.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
                            displayHint: Kirigami.DisplayHint.KeepVisible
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
                            displayHint: Kirigami.DisplayHint.KeepVisible
                            onTriggered: Core.resolveNotification(detailPage.item.accountId, detailPage.item.id)
                        },
                        Kirigami.Action {
                            visible: detailPage.hasSelection
                            text: I18n.strings.openInBrowser
                            icon.name: "globe"
                            displayHint: Kirigami.DisplayHint.KeepVisible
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
                }
            }
        }

        Kirigami.Separator { Layout.fillWidth: true }

        // ---- Unified Edge-to-Edge Breeze View Document Canvas ----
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

                    // ==== 1. Document Header Band: Title FIRST, Quiet Inline Metadata Underneath ====
                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 20
                        Layout.bottomMargin: 16
                        spacing: 10

                        // Title FIRST (Merkuro Mail / KMail / Marknote hierarchy)
                        Kirigami.Heading {
                            Layout.fillWidth: true
                            text: detailPage.item.title || ""
                            textFormat: Text.PlainText
                            level: 2
                            type: Kirigami.Heading.Primary
                            font.weight: Font.Bold
                            wrapMode: Text.Wrap
                            lineHeight: 1.22
                        }

                        // Single Quiet Inline Metadata Strip (ZERO boxed pills, ZERO dangling leading dots on wrap!)
                        Flow {
                            Layout.fillWidth: true
                            spacing: 12

                            // Bundled Monochrome Provider SVG + Platform
                            Row {
                                visible: (detailPage.item.accountPlatform || detailPage.item.forge || "").length > 0
                                spacing: 5

                                Ui.ProviderIcon {
                                    forge: detailPage.item.forge || ""
                                    size: 14
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: I18n.localizePlatform(
                                        detailPage.item.accountPlatform || detailPage.item.forge || "",
                                        I18n.language
                                    )
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            // Monospace Identifier
                            QQC2.Label {
                                visible: (detailPage.item.identifier || "").length > 0
                                text: detailPage.item.identifier || ""
                                textFormat: Text.PlainText
                                font.family: ThemeCtrl.fixedFont.family
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                            }

                            // Semantic State Indicator (dot or 13px icon + colored semibold text, NO box!)
                            Row {
                                visible: (detailPage.item.state || "").length > 0
                                spacing: 5

                                Rectangle {
                                    visible: detailPage.stateIcon(detailPage.item.state || "").length === 0
                                    width: 7
                                    height: 7
                                    radius: 3.5
                                    color: detailPage.stateColor(detailPage.item.state || "")
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                Kirigami.Icon {
                                    visible: detailPage.stateIcon(detailPage.item.state || "").length > 0
                                    source: detailPage.stateIcon(detailPage.item.state || "")
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.stateColor(detailPage.item.state || "")
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: detailPage.stateLabel(detailPage.item.state || "")
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: Font.DemiBold
                                    color: detailPage.stateColor(detailPage.item.state || "")
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            // Priority indicator (plain icon + colored text, NO box!)
                            Row {
                                visible: detailPage.item.urgency === "urgent" || detailPage.item.urgency === "high"
                                spacing: 4

                                Kirigami.Icon {
                                    source: detailPage.item.urgency === "urgent" ? "error-symbolic" : "security-medium"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.item.urgency === "urgent"
                                        ? detailPage.negativeFg
                                        : Kirigami.Theme.neutralTextColor
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: detailPage.item.urgency === "urgent"
                                        ? I18n.strings.urgent
                                        : I18n.strings.highPriority
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: detailPage.item.urgency === "urgent" ? Font.DemiBold : Font.Medium
                                    color: detailPage.item.urgency === "urgent"
                                        ? detailPage.negativeFg
                                        : Kirigami.Theme.neutralTextColor
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            // Stack Indicator (plain icon + text, NO box!)
                            Row {
                                visible: Boolean(detailPage.item.isStacked) && (detailPage.item.stackDepth || 0) > 1
                                spacing: 4

                                Kirigami.Icon {
                                    source: "vcs-branch"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: I18n.strings.stackLabel + " " + (detailPage.item.stackPosition || 1) + " / " + (detailPage.item.stackDepth || 1)
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }
                        }

                        // Author & Context Strip (responsive Flow with ZERO dangling leading dots on wrap!)
                        Flow {
                            Layout.fillWidth: true
                            Layout.topMargin: 2
                            spacing: 12

                            Row {
                                spacing: 8
                                height: 26

                                readonly property string cleanOwner: detailPage.isLoopbackHost(detailPage.item.repoOwnerLogin)
                                    ? ""
                                    : (detailPage.item.repoOwnerLogin || "")
                                readonly property string platformFallback: I18n.localizePlatform(
                                    detailPage.item.accountPlatform || detailPage.item.forge || "",
                                    I18n.language
                                )

                                Components.Avatar {
                                    readonly property string avatarSeed: detailPage.item.actorName
                                        || detailPage.item.actorLogin
                                        || parent.cleanOwner
                                        || parent.platformFallback
                                        || "F"
                                    name: avatarSeed
                                    source: detailPage.item.actorAvatarUrl || detailPage.item.repoOwnerAvatarUrl || ""
                                    color: detailPage.avatarColor(detailPage.item.actorLogin || avatarSeed)
                                    implicitWidth: 26
                                    implicitHeight: 26
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: (detailPage.item.actorName
                                        || (detailPage.item.actorLogin ? "@" + detailPage.item.actorLogin : (parent.cleanOwner || parent.platformFallback)))
                                        || ""
                                    textFormat: Text.PlainText
                                    font.weight: Font.DemiBold
                                    color: detailPage.fgText
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            QQC2.Label {
                                visible: Boolean(detailPage.item.actorName && detailPage.item.actorLogin)
                                text: "@" + (detailPage.item.actorLogin || "")
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                height: 26
                                verticalAlignment: Text.AlignVCenter
                            }

                            QQC2.Label {
                                visible: Boolean(detailPage.item.actorIsBot)
                                text: I18n.strings.botLabel
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                height: 26
                                verticalAlignment: Text.AlignVCenter
                            }

                            Row {
                                visible: (detailPage.item.relativeTime || "").length > 0
                                spacing: 4
                                height: 26

                                Kirigami.Icon {
                                    source: "chronometer"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: detailPage.item.relativeTime || ""
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            Row {
                                visible: (detailPage.item.commentCount || 0) > 0
                                spacing: 4
                                height: 26

                                Kirigami.Icon {
                                    source: "dialog-messages"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: (detailPage.item.commentCount || 0) + " " + I18n.strings.commentsLabel
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            Row {
                                visible: (detailPage.item.linkedIssuesCount || 0) > 0
                                spacing: 4
                                height: 26

                                Kirigami.Icon {
                                    source: "link"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: (detailPage.item.linkedIssuesCount || 0) + " " + I18n.strings.linkedIssuesCount
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }
                        }
                    }

                    // ==== 2. Optional Excerpt / Prose Body directly on View Canvas ====
                    SectionDivider {
                        visible: detailPage.displayExcerpt.length > 0
                    }

                    Kirigami.SelectableLabel {
                        visible: detailPage.displayExcerpt.length > 0
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        text: detailPage.displayExcerpt
                        wrapMode: Text.WordWrap
                        textFormat: Text.PlainText
                        color: detailPage.fgText
                    }

                    // ==== 3. CI Checks & Build Status (ZERO red pill boxes!) ====
                    SectionDivider {
                        visible: (detailPage.item.checksTotal || 0) > 0 || (detailPage.item.checksStatus || "").length > 0
                    }

                    ColumnLayout {
                        visible: (detailPage.item.checksTotal || 0) > 0 || (detailPage.item.checksStatus || "").length > 0
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Kirigami.Icon {
                                source: "run-build"
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Kirigami.Heading {
                                text: I18n.strings.ciChecks
                                level: 4
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }

                            // Plain semantic text summary (NO rectangular red box!)
                            RowLayout {
                                spacing: 4

                                Kirigami.Icon {
                                    source: detailPage.item.checksStatus === "failure"
                                        ? "window-close-symbolic"
                                        : (detailPage.item.checksStatus === "success" ? "checkmark-symbolic" : "chronometer")
                                    implicitWidth: 14
                                    implicitHeight: 14
                                    isMask: true
                                    color: detailPage.item.checksStatus === "failure"
                                        ? detailPage.negativeFg
                                        : (detailPage.item.checksStatus === "success"
                                            ? Kirigami.Theme.positiveTextColor
                                            : Kirigami.Theme.neutralTextColor)
                                }

                                QQC2.Label {
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: Font.DemiBold
                                    color: detailPage.item.checksStatus === "failure"
                                        ? detailPage.negativeFg
                                        : (detailPage.item.checksStatus === "success"
                                            ? Kirigami.Theme.positiveTextColor
                                            : Kirigami.Theme.neutralTextColor)
                                    text: {
                                        const total = detailPage.item.checksTotal || 0
                                        const passed = detailPage.item.checksPassed || 0
                                        const failed = detailPage.item.checksFailed || 0
                                        if (total > 0 && failed === 0 && detailPage.checksPending === 0) {
                                            return passed + " / " + total + " " + I18n.strings.passed
                                        }
                                        if (total > 0 && failed > 0) {
                                            return passed + " / " + total + " " + I18n.strings.passed + " · " + failed + " " + I18n.strings.failed
                                        }
                                        if (total > 0) {
                                            return passed + " / " + total + " " + I18n.strings.passed
                                        }
                                        return detailPage.stateLabel(detailPage.item.checksStatus || "pending")
                                    }
                                }
                            }
                        }

                        // Flat 6px Breeze check progress bar
                        Rectangle {
                            Layout.fillWidth: true
                            implicitHeight: 6
                            radius: 3
                            color: Qt.alpha(Kirigami.Theme.textColor, 0.10)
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
                                    color: detailPage.negativeFg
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
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: Kirigami.Theme.positiveTextColor
                                }
                                QQC2.Label {
                                    text: (detailPage.item.checksPassed || 0) + " " + I18n.strings.passed
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgText
                                }
                            }

                            RowLayout {
                                visible: (detailPage.item.checksFailed || 0) > 0
                                spacing: 4
                                Kirigami.Icon {
                                    source: "window-close-symbolic"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: detailPage.negativeFg
                                }
                                QQC2.Label {
                                    text: (detailPage.item.checksFailed || 0) + " " + I18n.strings.failed
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: Font.DemiBold
                                    color: detailPage.negativeFg
                                }
                            }

                            RowLayout {
                                visible: detailPage.checksPending > 0
                                spacing: 4
                                Kirigami.Icon {
                                    source: "chronometer"
                                    implicitWidth: 13
                                    implicitHeight: 13
                                    isMask: true
                                    color: Kirigami.Theme.neutralTextColor
                                }
                                QQC2.Label {
                                    text: detailPage.checksPending + " " + I18n.strings.pending
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                }
                            }

                            Item { Layout.fillWidth: true }

                            QQC2.Label {
                                text: (detailPage.item.checksTotal || 0) + " " + I18n.strings.checksTotal
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                            }
                        }
                    }

                    // ==== 4. Reviewers & Review Threads (ZERO pastel boxes — semantic 14px Breeze icons + text!) ====
                    SectionDivider {
                        visible: Boolean((detailPage.item.reviewers && detailPage.item.reviewers.length > 0)
                            || (detailPage.item.reviewDecision || "").length > 0)
                    }

                    ColumnLayout {
                        visible: Boolean((detailPage.item.reviewers && detailPage.item.reviewers.length > 0)
                            || (detailPage.item.reviewDecision || "").length > 0)
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        spacing: 8

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Kirigami.Icon {
                                source: "vcs-merge-request"
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Kirigami.Heading {
                                text: I18n.strings.reviewers
                                level: 4
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }

                            RowLayout {
                                visible: (detailPage.item.reviewDecision || "").length > 0
                                spacing: 5

                                Kirigami.Icon {
                                    source: detailPage.reviewerIcon(detailPage.item.reviewDecision || "")
                                    implicitWidth: 14
                                    implicitHeight: 14
                                    isMask: true
                                    color: detailPage.reviewerColor(detailPage.item.reviewDecision || "")
                                }

                                QQC2.Label {
                                    text: detailPage.reviewerLabel(detailPage.item.reviewDecision || "")
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    font.weight: Font.DemiBold
                                    color: detailPage.reviewerColor(detailPage.item.reviewDecision || "")
                                }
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
                                    readonly property string revState: modelData.state || "pending"

                                    Layout.fillWidth: true
                                    spacing: 0

                                    Rectangle {
                                        visible: index > 0
                                        Layout.fillWidth: true
                                        Layout.preferredHeight: 1
                                        color: detailPage.subtleRuleColor
                                        opacity: 0.65
                                    }

                                    RowLayout {
                                        Layout.fillWidth: true
                                        Layout.topMargin: 6
                                        Layout.bottomMargin: 6
                                        spacing: 10

                                        Components.Avatar {
                                            name: modelData.user || "?"
                                            color: detailPage.avatarColor(modelData.user || "?")
                                            implicitWidth: 22
                                            implicitHeight: 22
                                        }

                                        QQC2.Label {
                                            Layout.fillWidth: true
                                            Layout.minimumWidth: 60
                                            text: "@" + (modelData.user || "")
                                            textFormat: Text.PlainText
                                            elide: Text.ElideRight
                                            font.weight: Font.Medium
                                            color: detailPage.fgText
                                        }

                                        // Quiet inline thread counter (NO box!)
                                        RowLayout {
                                            visible: (modelData.totalThreads || 0) > 0
                                            spacing: 4

                                            Kirigami.Icon {
                                                source: "dialog-messages"
                                                implicitWidth: 13
                                                implicitHeight: 13
                                                isMask: true
                                                color: hasUnresolved ? Kirigami.Theme.neutralTextColor : detailPage.fgMuted
                                            }

                                            QQC2.Label {
                                                text: (modelData.resolvedThreads || 0) + "/" + (modelData.totalThreads || 0) + " " + I18n.strings.threads
                                                font.pointSize: ThemeCtrl.smallFontPointSize
                                                color: hasUnresolved ? Kirigami.Theme.neutralTextColor : detailPage.fgMuted
                                            }
                                        }

                                        // Semantic 14px Breeze icon + colored review verdict (NO pastel box!)
                                        RowLayout {
                                            Layout.minimumWidth: detailPage.isWideLayout ? 128 : 0
                                            spacing: 5

                                            Item { Layout.fillWidth: true }

                                            Kirigami.Icon {
                                                source: detailPage.reviewerIcon(revState)
                                                implicitWidth: 14
                                                implicitHeight: 14
                                                isMask: true
                                                color: detailPage.reviewerColor(revState)
                                            }

                                            QQC2.Label {
                                                text: detailPage.reviewerLabel(revState)
                                                font.pointSize: ThemeCtrl.smallFontPointSize
                                                font.weight: revState === "changes_requested" ? Font.DemiBold : Font.Medium
                                                color: detailPage.reviewerColor(revState)
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // ==== 5. Labels, Milestone & Reactions (ONLY borderless FlatLabelTag + NeoChat borderless reactions) ====
                    SectionDivider {
                        visible: Boolean(
                            (detailPage.item.labels && detailPage.item.labels.length > 0)
                            || (detailPage.item.milestoneTitle || "").length > 0
                            || (detailPage.item.reactions && detailPage.item.reactions.length > 0)
                        )
                    }

                    ColumnLayout {
                        visible: Boolean(
                            (detailPage.item.labels && detailPage.item.labels.length > 0)
                            || (detailPage.item.milestoneTitle || "").length > 0
                            || (detailPage.item.reactions && detailPage.item.reactions.length > 0)
                        )
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Kirigami.Icon {
                                source: "tag"
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Kirigami.Heading {
                                text: I18n.strings.labelsTitle
                                level: 4
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }
                        }

                        // Borderless FlatLabelTag chips (6px color dot + subtle tint, border.width: 0)
                        Flow {
                            Layout.fillWidth: true
                            visible: Boolean(detailPage.item.labels && detailPage.item.labels.length > 0)
                            spacing: 8

                            Repeater {
                                model: detailPage.item.labels || []

                                delegate: Ui.FlatLabelTag {
                                    required property var modelData
                                    text: modelData.name || ""
                                    colorHex: modelData.colorHex || "3daee9"
                                    textColor: detailPage.fgText
                                }
                            }
                        }

                        // Milestone + Borderless NeoChat Reactions (Flow wraps cleanly on narrow & zh-Hans)
                        Flow {
                            visible: (detailPage.item.milestoneTitle || "").length > 0
                                || Boolean(detailPage.item.reactions && detailPage.item.reactions.length > 0)
                            Layout.fillWidth: true
                            Layout.topMargin: 2
                            spacing: 10

                            Row {
                                visible: (detailPage.item.milestoneTitle || "").length > 0
                                spacing: 6
                                height: 22

                                Kirigami.Icon {
                                    source: "flag"
                                    implicitWidth: 14
                                    implicitHeight: 14
                                    isMask: true
                                    color: Kirigami.Theme.disabledTextColor
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: I18n.strings.milestone + ":"
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: detailPage.fgMuted
                                    anchors.verticalCenter: parent.verticalCenter
                                }

                                QQC2.Label {
                                    text: detailPage.item.milestoneTitle || ""
                                    textFormat: Text.PlainText
                                    font.weight: Font.DemiBold
                                    color: detailPage.fgText
                                    anchors.verticalCenter: parent.verticalCenter
                                }
                            }

                            // Understated NeoChat-style borderless reaction pills
                            Repeater {
                                model: detailPage.item.reactions || []

                                delegate: Rectangle {
                                    required property var modelData
                                    implicitWidth: reactRow.implicitWidth + 12
                                    implicitHeight: 22
                                    radius: 11
                                    border.width: 0
                                    color: Qt.alpha(detailPage.fgText, ThemeCtrl.isDark ? 0.08 : 0.06)

                                    RowLayout {
                                        id: reactRow
                                        anchors.centerIn: parent
                                        spacing: 4

                                        Kirigami.Icon {
                                            visible: detailPage.reactionIcon(modelData.content || "").length > 0
                                            source: detailPage.reactionIcon(modelData.content || "")
                                            implicitWidth: 12
                                            implicitHeight: 12
                                            isMask: true
                                            color: detailPage.fgMuted
                                        }

                                        QQC2.Label {
                                            visible: detailPage.reactionEmoji(modelData.content || "").length > 0
                                            text: detailPage.reactionEmoji(modelData.content || "")
                                            font.pointSize: ThemeCtrl.smallFontPointSize
                                        }

                                        QQC2.Label {
                                            text: detailPage.reactionText(modelData.content || "", modelData.count || 0)
                                            font.pointSize: ThemeCtrl.smallFontPointSize
                                            color: detailPage.fgText
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // ==== 6. Structured Issue / Alert / Message Fields & Sub-Issues ====
                    SectionDivider {
                        visible: Boolean(
                            detailPage.displayIssueFields.length > 0
                            || (detailPage.item.subIssuesTotal || 0) > 0
                            || (detailPage.item.issueStatusName || "").length > 0
                        )
                    }

                    ColumnLayout {
                        visible: Boolean(
                            detailPage.displayIssueFields.length > 0
                            || (detailPage.item.subIssuesTotal || 0) > 0
                            || (detailPage.item.issueStatusName || "").length > 0
                        )
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 14
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Kirigami.Icon {
                                source: detailPage.structuredFieldsIcon
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: detailPage.fgMuted
                            }

                            Kirigami.Heading {
                                text: detailPage.structuredFieldsTitle
                                level: 4
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }

                            QQC2.Label {
                                visible: (detailPage.item.issueStatusName || "").length > 0
                                text: detailPage.item.issueStatusName || ""
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: Font.DemiBold
                                color: Kirigami.Theme.linkColor
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: detailPage.displayIssueFields.length > 0
                            spacing: 6

                            Repeater {
                                model: detailPage.displayIssueFields

                                delegate: RowLayout {
                                    required property var modelData
                                    Layout.fillWidth: true
                                    spacing: 14

                                    QQC2.Label {
                                        Layout.preferredWidth: detailPage.specLabelWidth
                                        Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                                        horizontalAlignment: Text.AlignLeft
                                        elide: Text.ElideRight
                                        text: modelData.name || ""
                                        textFormat: Text.PlainText
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: detailPage.fgMuted
                                    }

                                    Kirigami.SelectableLabel {
                                        Layout.fillWidth: true
                                        text: modelData.value || ""
                                        textFormat: Text.PlainText
                                        wrapMode: Text.Wrap
                                        color: detailPage.fgText
                                    }
                                }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            visible: (detailPage.item.subIssuesTotal || 0) > 0
                            spacing: 4

                            QQC2.Label {
                                text: I18n.strings.subIssuesProgress
                                    .replace("%1", String(detailPage.subIssuesCompletedClamped))
                                    .replace("%2", String(detailPage.item.subIssuesTotal || 0))
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                            }

                            QQC2.ProgressBar {
                                Layout.fillWidth: true
                                from: 0
                                to: Math.max(1, detailPage.item.subIssuesTotal || 1)
                                value: detailPage.subIssuesCompletedClamped
                            }
                        }
                    }

                    // ==== 7. Source & Synchronization (KMail / Merkuro Aligned Metadata Block) ====
                    SectionDivider {}

                    ColumnLayout {
                        Layout.fillWidth: true
                        Layout.leftMargin: 24
                        Layout.rightMargin: 24
                        Layout.topMargin: 14
                        Layout.bottomMargin: 20
                        spacing: 10

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: 8

                            Kirigami.Icon {
                                source: "help-about-symbolic"
                                implicitWidth: 15
                                implicitHeight: 15
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                            }

                            Kirigami.Heading {
                                text: I18n.strings.details
                                level: 4
                                font.weight: Font.DemiBold
                                Layout.fillWidth: true
                            }
                        }

                        GridLayout {
                            Layout.fillWidth: true
                            columns: 2
                            columnSpacing: 14
                            rowSpacing: 7

                            QQC2.Label {
                                text: I18n.strings.repositoryLabel
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                            }
                            Kirigami.SelectableLabel {
                                text: detailPage.cleanDemoHost(detailPage.item.repoFullName || "") || "—"
                                textFormat: Text.PlainText
                                wrapMode: Text.WrapAnywhere
                                Layout.fillWidth: true
                                color: detailPage.fgText
                            }

                            QQC2.Label {
                                text: I18n.strings.sourceLabel
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6

                                Ui.ProviderIcon {
                                    forge: detailPage.item.forge || ""
                                    size: 14
                                    color: detailPage.fgMuted
                                    Layout.alignment: Qt.AlignVCenter
                                }

                                QQC2.Label {
                                    text: I18n.localizePlatform(
                                        detailPage.item.accountPlatform || detailPage.item.forge || "—",
                                        I18n.language
                                    ) + (detailPage.item.accountLogin ? (" (@" + detailPage.item.accountLogin + ")") : "")
                                    textFormat: Text.PlainText
                                    elide: Text.ElideRight
                                    Layout.fillWidth: true
                                    color: detailPage.fgText
                                }
                            }

                            QQC2.Label {
                                text: I18n.strings.reasonLabel
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                            }
                            QQC2.Label {
                                text: detailPage.reasonText(detailPage.item.reason || "")
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                color: detailPage.fgText
                            }

                            QQC2.Label {
                                visible: (detailPage.item.linkedIssuesCount || 0) > 0
                                text: I18n.strings.linkedIssues
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                            }
                            QQC2.Label {
                                visible: (detailPage.item.linkedIssuesCount || 0) > 0
                                text: (detailPage.item.linkedIssuesCount || 0) + " " + I18n.strings.linkedIssuesCount
                                textFormat: Text.PlainText
                                Layout.fillWidth: true
                                color: detailPage.fgText
                            }

                            QQC2.Label {
                                text: I18n.strings.readStateLabel
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignVCenter
                            }
                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 6

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: detailPage.item.readStateOwnership === "local_watermark"
                                        ? I18n.strings.readStateLocalWatermark
                                        : I18n.strings.readStateServer
                                    textFormat: Text.PlainText
                                    wrapMode: Text.Wrap
                                    color: detailPage.fgText
                                }

                                Kirigami.ContextualHelpButton {
                                    visible: detailPage.item.readStateOwnership === "local_watermark"
                                    toolTipText: I18n.strings.localWatermarkHint
                                }
                            }

                            QQC2.Label {
                                text: I18n.strings.availableActions
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: detailPage.fgMuted
                                horizontalAlignment: Text.AlignLeft
                                elide: Text.ElideRight
                                Layout.preferredWidth: detailPage.specLabelWidth
                                Layout.alignment: Qt.AlignLeft | Qt.AlignTop
                                Layout.topMargin: 2
                            }
                            QQC2.Label {
                                text: detailPage.doneSemanticsDescription(detailPage.doneSemantics)
                                    + (detailPage.item.canResolve ? (" · " + I18n.strings.remoteResolveCap) : "")
                                textFormat: Text.PlainText
                                wrapMode: Text.Wrap
                                Layout.fillWidth: true
                                color: detailPage.fgText
                            }
                        }
                    }
                }
            }
        }
    }
}

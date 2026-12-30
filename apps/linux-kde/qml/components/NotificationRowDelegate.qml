import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami

QQC2.ItemDelegate {
    id: rowDelegate

    required property int index
    required property var model
    property bool selected: false
    property bool compactDensity: false
    property bool multiSelectMode: false
    property bool batchChecked: false
    property color surfaceBg: Kirigami.Theme.backgroundColor
    property color surfaceAltBg: Kirigami.Theme.alternateBackgroundColor
    property color fgText: Kirigami.Theme.textColor
    property color fgMuted: Kirigami.Theme.disabledTextColor

    Kirigami.Theme.colorSet: Kirigami.Theme.View
    Kirigami.Theme.inherit: false

    signal activated(string compositeKey)
    signal toggleBatchChecked(string compositeKey)
    signal markReadClicked(string accountId, string notificationId)
    signal doneClicked(string accountId, string notificationId, bool isDestructiveDone)
    signal contextMenuRequested(var itemData, Item anchorItem, real x, real y)

    readonly property bool isNotificationRow: true
    readonly property bool hasDoneAction: Boolean(model.canMarkDone)

    readonly property color effectiveRowBg: {
        void(ThemeCtrl.themeRevision)
        if (rowDelegate.highlighted) {
            return Kirigami.ColorUtils.tintWithAlpha(
                rowDelegate.surfaceBg,
                Kirigami.Theme.highlightColor,
                ThemeCtrl.isDark ? 0.28 : 0.16
            )
        }
        if (rowDelegate.hovered || markReadHoverBtn.hovered || doneHoverBtn.hovered) {
            return Kirigami.ColorUtils.tintWithAlpha(
                rowDelegate.surfaceBg,
                Kirigami.Theme.hoverColor,
                ThemeCtrl.isDark ? 0.16 : 0.10
            )
        }
        if (rowDelegate.compactDensity && rowDelegate.index % 2 === 1) {
            return rowDelegate.surfaceAltBg
        }
        return rowDelegate.surfaceBg
    }

    clip: true

    readonly property bool sameSectionAsNext: rowDelegate.ListView.nextSection !== ""
        && rowDelegate.ListView.nextSection === rowDelegate.ListView.section

    readonly property color hairlineColor: Kirigami.ColorUtils.linearInterpolation(
        rowDelegate.surfaceBg,
        rowDelegate.fgText,
        ThemeCtrl.isDark ? 0.14 : 0.12
    )

    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    highlighted: selected || (multiSelectMode && batchChecked)
    hoverEnabled: true
    leftInset: 0
    rightInset: 0
    topInset: 0
    bottomInset: 0
    topPadding: compactDensity ? 5 : 8
    bottomPadding: compactDensity ? 5 : 8
    leftPadding: compactDensity ? 8 : 14
    rightPadding: compactDensity ? 10 : 16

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
            return rowDelegate.negativeFg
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
            if (!reason) return ""
            const clean = reason.replace(/_/g, " ")
            return clean.charAt(0).toUpperCase() + clean.slice(1)
        }
        }
    }

    onClicked: {
        if (multiSelectMode) {
            toggleBatchChecked(model.compositeKey)
        } else {
            activated(model.compositeKey)
        }
    }

    // Dual-mode Breeze background:
    // - Comfortable: Merkuro Mail rounded hover/selection highlight + delicate inset hairline
    // - Compact: Authentic Dolphin Details View full-width alternating zebra stripes (radius: 0)
    background: Item {
        Rectangle {
            anchors {
                fill: parent
                leftMargin: rowDelegate.compactDensity ? 0 : 6
                rightMargin: rowDelegate.compactDensity ? 0 : 6
                topMargin: rowDelegate.compactDensity ? 0 : 1
                bottomMargin: rowDelegate.compactDensity ? 0 : 1
            }
            radius: rowDelegate.compactDensity ? 0 : Kirigami.Units.cornerRadius
            color: {
                if (rowDelegate.highlighted) {
                    return Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.28 : 0.16)
                }
                if (rowDelegate.hovered) {
                    return Qt.alpha(Kirigami.Theme.hoverColor, ThemeCtrl.isDark ? 0.16 : 0.10)
                }
                if (rowDelegate.compactDensity) {
                    return (rowDelegate.index % 2 === 1)
                        ? rowDelegate.surfaceAltBg
                        : rowDelegate.surfaceBg
                }
                return "transparent"
            }
            border.width: (!rowDelegate.compactDensity && rowDelegate.highlighted) ? 1 : 0
            border.color: Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.48 : 0.36)
        }

        // Crisp 1px separator between consecutive highlighted Dolphin Compact rows
        Rectangle {
            visible: rowDelegate.compactDensity && rowDelegate.highlighted
            anchors {
                left: parent.left
                right: parent.right
                bottom: parent.bottom
            }
            height: 1
            color: Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.42 : 0.30)
        }

        // Delicate Merkuro-style inset bottom hairline between resting Comfortable rows
        Rectangle {
            visible: !rowDelegate.compactDensity
                && !rowDelegate.highlighted
                && !rowDelegate.hovered
                && rowDelegate.sameSectionAsNext
            anchors {
                left: parent.left
                right: parent.right
                bottom: parent.bottom
                leftMargin: 44
                rightMargin: 16
            }
            height: 1
            color: rowDelegate.hairlineColor
            opacity: 0.72
        }
    }

    // Right-click KDE context menu (hoisted into a single shared Menu in NotificationListPage
    // to prevent Qt 6 QQuickMenu destructor SIGSEGV on ListView modelReset)
    MouseArea {
        anchors.fill: parent
        acceptedButtons: Qt.RightButton
        onClicked: (mouse) => {
            rowDelegate.contextMenuRequested(
                Core.notifications.get(rowDelegate.index),
                rowDelegate,
                mouse.x,
                mouse.y
            )
            mouse.accepted = true
        }
    }

    contentItem: RowLayout {
        spacing: Kirigami.Units.smallSpacing + 2

        // Merkuro Mail 3px vertical left unread accent bar
        Rectangle {
            Layout.preferredWidth: 3
            Layout.fillHeight: true
            Layout.topMargin: rowDelegate.compactDensity ? 1 : 2
            Layout.bottomMargin: rowDelegate.compactDensity ? 1 : 2
            radius: 1.5
            color: model.unread ? Kirigami.Theme.highlightColor : "transparent"
        }

        // Contextual multi-select CheckBox (nextCheckState preserves declarative binding)
        QQC2.CheckBox {
            visible: rowDelegate.multiSelectMode
            checked: rowDelegate.batchChecked
            nextCheckState: () => checkState
            Layout.alignment: Qt.AlignVCenter
            topPadding: 0
            bottomPadding: 0
            leftPadding: 0
            rightPadding: 0
            onClicked: rowDelegate.toggleBatchChecked(model.compositeKey)
        }

        // Crisp monochrome/semantic subject icon
        Kirigami.Icon {
            Layout.alignment: rowDelegate.compactDensity ? Qt.AlignVCenter : Qt.AlignTop
            Layout.topMargin: rowDelegate.compactDensity ? 0 : 2
            source: rowDelegate.subjectIconName(model.subjectType, model.forge)
            implicitWidth: rowDelegate.compactDensity ? 16 : 18
            implicitHeight: rowDelegate.compactDensity ? 16 : 18
            color: rowDelegate.subjectIconColor(model.subjectType, model.state, model.urgency, Boolean(model.unread))
            isMask: true
        }

        // ---- Mode A: Comfortable 2-Line Merkuro-Inspired Row (ZERO pill boxes!) ----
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
                    textFormat: Text.PlainText
                    font.weight: model.unread ? Font.DemiBold : Font.Normal
                    elide: Text.ElideRight
                    maximumLineCount: 2
                    wrapMode: Text.Wrap
                    color: rowDelegate.fgText
                }

                QQC2.Label {
                    text: model.relativeTime
                    textFormat: Text.PlainText
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: rowDelegate.fgMuted
                    opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                    Layout.alignment: Qt.AlignTop
                    Layout.topMargin: 2
                }
            }

            // Line 2: Clean typographic metadata + inline semantic signals (0 boxes!)
            RowLayout {
                Layout.fillWidth: true
                spacing: Kirigami.Units.smallSpacing + 2

                QQC2.Label {
                    visible: (model.identifier || "").length > 0
                    text: model.identifier || ""
                    textFormat: Text.PlainText
                    font.family: ThemeCtrl.fixedFont.family
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    color: rowDelegate.fgMuted
                }

                QQC2.Label {
                    Layout.fillWidth: true
                    textFormat: Text.PlainText
                    text: {
                        let parts = []
                        const container = model.displayContainerName || model.repoFullName || ""
                        if (model.groupBy !== "REPOSITORY" && container.length > 0) {
                            parts.push(String(container))
                        }
                        if (model.displayActorLabel) {
                            parts.push(model.displayActorLabel)
                        } else if (model.groupBy === "REPOSITORY" && model.accountPlatform) {
                            parts.push(I18n.localizePlatform(model.accountPlatform, I18n.language))
                        }
                        const r = rowDelegate.reasonText(model.reason)
                        if (r.length > 0) {
                            parts.push(r)
                        }
                        const joined = parts.join(" · ")
                        return ((model.identifier || "").length > 0 && joined.length > 0)
                            ? ("· " + joined)
                            : joined
                    }
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    elide: Text.ElideRight
                    color: rowDelegate.fgMuted
                }

                // Inline Urgent indicator (plain red icon + text, ZERO pink rectangle!)
                RowLayout {
                    visible: model.urgency === "urgent"
                    opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                    spacing: 3

                    Kirigami.Icon {
                        source: "error-symbolic"
                        implicitWidth: 12
                        implicitHeight: 12
                        isMask: true
                        color: rowDelegate.negativeFg
                    }

                    QQC2.Label {
                        text: I18n.strings.urgent
                        font.pointSize: ThemeCtrl.smallFontPointSize
                        font.weight: Font.DemiBold
                        color: rowDelegate.negativeFg
                    }
                }

                // Inline semantic CI indicator
                RowLayout {
                    visible: (model.checksTotal || 0) > 0
                    opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                    spacing: 2

                    Kirigami.Icon {
                        source: model.checksStatus === "failure"
                            ? "window-close-symbolic"
                            : (model.checksStatus === "success" ? "checkmark-symbolic" : "chronometer")
                        implicitWidth: 12
                        implicitHeight: 12
                        isMask: true
                        color: model.checksStatus === "failure"
                            ? rowDelegate.negativeFg
                            : (model.checksStatus === "success"
                                ? Kirigami.Theme.positiveTextColor
                                : Kirigami.Theme.neutralTextColor)
                    }

                    QQC2.Label {
                        text: (model.checksPassed || 0) + "/" + (model.checksTotal || 0)
                        font.pointSize: ThemeCtrl.smallFontPointSize
                        font.weight: model.checksStatus === "failure" ? Font.DemiBold : Font.Normal
                        color: model.checksStatus === "failure"
                            ? rowDelegate.negativeFg
                            : rowDelegate.fgMuted
                    }
                }

                // Monochrome comment count
                RowLayout {
                    visible: (model.commentCount || 0) > 0
                    opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                    spacing: 2

                    Kirigami.Icon {
                        source: "dialog-messages"
                        implicitWidth: 12
                        implicitHeight: 12
                        color: rowDelegate.fgMuted
                        isMask: true
                    }

                    QQC2.Label {
                        text: String(model.commentCount)
                        font.pointSize: ThemeCtrl.smallFontPointSize
                        color: rowDelegate.fgMuted
                    }
                }
            }
        }

        // ---- Mode B: Authentic Dolphin Details View 1-Line Row (ZERO pill boxes stealing title width!) ----
        RowLayout {
            visible: rowDelegate.compactDensity
            Layout.fillWidth: true
            spacing: Kirigami.Units.smallSpacing + 2

            QQC2.Label {
                visible: (model.identifier || "").length > 0
                text: model.identifier || ""
                textFormat: Text.PlainText
                font.family: ThemeCtrl.fixedFont.family
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: rowDelegate.fgMuted
            }

            QQC2.Label {
                Layout.fillWidth: true
                text: model.title
                textFormat: Text.PlainText
                font.weight: model.unread ? Font.DemiBold : Font.Normal
                elide: Text.ElideRight
                maximumLineCount: 1
                color: rowDelegate.fgText
            }

            // Critical-only inline indicator in Compact mode (red Urgent or failing CI only — never noisy pills)
            RowLayout {
                visible: model.urgency === "urgent"
                opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                spacing: 3

                Kirigami.Icon {
                    source: "error-symbolic"
                    implicitWidth: 12
                    implicitHeight: 12
                    isMask: true
                    color: rowDelegate.negativeFg
                }

                QQC2.Label {
                    text: I18n.strings.urgent
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: rowDelegate.negativeFg
                }
            }

            RowLayout {
                visible: model.urgency !== "urgent"
                    && (model.checksTotal || 0) > 0 && model.checksStatus === "failure"
                opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                spacing: 2

                Kirigami.Icon {
                    source: "window-close-symbolic"
                    implicitWidth: 12
                    implicitHeight: 12
                    isMask: true
                    color: rowDelegate.negativeFg
                }

                QQC2.Label {
                    text: (model.checksPassed || 0) + "/" + (model.checksTotal || 0)
                    font.pointSize: ThemeCtrl.smallFontPointSize
                    font.weight: Font.DemiBold
                    color: rowDelegate.negativeFg
                }
            }

            QQC2.Label {
                opacity: hoverActionsOverlay.visible ? 0.0 : 1.0
                text: model.relativeTime
                font.pointSize: ThemeCtrl.smallFontPointSize
                color: rowDelegate.fgMuted
            }
        }
    }

    // Floating trailing overlay for hover quick actions (strictly <= 2 monochrome icons per KDE HIG;
    // overlaid outside contentItem RowLayout so hovering NEVER shrinks title width or causes row height jumps).
    Item {
        id: hoverActionsOverlay
        visible: (rowDelegate.hovered || markReadHoverBtn.hovered || doneHoverBtn.hovered)
            && !DemoMode && !rowDelegate.multiSelectMode
            && (Boolean(model.unread) || rowDelegate.hasDoneAction)
        z: 4
        anchors.right: parent.right
        anchors.rightMargin: rowDelegate.compactDensity ? 4 : 8
        anchors.verticalCenter: parent.verticalCenter
        width: 16 + hoverActions.implicitWidth + 6
        height: Math.min(
            parent.height - (rowDelegate.compactDensity ? 2 : 4),
            (rowDelegate.compactDensity ? 24 : 28) + 2
        )
        clip: true

        // Leading 16px fade so row titles transition smoothly under the opaque action backdrop
        Rectangle {
            anchors {
                left: parent.left
                top: parent.top
                bottom: parent.bottom
            }
            width: 16
            gradient: Gradient {
                orientation: Gradient.Horizontal
                GradientStop {
                    position: 0.0
                    color: Qt.rgba(
                        rowDelegate.effectiveRowBg.r,
                        rowDelegate.effectiveRowBg.g,
                        rowDelegate.effectiveRowBg.b,
                        0.0
                    )
                }
                GradientStop {
                    position: 1.0
                    color: rowDelegate.effectiveRowBg
                }
            }
        }

        // Exact opaque row-matched backdrop (zero double-tinting, zero text bleed, zero cutout box)
        Rectangle {
            anchors {
                left: parent.left
                leftMargin: 16
                right: parent.right
                top: parent.top
                bottom: parent.bottom
            }
            radius: rowDelegate.compactDensity ? 0 : Math.max(2, Kirigami.Units.cornerRadius - 1)
            color: rowDelegate.effectiveRowBg

            RowLayout {
                id: hoverActions
                anchors.centerIn: parent
                spacing: 2

                QQC2.ToolButton {
                    id: markReadHoverBtn
                    visible: Boolean(model.unread)
                    implicitWidth: rowDelegate.compactDensity ? 24 : 28
                    implicitHeight: rowDelegate.compactDensity ? 24 : 28
                    topPadding: 0
                    bottomPadding: 0
                    leftPadding: 0
                    rightPadding: 0
                    icon.name: "mail-mark-read"
                    icon.width: 16
                    icon.height: 16
                    display: QQC2.AbstractButton.IconOnly
                    Accessible.name: I18n.strings.markRead
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: I18n.strings.markRead
                    onClicked: rowDelegate.markReadClicked(model.accountId, model.id)
                }

                QQC2.ToolButton {
                    id: doneHoverBtn
                    visible: rowDelegate.hasDoneAction
                    implicitWidth: rowDelegate.compactDensity ? 24 : 28
                    implicitHeight: rowDelegate.compactDensity ? 24 : 28
                    topPadding: 0
                    bottomPadding: 0
                    leftPadding: 0
                    rightPadding: 0
                    icon.name: Boolean(model.isDestructiveDone)
                        ? "edit-delete"
                        : (model.doneSemantics === "local_dismiss" ? "archive-insert-symbolic" : "dialog-ok-apply")
                    icon.width: 16
                    icon.height: 16
                    display: QQC2.AbstractButton.IconOnly
                    Accessible.name: Boolean(model.isDestructiveDone)
                        ? (I18n.strings.deleteMessage + "…")
                        : (model.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
                    QQC2.ToolTip.visible: hovered
                    QQC2.ToolTip.text: Boolean(model.isDestructiveDone)
                        ? (I18n.strings.deleteMessage + "…")
                        : (model.doneSemantics === "local_dismiss" ? I18n.strings.dismiss : I18n.strings.markDone)
                    onClicked: rowDelegate.doneClicked(model.accountId, model.id, Boolean(model.isDestructiveDone))
                }
            }
        }
    }
}

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import "../components" as Ui

FormCard.FormCardPage {
    id: accountsPage

    signal addAccountRequested()

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    property color negativeFg: Kirigami.Theme.negativeTextColor
    property string pendingRemoveAccountId: ""
    property string pendingRemoveAccountLabel: ""
    property int openComboCount: 0
    readonly property bool hasOpenDialog: removeAccountDialog.visible || openComboCount > 0

    title: I18n.strings.settingsAccounts

    function closeDialogs() {
        removeAccountDialog.close()
    }

    FormCard.FormHeader {
        title: I18n.strings.accounts
        maximumWidth: accountsPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: accountsPage.cardMaxWidth

        FormCard.FormButtonDelegate {
            text: I18n.strings.addAccountEllipsis
            icon.name: "list-add"
            onClicked: accountsPage.addAccountRequested()
        }
    }

    Repeater {
        model: Core.accounts

        delegate: ColumnLayout {
            id: accountDelegate
            required property var model
            readonly property string localizedPlatform: I18n.localizePlatform(model.platform || "", I18n.language)
            readonly property string accountHandle: (model.displayHandle || "").trim() || (model.login || "").trim()
            readonly property string webNotificationsUrl: ((Core.accountWebUrls(model.id) || {}).notifications) || ""
            readonly property var missingScopes: {
                const raw = (model.scopeMissingRequired || []).concat(model.scopeMissingRecommended || [])
                let seen = ({})
                let unique = []
                for (let i = 0; i < raw.length; ++i) {
                    const s = String(raw[i] || "").trim()
                    if (s.length > 0 && !seen[s]) {
                        seen[s] = true
                        unique.push(s)
                    }
                }
                return unique
            }

            Layout.fillWidth: true
            spacing: 0

            FormCard.FormHeader {
                title: accountHandle.length > 0 ? (accountHandle + " · " + localizedPlatform) : localizedPlatform
                maximumWidth: accountsPage.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: accountsPage.cardMaxWidth

                FormCard.AbstractFormDelegate {
                    background: null
                    topPadding: Kirigami.Units.largeSpacing
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.largeSpacing

                        Rectangle {
                            implicitWidth: 32
                            implicitHeight: 32
                            radius: Kirigami.Units.cornerRadius
                            color: Qt.alpha(Kirigami.Theme.textColor, ThemeCtrl.isDark ? 0.08 : 0.06)

                            Ui.ProviderIcon {
                                anchors.centerIn: parent
                                forge: model.forge || ""
                                size: 18
                                color: {
                                    void(ThemeCtrl.themeRevision)
                                    return Kirigami.Theme.textColor
                                }
                            }
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: accountHandle.length > 0 ? accountHandle : localizedPlatform
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: model.hostname + " · " + I18n.localizeAuthMethod(model.methodSlug || "", model.method || "", I18n.language)
                                textFormat: Text.PlainText
                                elide: Text.ElideRight
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }

                        RowLayout {
                            visible: Boolean(model.isPrimary || model.hasError || model.ssoRequired)
                            spacing: 4

                            Kirigami.Icon {
                                source: (model.hasError || model.ssoRequired) ? "error-symbolic" : "favorite"
                                implicitWidth: 14
                                implicitHeight: 14
                                isMask: true
                                color: (model.hasError || model.ssoRequired)
                                    ? accountsPage.negativeFg
                                    : Kirigami.Theme.linkColor
                            }

                            QQC2.Label {
                                text: model.ssoRequired
                                    ? I18n.strings.accountSsoRequired
                                    : (model.hasError ? I18n.strings.accountError : I18n.strings.primaryAccount)
                                textFormat: Text.PlainText
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                font.weight: Font.DemiBold
                                color: (model.hasError || model.ssoRequired)
                                    ? accountsPage.negativeFg
                                    : Kirigami.Theme.linkColor
                            }
                        }
                    }
                }

                FormCard.AbstractFormDelegate {
                    visible: Boolean(model.hasError && (model.errorMessage || "").length > 0)
                    background: null
                    topPadding: 0
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: Kirigami.InlineMessage {
                        Layout.fillWidth: true
                        visible: true
                        type: model.ssoRequired ? Kirigami.MessageType.Warning : Kirigami.MessageType.Error
                        text: model.errorMessage || ""
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    id: badgeSwitch
                    text: I18n.strings.includeInBadge
                    icon.name: "mail-unread-symbolic"
                    checked: Boolean(model.includeInBadge)
                    onToggled: {
                        const nextVal = checked
                        checked = Qt.binding(() => Boolean(accountDelegate.model.includeInBadge))
                        Core.setAccountDeliveryPolicy(
                            model.id,
                            nextVal,
                            Boolean(model.notifyOs),
                            model.minNotifyUrgency || ""
                        )
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    id: notifyOsSwitch
                    text: I18n.strings.deliverDesktopNotifications
                    icon.name: "notifications-symbolic"
                    checked: Boolean(model.notifyOs)
                    onToggled: {
                        const nextVal = checked
                        checked = Qt.binding(() => Boolean(accountDelegate.model.notifyOs))
                        Core.setAccountDeliveryPolicy(
                            model.id,
                            Boolean(model.includeInBadge),
                            nextVal,
                            model.minNotifyUrgency || ""
                        )
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.AbstractFormDelegate {
                    background: null
                    enabled: Boolean(model.notifyOs)
                    topPadding: Kirigami.Units.largeSpacing
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.mediumSpacing + 2

                        Kirigami.Icon {
                            source: "security-medium"
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: Kirigami.Units.iconSizes.smallMedium
                            isMask: true
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 1

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings.minNotifyUrgency
                                color: Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings.minNotifyUrgencyDesc
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                            }
                        }

                        QQC2.ComboBox {
                            id: urgencyCombo
                            readonly property var urgencyValues: ["", "normal", "high", "urgent"]
                            readonly property string modelUrgency: (accountDelegate.model.minNotifyUrgency || "").toLowerCase()
                            property bool countedOpen: false
                            Layout.preferredWidth: 200
                            model: [
                                I18n.strings.urgencyAll,
                                I18n.strings.urgencyNormal,
                                I18n.strings.urgencyHigh,
                                I18n.strings.urgencyUrgent
                            ]

                            function syncIndex() {
                                const cur = modelUrgency
                                let target = 0
                                if (cur !== "" && cur !== "low") {
                                    const idx = urgencyValues.indexOf(cur)
                                    if (idx >= 0) target = idx
                                }
                                if (currentIndex !== target) {
                                    currentIndex = target
                                }
                            }

                            Component.onCompleted: syncIndex()
                            Component.onDestruction: {
                                if (countedOpen) {
                                    countedOpen = false
                                    accountsPage.openComboCount = Math.max(0, accountsPage.openComboCount - 1)
                                }
                            }
                            onModelChanged: syncIndex()
                            onModelUrgencyChanged: syncIndex()

                            Connections {
                                target: urgencyCombo.popup
                                function onVisibleChanged() {
                                    if (urgencyCombo.popup.visible && !urgencyCombo.countedOpen) {
                                        urgencyCombo.countedOpen = true
                                        accountsPage.openComboCount++
                                    } else if (!urgencyCombo.popup.visible && urgencyCombo.countedOpen) {
                                        urgencyCombo.countedOpen = false
                                        accountsPage.openComboCount = Math.max(0, accountsPage.openComboCount - 1)
                                    }
                                }
                            }

                            Connections {
                                target: Core
                                function onSnapshotUpdated() {
                                    urgencyCombo.syncIndex()
                                }
                            }

                            onActivated: (idx) => {
                                const chosen = urgencyValues[idx] || ""
                                Core.setAccountDeliveryPolicy(
                                    accountDelegate.model.id,
                                    Boolean(accountDelegate.model.includeInBadge),
                                    Boolean(accountDelegate.model.notifyOs),
                                    chosen
                                )
                            }
                        }
                    }
                }

                FormCard.FormDelegateSeparator {
                    visible: Boolean(model.scopeApplicable)
                        && (!model.scopeHasRequired || !model.scopeHasRecommended)
                        && missingScopes.length > 0
                }

                FormCard.AbstractFormDelegate {
                    visible: Boolean(model.scopeApplicable)
                        && (!model.scopeHasRequired || !model.scopeHasRecommended)
                        && missingScopes.length > 0
                    background: null
                    topPadding: Kirigami.Units.largeSpacing
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.mediumSpacing + 2

                        Kirigami.Icon {
                            source: "dialog-warning"
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: Kirigami.Units.iconSizes.smallMedium
                            isMask: true
                            color: Kirigami.Theme.neutralTextColor
                            Layout.alignment: Qt.AlignTop
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 4

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: I18n.strings.oauthScopeHealth
                                textFormat: Text.PlainText
                                color: Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                textFormat: Text.PlainText
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                                text: I18n.strings.missingScopesPrefix + " " + missingScopes.join(", ")
                            }

                            RowLayout {
                                id: cliCmdRow
                                visible: Boolean(model.scopeExternallyManagedCli)
                                Layout.fillWidth: true
                                Layout.topMargin: 2
                                spacing: Kirigami.Units.smallSpacing

                                readonly property string refreshCmd: {
                                    const hostArg = (model.hostname && model.hostname !== "github.com")
                                        ? (" -h " + model.hostname)
                                        : ""
                                    return "gh auth refresh" + hostArg + " -s " + missingScopes.join(",")
                                }

                                Rectangle {
                                    Layout.fillWidth: true
                                    implicitHeight: cliCmdLabel.implicitHeight + 10
                                    radius: Kirigami.Units.cornerRadius
                                    color: Qt.alpha(Kirigami.Theme.textColor, ThemeCtrl.isDark ? 0.08 : 0.05)

                                    Kirigami.SelectableLabel {
                                        id: cliCmdLabel
                                        anchors {
                                            fill: parent
                                            leftMargin: 8
                                            rightMargin: 8
                                            topMargin: 5
                                            bottomMargin: 5
                                        }
                                        text: cliCmdRow.refreshCmd
                                        textFormat: Text.PlainText
                                        font.family: ThemeCtrl.fixedFont.family
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.textColor
                                        wrapMode: Text.WrapAnywhere
                                    }
                                }

                                QQC2.ToolButton {
                                    icon.name: "edit-copy"
                                    display: QQC2.AbstractButton.IconOnly
                                    QQC2.ToolTip.visible: hovered
                                    QQC2.ToolTip.text: I18n.strings.copyCommand
                                    onClicked: Core.copyToClipboard(cliCmdRow.refreshCmd)
                                }
                            }
                        }
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    visible: !model.isPrimary
                    text: I18n.strings.setPrimaryAccount
                    icon.name: "favorite"
                    onClicked: Core.setPrimaryAccount(model.id)
                }

                FormCard.FormDelegateSeparator {
                    visible: !model.isPrimary
                }

                FormCard.FormButtonDelegate {
                    visible: webNotificationsUrl.length > 0
                    text: I18n.strings.openWebNotifications
                    icon.name: "globe"
                    onClicked: {
                        if (webNotificationsUrl.length > 0) {
                            Core.openExternalUrl(webNotificationsUrl)
                        }
                    }
                }

                FormCard.FormDelegateSeparator {
                    visible: webNotificationsUrl.length > 0
                }

                FormCard.FormButtonDelegate {
                    text: I18n.strings.refreshAccountMetadata
                    icon.name: "view-refresh-symbolic"
                    onClicked: Core.refreshAccountMetadata(model.id)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.remove
                    icon.name: "edit-delete"
                    icon.color: accountsPage.negativeFg
                    Kirigami.Theme.colorSet: Kirigami.Theme.View
                    Kirigami.Theme.inherit: false
                    Kirigami.Theme.textColor: accountsPage.negativeFg
                    onClicked: {
                        accountsPage.pendingRemoveAccountId = model.id
                        accountsPage.pendingRemoveAccountLabel = (accountHandle.length > 0 ? accountHandle : localizedPlatform)
                            + " (" + model.hostname + ")"
                        removeAccountDialog.open()
                    }
                }
            }
        }
    }

    Kirigami.PromptDialog {
        id: removeAccountDialog
        title: I18n.strings.removeAccountConfirmTitle
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: removeAccountDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: accountsPage.pendingRemoveAccountLabel.length > 0
                ? accountsPage.pendingRemoveAccountLabel + "\n\n" + I18n.strings.removeAccountConfirmBody
                : I18n.strings.removeAccountConfirmBody
            textFormat: Text.PlainText
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.remove
            icon.name: "edit-delete"
            icon.color: accountsPage.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: accountsPage.negativeFg
            onClicked: {
                Core.removeAccount(accountsPage.pendingRemoveAccountId)
                removeAccountDialog.close()
            }
        }
    }
}

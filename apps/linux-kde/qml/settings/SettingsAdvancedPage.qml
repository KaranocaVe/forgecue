import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtQuick.Dialogs as Dialogs
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

FormCard.FormCardPage {
    id: advPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    property color negativeFg: Kirigami.Theme.negativeTextColor
    property string checkResultText: ""
    property bool checkResultValid: true

    title: I18n.strings.settingsAdvanced

    Dialogs.FileDialog {
        id: gitifyFileDialog
        title: I18n.strings.selectGitifyConfigTitle
        nameFilters: [I18n.strings.jsonFilesFilter, I18n.strings.allFilesFilter]
        onAccepted: {
            const raw = selectedFile.toString()
            if (raw.indexOf("file://") === 0) {
                gitifyPathField.text = decodeURIComponent(raw.slice(7))
            } else {
                gitifyPathField.text = raw
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.updatesSection
        maximumWidth: advPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: advPage.cardMaxWidth

        FormCard.AbstractFormDelegate {
            visible: Updater.selfUpdateSupported
            enabled: Updater.selfUpdateSupported
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: RowLayout {
                spacing: Kirigami.Units.mediumSpacing + 2

                Kirigami.Icon {
                    source: "system-software-update"
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                    isMask: true
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.updatePolicy
                        color: Kirigami.Theme.textColor
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.updatePolicyDesc
                        color: Kirigami.Theme.disabledTextColor
                        wrapMode: Text.Wrap
                    }
                }

                QQC2.ComboBox {
                    readonly property var policyValues: ["default", "enabled", "disabled"]
                    Layout.preferredWidth: 180
                    enabled: Updater.selfUpdateSupported
                    model: [
                        I18n.strings.updatePolicyDefault,
                        I18n.strings.updatePolicyAuto,
                        I18n.strings.updatePolicyNever
                    ]
                    currentIndex: {
                        const cur = ((Core.config.platform && Core.config.platform.automaticUpdates) || "default").toLowerCase()
                        const idx = policyValues.indexOf(cur)
                        return idx >= 0 ? idx : 0
                    }
                    onActivated: (idx) => {
                        Core.patchConfigFieldAsync("platform", "automaticUpdates", policyValues[idx] || "default")
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {
            visible: Updater.selfUpdateSupported
        }

        FormCard.FormSwitchDelegate {
            visible: Updater.selfUpdateSupported
            enabled: Updater.selfUpdateSupported
            text: I18n.strings.showUpdateNotifications
            description: I18n.strings.showUpdateNotificationsDesc
            icon.name: "notifications-symbolic"
            checked: (Core.config.platform && Core.config.platform.showUpdateNotifications !== undefined)
                ? Boolean(Core.config.platform.showUpdateNotifications)
                : true
            onToggled: Core.patchConfigFieldAsync("platform", "showUpdateNotifications", checked)
        }

        FormCard.FormDelegateSeparator {
            visible: Updater.selfUpdateSupported
        }

        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.mediumSpacing + 2

                    Kirigami.Icon {
                        source: "package-x-generic"
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        isMask: true
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: Updater.installSourceLabel
                            textFormat: Text.PlainText
                            color: Kirigami.Theme.textColor
                        }

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: Updater.statusText
                            textFormat: Text.PlainText
                            color: Kirigami.Theme.disabledTextColor
                            wrapMode: Text.Wrap
                        }
                    }

                    QQC2.Button {
                        enabled: Updater.selfUpdateSupported && !Updater.checking && !Updater.downloading
                        highlighted: Updater.availableVersion.length > 0 && !Updater.downloading
                        icon.name: Updater.availableVersion.length > 0 ? "download" : "view-refresh-symbolic"
                        text: {
                            if (Updater.downloading) return I18n.strings.downloadingUpdate
                            if (Updater.checking) return I18n.strings.checkingUpdates
                            if (Updater.availableVersion.length > 0) return I18n.strings.downloadAndRestart
                            return I18n.strings.checkForUpdates
                        }
                        onClicked: {
                            if (Updater.availableVersion.length > 0) {
                                Updater.downloadAndApplyUpdate()
                            } else {
                                Updater.checkForUpdates(true)
                            }
                        }
                    }
                }

                QQC2.ProgressBar {
                    visible: Updater.downloading
                    Layout.fillWidth: true
                    from: 0
                    to: 100
                    indeterminate: Updater.downloadProgress <= 0
                    value: Updater.downloadProgress
                }
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.configFile
        maximumWidth: advPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: advPage.cardMaxWidth

        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: RowLayout {
                spacing: Kirigami.Units.mediumSpacing + 2

                Kirigami.Icon {
                    source: "folder-documents"
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                    isMask: true
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 2

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.configPathLabel
                        color: Kirigami.Theme.textColor
                    }

                    Kirigami.SelectableLabel {
                        Layout.fillWidth: true
                        text: (!Core.configPath || Core.configPath === ":memory:")
                            ? I18n.strings.inMemorySession
                            : Core.configPath
                        textFormat: Text.PlainText
                        font.family: ThemeCtrl.fixedFont.family
                        font.pointSize: ThemeCtrl.smallFontPointSize
                        color: Kirigami.Theme.disabledTextColor
                        wrapMode: Text.WrapAnywhere
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormButtonDelegate {
            text: I18n.strings.checkConfig
            icon.name: "document-properties"
            onClicked: {
                const st = Core.checkConfigStrict()
                advPage.checkResultValid = Boolean(st.valid)
                advPage.checkResultText = st.valid
                    ? I18n.strings.configValidMessage
                    : (st.error || I18n.strings.configCheckFailed)
            }
        }

        FormCard.FormDelegateSeparator {}

        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.mediumSpacing + 2

                    Kirigami.Icon {
                        source: "document-import"
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        isMask: true
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.importGitify
                        color: Kirigami.Theme.textColor
                    }
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.TextField {
                        id: gitifyPathField
                        Layout.fillWidth: true
                        placeholderText: "/path/to/gitify/config.json"
                        onAccepted: {
                            if (text.trim().length > 0) {
                                Core.importGitifyConfig(text.trim())
                            }
                        }
                    }

                    QQC2.Button {
                        text: I18n.strings.browseAction
                        icon.name: "document-open"
                        onClicked: gitifyFileDialog.open()
                    }

                    QQC2.Button {
                        text: I18n.strings.importAction
                        icon.name: "document-import"
                        enabled: gitifyPathField.text.trim().length > 0
                        onClicked: Core.importGitifyConfig(gitifyPathField.text.trim())
                    }
                }
            }
        }
    }

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        Layout.maximumWidth: advPage.cardMaxWidth
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.largeSpacing
        visible: advPage.checkResultText.length > 0
        type: advPage.checkResultValid ? Kirigami.MessageType.Positive : Kirigami.MessageType.Error
        text: advPage.checkResultText
    }

    FormCard.FormHeader {
        title: I18n.strings.dangerZone
        maximumWidth: advPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: advPage.cardMaxWidth

        FormCard.FormButtonDelegate {
            text: I18n.strings.resetSettings
            description: I18n.strings.resetSettingsDesc
            icon.name: "edit-undo"
            onClicked: Core.resetSettings()
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormButtonDelegate {
            text: I18n.strings.resetConfigFile
            description: I18n.strings.resetConfigFileDesc
            icon.name: "document-revert"
            onClicked: resetConfigDialog.open()
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormButtonDelegate {
            text: I18n.strings.fullReset
            description: I18n.strings.fullResetDesc
            icon.name: "edit-delete"
            icon.color: advPage.negativeFg
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: fullResetDialog.open()
        }
    }

    Kirigami.PromptDialog {
        id: resetConfigDialog
        title: I18n.strings.resetConfigConfirmTitle
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: resetConfigDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: I18n.strings.resetConfigConfirmBody
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.resetConfigFile
            icon.name: "document-revert"
            icon.color: advPage.negativeFg
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: {
                Core.resetConfigFile()
                resetConfigDialog.close()
            }
        }
    }

    Kirigami.PromptDialog {
        id: fullResetDialog
        title: I18n.strings.fullResetTitle
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: fullResetDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: I18n.strings.fullResetBody
            textFormat: Text.PlainText
            wrapMode: Text.Wrap
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.fullReset
            icon.name: "edit-delete"
            icon.color: advPage.negativeFg
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: {
                Core.fullReset()
                fullResetDialog.close()
            }
        }
    }
}

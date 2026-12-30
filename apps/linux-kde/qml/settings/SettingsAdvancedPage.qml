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
    property string importResultText: ""
    property int importResultType: Kirigami.MessageType.Information
    property bool gitifyImporting: false
    readonly property bool hasOpenDialog: resetSettingsDialog.visible
        || resetConfigDialog.visible
        || fullResetDialog.visible
        || gitifyFileDialog.visible
        || updatePolicyCombo.popup.visible

    title: I18n.strings.settingsAdvanced

    function closeDialogs() {
        resetSettingsDialog.close()
        resetConfigDialog.close()
        fullResetDialog.close()
    }

    function syncFromConfig() {
        updatePolicyCombo.syncIndex()
        const p = Core.config.platform || ({})
        showUpdateNotifsSwitch.checked = p.showUpdateNotifications !== undefined
            ? Boolean(p.showUpdateNotifications)
            : true
    }

    function runGitifyImport(rawPath) {
        if (Core.configReadOnly || gitifyImporting) return
        const p = String(rawPath || "").trim()
        if (p.length === 0) return
        gitifyImporting = true
        Core.importGitifyConfig(p)
    }

    Component.onCompleted: syncFromConfig()

    Connections {
        target: Core
        function onConfigChanged() {
            advPage.syncFromConfig()
        }
        function onGitifyImportCompleted(ok, warnings, errorMessage) {
            advPage.gitifyImporting = false
            if (ok) {
                const warns = warnings || []
                if (warns.length > 0) {
                    advPage.importResultType = Kirigami.MessageType.Warning
                    advPage.importResultText = I18n.strings.toastImportedGitify + " (" + warns.join("; ") + ")"
                } else {
                    advPage.importResultType = Kirigami.MessageType.Positive
                    advPage.importResultText = I18n.strings.toastImportedGitify
                }
            } else {
                advPage.importResultType = Kirigami.MessageType.Error
                advPage.importResultText = errorMessage || I18n.strings.configCheckFailed
            }
            importResultBanner.visible = advPage.importResultText.length > 0
        }
    }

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
                    id: updatePolicyCombo
                    readonly property var policyValues: ["default", "enabled", "disabled"]
                    Layout.preferredWidth: 180
                    enabled: Updater.selfUpdateSupported && !Core.configReadOnly
                    model: [
                        I18n.strings.updatePolicyDefault,
                        I18n.strings.updatePolicyAuto,
                        I18n.strings.updatePolicyNever
                    ]

                    function syncIndex() {
                        const cur = ((Core.config.platform && Core.config.platform.automaticUpdates) || "default").toLowerCase()
                        const idx = policyValues.indexOf(cur)
                        const target = idx >= 0 ? idx : 0
                        if (currentIndex !== target) {
                            currentIndex = target
                        }
                    }

                    Component.onCompleted: syncIndex()
                    onModelChanged: syncIndex()

                    onActivated: (idx) => {
                        if (Core.configReadOnly) {
                            syncIndex()
                            return
                        }
                        Core.patchConfigFieldAsync("platform", "automaticUpdates", policyValues[idx] || "default")
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {
            visible: Updater.selfUpdateSupported
        }

        FormCard.FormSwitchDelegate {
            id: showUpdateNotifsSwitch
            visible: Updater.selfUpdateSupported
            enabled: Updater.selfUpdateSupported && !Core.configReadOnly
            text: I18n.strings.showUpdateNotifications
            description: I18n.strings.showUpdateNotificationsDesc
            icon.name: "notifications-symbolic"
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
                        visible: Updater.selfUpdateSupported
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
                checkResultBanner.visible = advPage.checkResultText.length > 0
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
                        enabled: !Core.configReadOnly
                        Layout.fillWidth: true
                        placeholderText: "/path/to/gitify/config.json"
                        onAccepted: advPage.runGitifyImport(text)
                    }

                    QQC2.Button {
                        text: I18n.strings.browseAction
                        icon.name: "document-open"
                        enabled: !Core.configReadOnly
                        onClicked: gitifyFileDialog.open()
                    }

                    QQC2.Button {
                        text: I18n.strings.importAction
                        icon.name: "document-import"
                        enabled: !Core.configReadOnly && !advPage.gitifyImporting && gitifyPathField.text.trim().length > 0
                        onClicked: advPage.runGitifyImport(gitifyPathField.text)
                    }
                }
            }
        }
    }

    Kirigami.InlineMessage {
        id: checkResultBanner
        Layout.fillWidth: true
        Layout.maximumWidth: advPage.cardMaxWidth
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.largeSpacing
        visible: false
        showCloseButton: true
        type: advPage.checkResultValid ? Kirigami.MessageType.Positive : Kirigami.MessageType.Error
        text: advPage.checkResultText
        onVisibleChanged: {
            if (!visible && advPage.checkResultText.length > 0) {
                advPage.checkResultText = ""
            }
        }
    }

    Kirigami.InlineMessage {
        id: importResultBanner
        Layout.fillWidth: true
        Layout.maximumWidth: advPage.cardMaxWidth
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.smallSpacing
        visible: false
        showCloseButton: true
        type: advPage.importResultType
        text: advPage.importResultText
        onVisibleChanged: {
            if (!visible && advPage.importResultText.length > 0) {
                advPage.importResultText = ""
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.dangerZone
        maximumWidth: advPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: advPage.cardMaxWidth

        FormCard.FormButtonDelegate {
            enabled: !Core.configReadOnly
            text: I18n.strings.resetSettings
            description: I18n.strings.resetSettingsDesc
            icon.name: "edit-undo"
            onClicked: resetSettingsDialog.open()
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
            Kirigami.Theme.colorSet: Kirigami.Theme.View
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: fullResetDialog.open()
        }
    }

    Kirigami.PromptDialog {
        id: resetSettingsDialog
        title: I18n.strings.resetSettingsConfirmTitle
        standardButtons: Kirigami.Dialog.NoButton
        customFooterActions: [
            Kirigami.Action {
                text: I18n.strings.cancel
                icon.name: "dialog-cancel"
                onTriggered: resetSettingsDialog.close()
            }
        ]
        mainItem: QQC2.Label {
            text: I18n.strings.resetSettingsConfirmBody
            textFormat: Text.PlainText
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.resetSettings
            icon.name: "edit-undo"
            icon.color: advPage.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: {
                Core.resetSettings()
                resetSettingsDialog.close()
            }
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
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.resetConfigFile
            icon.name: "document-revert"
            icon.color: advPage.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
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
            wrapMode: Text.WrapAtWordBoundaryOrAnywhere
        }
        footerTrailingComponent: QQC2.Button {
            text: I18n.strings.fullReset
            icon.name: "edit-delete"
            icon.color: advPage.negativeFg
            Kirigami.Theme.colorSet: Kirigami.Theme.Button
            Kirigami.Theme.inherit: false
            Kirigami.Theme.textColor: advPage.negativeFg
            onClicked: {
                Core.fullReset()
                fullResetDialog.close()
            }
        }
    }
}

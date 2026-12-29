import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import "../components" as Ui

FormCard.FormCardPage {
    id: generalPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    property string shortcutError: ""

    title: I18n.strings.settingsGeneral

    function applyShortcut(rawShortcut) {
        const res = Core.validateShortcut(rawShortcut)
        if (!res.ok) {
            shortcutError = res.error || I18n.strings.invalidShortcut
            return false
        }
        shortcutError = ""
        shortcutField.text = res.canonical
        Core.patchConfigFieldAsync("platform", "openShortcut", res.canonical)
        return true
    }

    FormCard.FormHeader {
        title: I18n.strings.appearance
        maximumWidth: generalPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: generalPage.cardMaxWidth

        // Plasma 6 Visual Theme Preview Cards (Follow Plasma split light/dark, Breeze Light, Breeze Dark)
        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.mediumSpacing + 4

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.mediumSpacing + 2

                    Kirigami.Icon {
                        source: "color-mode-black-white-symbolic"
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        isMask: true
                    }

                    QQC2.Label {
                        text: I18n.strings.theme
                        Layout.fillWidth: true
                        color: Kirigami.Theme.textColor
                    }
                }

                Ui.ThemePreviewPicker {
                    Layout.fillWidth: true
                    currentTheme: ThemeCtrl.currentTheme
                    labelSystem: I18n.strings.themeSystem
                    labelLight: I18n.strings.themeLight
                    labelDark: I18n.strings.themeDark
                    onThemeSelected: (themeId) => {
                        Core.patchConfigFieldAsync("ui", "theme", themeId)
                        ThemeCtrl.applyTheme(themeId)
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {}

        // Inbox Density: Enclosed BreezeSegmentedControl
        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.mediumSpacing + 2

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.mediumSpacing + 2

                    Kirigami.Icon {
                        source: "view-list-details"
                        implicitWidth: Kirigami.Units.iconSizes.smallMedium
                        implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        isMask: true
                    }

                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1

                        QQC2.Label {
                            text: I18n.strings.density
                            color: Kirigami.Theme.textColor
                        }

                        QQC2.Label {
                            text: I18n.strings.densityDesc
                            color: Kirigami.Theme.disabledTextColor
                            wrapMode: Text.Wrap
                            Layout.fillWidth: true
                        }
                    }
                }

                Ui.BreezeSegmentedControl {
                    Layout.fillWidth: true
                    currentIndex: Core.compactDensity ? 1 : 0
                    options: [
                        {
                            id: "comfortable",
                            text: I18n.strings.densityComfortable,
                            iconName: "view-list-details"
                        },
                        {
                            id: "compact",
                            text: I18n.strings.densityCompact,
                            iconName: "view-list-text"
                        }
                    ]
                    onActivated: (idx) => {
                        Core.compactDensity = (idx === 1)
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {}

        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: RowLayout {
                spacing: Kirigami.Units.mediumSpacing + 2

                Kirigami.Icon {
                    source: "languages"
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                    isMask: true
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.language
                        color: Kirigami.Theme.textColor
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.languageDesc
                        color: Kirigami.Theme.disabledTextColor
                        wrapMode: Text.Wrap
                    }
                }

                QQC2.ComboBox {
                    Layout.preferredWidth: 220
                    readonly property var supportedList: I18n.supportedLanguages || []
                    model: {
                        let items = [I18n.strings.systemDefault]
                        for (let i = 0; i < supportedList.length; ++i) {
                            const lang = supportedList[i]
                            items.push(lang.nativeName + " (" + lang.code + ")")
                        }
                        return items
                    }
                    currentIndex: {
                        if (I18n.language.length === 0) {
                            return 0
                        }
                        const l = (Core.config.ui && Core.config.ui.language)
                            ? String(Core.config.ui.language).trim()
                            : ""
                        if (l.length === 0 || l.toLowerCase() === "system") {
                            return 0
                        }
                        for (let i = 0; i < supportedList.length; ++i) {
                            if (supportedList[i].code === l) {
                                return i + 1
                            }
                        }
                        return 0
                    }
                    onActivated: (idx) => {
                        if (idx > 0 && idx <= supportedList.length) {
                            const code = supportedList[idx - 1].code
                            Core.patchConfigFieldAsync("ui", "language", code)
                            I18n.language = code
                        } else {
                            Core.patchConfigFieldAsync("ui", "language", null)
                            I18n.language = "system"
                        }
                    }
                }
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.syncBehavior
        maximumWidth: generalPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: generalPage.cardMaxWidth

        FormCard.AbstractFormDelegate {
            background: null
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: RowLayout {
                spacing: Kirigami.Units.mediumSpacing + 2

                Kirigami.Icon {
                    source: "view-refresh-symbolic"
                    implicitWidth: Kirigami.Units.iconSizes.smallMedium
                    implicitHeight: Kirigami.Units.iconSizes.smallMedium
                    isMask: true
                }

                ColumnLayout {
                    Layout.fillWidth: true
                    spacing: 1

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.fetchInterval
                        color: Kirigami.Theme.textColor
                    }

                    QQC2.Label {
                        Layout.fillWidth: true
                        text: I18n.strings.fetchIntervalDesc
                        color: Kirigami.Theme.disabledTextColor
                        wrapMode: Text.Wrap
                    }
                }

                QQC2.SpinBox {
                    id: fetchIntervalSpin
                    Layout.preferredWidth: 140
                    from: 1
                    to: 60
                    textFromValue: (v) => v + " " + I18n.strings.minutesShort
                    valueFromText: (t) => {
                        const parsed = parseInt(t, 10)
                        return isNaN(parsed) ? 1 : Math.max(1, Math.min(60, parsed))
                    }

                    function syncFromConfig() {
                        const mins = Math.max(
                            1,
                            Math.min(60, Math.round(((Core.config.settings && Core.config.settings.fetchIntervalMs) || 60000) / 60000))
                        )
                        if (value !== mins) {
                            value = mins
                        }
                    }

                    function refreshDisplayText() {
                        if (contentItem && contentItem.text !== undefined) {
                            contentItem.text = textFromValue(value, locale)
                        }
                    }

                    Component.onCompleted: syncFromConfig()

                    Connections {
                        target: Core
                        function onConfigChanged() {
                            fetchIntervalSpin.syncFromConfig()
                        }
                    }

                    Connections {
                        target: I18n
                        function onLanguageChanged() {
                            fetchIntervalSpin.refreshDisplayText()
                        }
                    }

                    onValueModified: {
                        const targetMs = value * 60000
                        const curMs = (Core.config.settings && Core.config.settings.fetchIntervalMs) || 60000
                        if (targetMs !== curMs) {
                            Core.patchConfigFieldAsync("settings", "fetchIntervalMs", targetMs)
                        }
                    }
                }
            }
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.detailedNotifications
            description: I18n.strings.detailedNotificationsDesc
            icon.name: "run-build"
            checked: Core.config.settings ? Boolean(Core.config.settings.detailedNotifications) : true
            onToggled: Core.patchConfigFieldAsync("settings", "detailedNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.participatingOnly
            description: I18n.strings.participatingOnlyDesc
            icon.name: "im-user"
            checked: Core.config.settings ? Boolean(Core.config.settings.participating) : false
            onToggled: Core.patchConfigFieldAsync("settings", "participating", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.fetchRead
            description: I18n.strings.fetchReadDesc
            icon.name: "mail-mark-read"
            checked: Core.config.settings ? Boolean(Core.config.settings.fetchReadNotifications) : false
            onToggled: Core.patchConfigFieldAsync("settings", "fetchReadNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.markDoneOnOpen
            description: I18n.strings.markDoneOnOpenDesc
            icon.name: "globe"
            checked: Core.config.settings ? Boolean(Core.config.settings.markAsDoneOnOpen) : false
            onToggled: Core.patchConfigFieldAsync("settings", "markAsDoneOnOpen", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.delayState
            description: I18n.strings.delayStateDesc
            icon.name: "clock"
            checked: Core.config.settings ? Boolean(Core.config.settings.delayNotificationState) : false
            onToggled: Core.patchConfigFieldAsync("settings", "delayNotificationState", checked)
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.globalShortcut
        maximumWidth: generalPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: generalPage.cardMaxWidth

        FormCard.FormSwitchDelegate {
            text: I18n.strings.globalShortcut
            icon.name: "configure-shortcuts"
            checked: Core.config.platform ? Boolean(Core.config.platform.keyboardShortcut) : false
            onToggled: Core.patchConfigFieldAsync("platform", "keyboardShortcut", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.AbstractFormDelegate {
            background: null
            enabled: Core.config.platform ? Boolean(Core.config.platform.keyboardShortcut) : false
            topPadding: Kirigami.Units.largeSpacing
            bottomPadding: Kirigami.Units.largeSpacing
            contentItem: ColumnLayout {
                spacing: Kirigami.Units.smallSpacing

                QQC2.Label {
                    Layout.fillWidth: true
                    text: I18n.strings.shortcutAccelerator
                    color: Kirigami.Theme.textColor
                }

                RowLayout {
                    Layout.fillWidth: true
                    spacing: Kirigami.Units.smallSpacing

                    QQC2.TextField {
                        id: shortcutField
                        Layout.fillWidth: true
                        placeholderText: "CommandOrControl+Shift+Alt+G"
                        text: (Core.config.platform && Core.config.platform.openShortcut) || "CommandOrControl+Shift+Alt+G"
                        onAccepted: generalPage.applyShortcut(text)

                        Connections {
                            target: Core
                            function onConfigChanged() {
                                const cfgVal = (Core.config.platform && Core.config.platform.openShortcut) || ""
                                if (cfgVal.length > 0 && !shortcutField.activeFocus && shortcutField.text !== cfgVal) {
                                    shortcutField.text = cfgVal
                                }
                            }
                        }
                    }

                    QQC2.Button {
                        text: I18n.strings.save
                        icon.name: "document-save"
                        enabled: shortcutField.text.trim().length > 0
                        onClicked: generalPage.applyShortcut(shortcutField.text)
                    }
                }
            }
        }
    }

    Kirigami.InlineMessage {
        Layout.fillWidth: true
        Layout.maximumWidth: generalPage.cardMaxWidth
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.smallSpacing
        visible: generalPage.shortcutError.length > 0
        type: Kirigami.MessageType.Error
        text: generalPage.shortcutError
    }
}

import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import "../components" as Ui

FormCard.FormCardPage {
    id: generalPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    readonly property bool hasOpenDialog: languageCombo.popup.visible

    title: I18n.strings.settingsGeneral

    function syncSwitchesFromConfig() {
        const s = Core.config.settings || ({})
        detailedSwitch.checked = s.detailedNotifications !== undefined ? Boolean(s.detailedNotifications) : true
        participatingSwitch.checked = Boolean(s.participating)
        fetchReadSwitch.checked = Boolean(s.fetchReadNotifications)
        markDoneOnOpenSwitch.checked = Boolean(s.markAsDoneOnOpen)
        delayStateSwitch.checked = Boolean(s.delayNotificationState)
    }

    Component.onCompleted: syncSwitchesFromConfig()

    Connections {
        target: Core
        function onConfigChanged() {
            generalPage.syncSwitchesFromConfig()
        }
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
                    enabled: !Core.configReadOnly
                    currentTheme: ThemeCtrl.currentTheme
                    labelSystem: I18n.strings.themeSystem
                    labelLight: I18n.strings.themeLight
                    labelDark: I18n.strings.themeDark
                    onThemeSelected: (themeId) => {
                        if (Core.configReadOnly) return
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
                    id: languageCombo
                    Layout.preferredWidth: 220
                    enabled: !Core.configReadOnly
                    readonly property var supportedList: I18n.supportedLanguages || []
                    property var pendingLang: null

                    model: {
                        let items = [I18n.strings.systemDefault]
                        for (let i = 0; i < supportedList.length; ++i) {
                            const lang = supportedList[i]
                            items.push(lang.nativeName + " (" + lang.code + ")")
                        }
                        return items
                    }

                    function syncIndex() {
                        const cfgLang = (Core.config.ui && Core.config.ui.language)
                            ? String(Core.config.ui.language).trim()
                            : ""
                        const effective = pendingLang !== null ? String(pendingLang) : cfgLang
                        let target = 0
                        if (effective.length > 0 && effective.toLowerCase() !== "system") {
                            for (let i = 0; i < supportedList.length; ++i) {
                                if (supportedList[i].code === effective) {
                                    target = i + 1
                                    break
                                }
                            }
                        }
                        if (currentIndex !== target) {
                            currentIndex = target
                        }
                    }

                    Component.onCompleted: syncIndex()
                    onModelChanged: syncIndex()

                    Connections {
                        target: Core
                        function onConfigChanged() {
                            languageCombo.pendingLang = null
                            languageCombo.syncIndex()
                        }
                    }

                    Connections {
                        target: I18n
                        function onLanguageChanged() {
                            languageCombo.syncIndex()
                        }
                    }

                    onActivated: (idx) => {
                        if (Core.configReadOnly) {
                            syncIndex()
                            return
                        }
                        if (idx > 0 && idx <= supportedList.length) {
                            const code = supportedList[idx - 1].code
                            pendingLang = code
                            Core.patchConfigFieldAsync("ui", "language", code)
                            I18n.language = code
                        } else {
                            pendingLang = ""
                            Core.patchConfigFieldAsync("ui", "language", null)
                            I18n.language = "system"
                        }
                        syncIndex()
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
                    enabled: !Core.configReadOnly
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
            id: detailedSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.detailedNotifications
            description: I18n.strings.detailedNotificationsDesc
            icon.name: "run-build"
            onToggled: Core.patchConfigFieldAsync("settings", "detailedNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: participatingSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.participatingOnly
            description: I18n.strings.participatingOnlyDesc
            icon.name: "im-user"
            onToggled: Core.patchConfigFieldAsync("settings", "participating", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: fetchReadSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.fetchRead
            description: I18n.strings.fetchReadDesc
            icon.name: "mail-mark-read"
            onToggled: Core.patchConfigFieldAsync("settings", "fetchReadNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: markDoneOnOpenSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.markDoneOnOpen
            description: I18n.strings.markDoneOnOpenDesc
            icon.name: "globe"
            onToggled: Core.patchConfigFieldAsync("settings", "markAsDoneOnOpen", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: delayStateSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.delayState
            description: I18n.strings.delayStateDesc
            icon.name: "clock"
            onToggled: Core.patchConfigFieldAsync("settings", "delayNotificationState", checked)
        }
    }
}

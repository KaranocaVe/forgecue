import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import org.kde.kirigamiaddons.formcard as FormCard
import org.kde.kirigamiaddons.settings as Settings
import "components" as Ui

Settings.ConfigurationView {
    id: configView

    signal addAccountRequested()

    // Balanced Plasma 6 System Settings FormCard width (612px inside 646px right pane)
    readonly property real cardMaxWidth: Kirigami.Units.gridUnit * 34

    title: I18n.strings.settings

    function openSized(defaultModule) {
        configView.open(defaultModule || "general")
        if (configView.configViewItem) {
            configView.configViewItem.minimumWidth = 720
            configView.configViewItem.minimumHeight = 520
            configView.configViewItem.width = 880
            configView.configViewItem.height = 620
            Qt.callLater(function() {
                if (configView.configViewItem && configView.configViewItem.contentItem) {
                    configView.configViewItem.contentItem.forceActiveFocus()
                }
            })
        }
    }

    function cloneConfig() {
        return JSON.parse(JSON.stringify(Core.config))
    }

    function updateSectionField(sectionName, fieldName, value) {
        let cfg = cloneConfig()
        if (!cfg[sectionName]) cfg[sectionName] = {}
        cfg[sectionName][fieldName] = value
        Core.updateConfig(cfg)
    }

    // 100% Verified Monochrome Breeze Module Icons
    modules: [
        Settings.ConfigurationModule {
            moduleId: "general"
            text: I18n.strings.settingsGeneral
            icon.name: "configure"
            page: () => generalPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "notifications"
            text: I18n.strings.settingsNotifications
            icon.name: "notifications-symbolic"
            page: () => notificationsPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "filters"
            text: I18n.strings.settingsFilters
            icon.name: "view-filter"
            page: () => filtersPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "accounts"
            text: I18n.strings.settingsAccounts
            icon.name: "user-identity"
            page: () => accountsPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "advanced"
            text: I18n.strings.settingsAdvanced
            icon.name: "drive-harddisk-symbolic"
            page: () => advancedPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "about"
            text: "About ForgeCue"
            icon.name: "help-about-symbolic"
            category: "About"
            page: () => Qt.createComponent("org.kde.kirigamiaddons.formcard", "AboutPage")
        }
    ]

    // ---- 1. General Module ----
    readonly property Component generalPageComp: Component {
        FormCard.FormCardPage {
            title: I18n.strings.settingsGeneral

            FormCard.FormHeader {
                title: I18n.strings.appearance
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                // Color Scheme Selector (FormRadioSelectorDelegate)
                FormCard.AbstractFormDelegate {
                    background: null
                    bottomPadding: 0
                    contentItem: RowLayout {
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
                }

                FormCard.FormRadioSelectorDelegate {
                    consistentWidth: true
                    topPadding: Kirigami.Units.smallSpacing
                    selectedIndex: {
                        const t = (Core.config.ui && Core.config.ui.theme) ? Core.config.ui.theme : "SYSTEM"
                        if (t.indexOf("LIGHT") === 0) return 1
                        if (t.indexOf("DARK") === 0) return 2
                        return 0
                    }
                    actions: [
                        Kirigami.Action {
                            text: I18n.strings.themeSystem
                            icon.name: "preferences-system-symbolic"
                            checkable: true
                            checked: {
                                const t = (Core.config.ui && Core.config.ui.theme) ? Core.config.ui.theme : "SYSTEM"
                                return t.indexOf("LIGHT") !== 0 && t.indexOf("DARK") !== 0
                            }
                            onTriggered: {
                                configView.updateSectionField("ui", "theme", "SYSTEM")
                                ThemeCtrl.applyTheme("SYSTEM")
                            }
                        },
                        Kirigami.Action {
                            text: I18n.strings.themeLight
                            icon.name: "brightness-high"
                            checkable: true
                            checked: Boolean(Core.config.ui && Core.config.ui.theme && Core.config.ui.theme.indexOf("LIGHT") === 0)
                            onTriggered: {
                                configView.updateSectionField("ui", "theme", "LIGHT")
                                ThemeCtrl.applyTheme("LIGHT")
                            }
                        },
                        Kirigami.Action {
                            text: I18n.strings.themeDark
                            icon.name: "brightness-low"
                            checkable: true
                            checked: Boolean(Core.config.ui && Core.config.ui.theme && Core.config.ui.theme.indexOf("DARK") === 0)
                            onTriggered: {
                                configView.updateSectionField("ui", "theme", "DARK")
                                ThemeCtrl.applyTheme("DARK")
                            }
                        }
                    ]
                }

                FormCard.FormDelegateSeparator {}

                // Inbox Density Selector (Bidirectionally synced with StatusBar!)
                FormCard.AbstractFormDelegate {
                    background: null
                    bottomPadding: 0
                    contentItem: RowLayout {
                        spacing: Kirigami.Units.mediumSpacing + 2

                        Kirigami.Icon {
                            source: "view-list-details"
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: Kirigami.Units.iconSizes.smallMedium
                            isMask: true
                        }

                        ColumnLayout {
                            Layout.fillWidth: true
                            spacing: 0

                            QQC2.Label {
                                text: I18n.strings.density
                                color: Kirigami.Theme.textColor
                            }

                            QQC2.Label {
                                text: I18n.strings.densityDesc
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                                Layout.fillWidth: true
                            }
                        }
                    }
                }

                Loader {
                    Layout.fillWidth: true
                    property int syncRev: Core.compactDensity ? 1 : 0
                    sourceComponent: FormCard.FormRadioSelectorDelegate {
                        consistentWidth: true
                        topPadding: Kirigami.Units.smallSpacing
                        selectedIndex: Core.compactDensity ? 1 : 0
                        actions: [
                            Kirigami.Action {
                                text: I18n.strings.densityComfortable
                                icon.name: "view-list-details"
                                checkable: true
                                checked: !Core.compactDensity
                                onTriggered: Core.compactDensity = false
                            },
                            Kirigami.Action {
                                text: I18n.strings.densityCompact
                                icon.name: "view-list-text"
                                checkable: true
                                checked: Core.compactDensity
                                onTriggered: Core.compactDensity = true
                            }
                        ]
                    }
                    onSyncRevChanged: {
                        active = false
                        active = true
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormComboBoxDelegate {
                    text: I18n.strings.language
                    description: I18n.strings.languageDesc
                    icon.name: "languages"
                    model: ["System Default", "English (en)", "简体中文 (zh-Hans)"]
                    currentIndex: {
                        const l = (Core.config.ui && Core.config.ui.language) ? Core.config.ui.language : ""
                        if (l === "en") return 1
                        if (l === "zh-Hans") return 2
                        return 0
                    }
                    onActivated: (idx) => {
                        let cfg = configView.cloneConfig()
                        if (!cfg.ui) cfg.ui = {}
                        if (idx === 1) cfg.ui.language = "en"
                        else if (idx === 2) cfg.ui.language = "zh-Hans"
                        else delete cfg.ui.language
                        Core.updateConfig(cfg)
                        I18n.language = idx === 1 ? "en" : (idx === 2 ? "zh-Hans" : "system")
                    }
                }
            }

            FormCard.FormHeader {
                title: I18n.strings.syncBehavior
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormSpinBoxDelegate {
                    label: I18n.strings.fetchInterval
                    from: 1
                    to: 60
                    textFromValue: (v) => v + " min"
                    value: Math.max(1, Math.round(((Core.config.settings && Core.config.settings.fetchIntervalMs) || 60000) / 60000))
                    onValueChanged: {
                        const targetMs = value * 60000
                        const curMs = (Core.config.settings && Core.config.settings.fetchIntervalMs) || 60000
                        if (targetMs !== curMs) {
                            configView.updateSectionField("settings", "fetchIntervalMs", targetMs)
                        }
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.detailedNotifications
                    description: I18n.strings.detailedNotificationsDesc
                    icon.name: "run-build"
                    checked: Core.config.settings ? Boolean(Core.config.settings.detailedNotifications) : true
                    onToggled: configView.updateSectionField("settings", "detailedNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.participatingOnly
                    description: I18n.strings.participatingOnlyDesc
                    icon.name: "im-user"
                    checked: Core.config.settings ? Boolean(Core.config.settings.participating) : false
                    onToggled: configView.updateSectionField("settings", "participating", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.fetchRead
                    description: I18n.strings.fetchReadDesc
                    icon.name: "mail-mark-read"
                    checked: Core.config.settings ? Boolean(Core.config.settings.fetchReadNotifications) : false
                    onToggled: configView.updateSectionField("settings", "fetchReadNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.markDoneOnOpen
                    description: I18n.strings.markDoneOnOpenDesc
                    icon.name: "external-link-symbolic"
                    checked: Core.config.settings ? Boolean(Core.config.settings.markAsDoneOnOpen) : false
                    onToggled: configView.updateSectionField("settings", "markAsDoneOnOpen", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.delayState
                    description: I18n.strings.delayStateDesc
                    icon.name: "clock"
                    checked: Core.config.settings ? Boolean(Core.config.settings.delayNotificationState) : false
                    onToggled: configView.updateSectionField("settings", "delayNotificationState", checked)
                }
            }
        }
    }

    // ---- 2. Notifications Module ----
    readonly property Component notificationsPageComp: Component {
        FormCard.FormCardPage {
            title: I18n.strings.settingsNotifications

            FormCard.FormHeader {
                title: I18n.strings.desktopAlerts
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.showOsNotifications
                    description: I18n.strings.showOsNotificationsDesc
                    icon.name: "notifications-symbolic"
                    checked: Core.config.platform ? Boolean(Core.config.platform.showNotifications) : true
                    onToggled: configView.updateSectionField("platform", "showNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.playSound
                    description: I18n.strings.playSoundDesc
                    icon.name: "audio-volume-high"
                    checked: Core.config.platform ? Boolean(Core.config.platform.playSound) : true
                    onToggled: configView.updateSectionField("platform", "playSound", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.showTrayCount
                    description: I18n.strings.showTrayCountDesc
                    icon.name: "mail-folder-inbox"
                    checked: Core.config.platform ? Boolean(Core.config.platform.useUnreadActiveIcon) : true
                    onToggled: configView.updateSectionField("platform", "useUnreadActiveIcon", checked)
                }
            }
        }
    }

    // ---- 3. Filters Module (with core search token validation & removable Kirigami.Chips) ----
    readonly property Component filtersPageComp: Component {
        FormCard.FormCardPage {
            id: filtersPage
            title: I18n.strings.settingsFilters

            property string tokenError: ""

            function addToken(listKey, rawInput) {
                const res = Core.validateSearchToken(rawInput)
                if (!res.ok) {
                    tokenError = res.error || "Invalid search token"
                    return false
                }
                tokenError = ""
                let cfg = configView.cloneConfig()
                if (!cfg.filters) cfg.filters = {}
                let arr = cfg.filters[listKey] ? cfg.filters[listKey].slice() : []
                if (arr.indexOf(res.canonical) === -1) {
                    arr.push(res.canonical)
                }
                cfg.filters[listKey] = arr
                return Core.updateConfig(cfg)
            }

            function removeToken(listKey, token) {
                let cfg = configView.cloneConfig()
                if (!cfg.filters || !cfg.filters[listKey]) return
                cfg.filters[listKey] = cfg.filters[listKey].filter(t => t !== token)
                Core.updateConfig(cfg)
            }

            FormCard.FormHeader {
                title: I18n.strings.settingsFilters
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.hideBots
                    description: I18n.strings.hideBotsDesc
                    icon.name: "im-user"
                    checked: Core.config.filters ? Boolean(Core.config.filters.hideBots) : false
                    onToggled: configView.updateSectionField("filters", "hideBots", checked)
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.maximumWidth: configView.cardMaxWidth
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: Kirigami.Units.largeSpacing
                visible: filtersPage.tokenError.length > 0
                type: Kirigami.MessageType.Error
                text: filtersPage.tokenError
            }

            FormCard.FormHeader {
                title: I18n.strings.includeTokens
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormTextFieldDelegate {
                    id: includeTokenField
                    label: I18n.strings.includeTokens
                    placeholderText: I18n.strings.addTokenPlaceholder
                    onAccepted: {
                        if (filtersPage.addToken("includeSearchTokens", text)) {
                            text = ""
                        }
                    }
                    trailing: QQC2.Button {
                        text: I18n.strings.addToken
                        icon.name: "list-add"
                        enabled: includeTokenField.text.trim().length > 0
                        onClicked: {
                            if (filtersPage.addToken("includeSearchTokens", includeTokenField.text)) {
                                includeTokenField.text = ""
                            }
                        }
                    }
                }

                FormCard.AbstractFormDelegate {
                    visible: Boolean(Core.config.filters
                        && Core.config.filters.includeSearchTokens
                        && Core.config.filters.includeSearchTokens.length > 0)
                    background: null
                    topPadding: 0
                    contentItem: Flow {
                        spacing: Kirigami.Units.smallSpacing

                        Repeater {
                            model: (Core.config.filters && Core.config.filters.includeSearchTokens) || []

                            delegate: Kirigami.Chip {
                                required property string modelData
                                text: modelData
                                checkable: false
                                closable: true
                                onRemoved: filtersPage.removeToken("includeSearchTokens", modelData)
                            }
                        }
                    }
                }
            }

            FormCard.FormHeader {
                title: I18n.strings.excludeTokens
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormTextFieldDelegate {
                    id: excludeTokenField
                    label: I18n.strings.excludeTokens
                    placeholderText: I18n.strings.addTokenPlaceholder
                    onAccepted: {
                        if (filtersPage.addToken("excludeSearchTokens", text)) {
                            text = ""
                        }
                    }
                    trailing: QQC2.Button {
                        text: I18n.strings.addToken
                        icon.name: "list-add"
                        enabled: excludeTokenField.text.trim().length > 0
                        onClicked: {
                            if (filtersPage.addToken("excludeSearchTokens", excludeTokenField.text)) {
                                excludeTokenField.text = ""
                            }
                        }
                    }
                }

                FormCard.AbstractFormDelegate {
                    visible: Boolean(Core.config.filters
                        && Core.config.filters.excludeSearchTokens
                        && Core.config.filters.excludeSearchTokens.length > 0)
                    background: null
                    topPadding: 0
                    contentItem: Flow {
                        spacing: Kirigami.Units.smallSpacing

                        Repeater {
                            model: (Core.config.filters && Core.config.filters.excludeSearchTokens) || []

                            delegate: Kirigami.Chip {
                                required property string modelData
                                text: modelData
                                checkable: false
                                closable: true
                                onRemoved: filtersPage.removeToken("excludeSearchTokens", modelData)
                            }
                        }
                    }
                }
            }
        }
    }

    // ---- 4. Accounts Module ----
    readonly property Component accountsPageComp: Component {
        FormCard.FormCardPage {
            title: I18n.strings.settingsAccounts

            FormCard.FormHeader {
                title: I18n.strings.accounts
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormButtonDelegate {
                    text: I18n.strings.addAccountEllipsis
                    icon.name: "list-add"
                    onClicked: configView.addAccountRequested()
                }
            }

            Repeater {
                model: Core.accounts

                delegate: ColumnLayout {
                    required property var model
                    Layout.fillWidth: true
                    spacing: 0

                    FormCard.FormHeader {
                        title: (model.login || model.platform) + " · " + model.platform
                        maximumWidth: configView.cardMaxWidth
                    }

                    FormCard.FormCard {
                        maximumWidth: configView.cardMaxWidth

                        FormCard.FormTextDelegate {
                            text: model.login || model.platform
                            description: model.hostname + " · " + model.method
                            leading: Components.Avatar {
                                name: model.displayName || model.login || model.platform
                                source: model.avatarUrl || ""
                                implicitWidth: Kirigami.Units.iconSizes.medium
                                implicitHeight: Kirigami.Units.iconSizes.medium
                            }
                            trailing: Ui.StatusChip {
                                visible: Boolean(model.isPrimary || model.hasError || model.ssoRequired)
                                text: model.ssoRequired ? "SSO Required" : (model.hasError ? "Error" : "Primary")
                                tone: (model.hasError || model.ssoRequired) ? "negative" : "accent"
                                subtle: true
                            }
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormSwitchDelegate {
                            text: "Include in Unread Badge"
                            icon.name: "mail-unread-symbolic"
                            checked: Boolean(model.includeInBadge)
                            onToggled: Core.setAccountDeliveryPolicy(
                                model.id,
                                checked,
                                Boolean(model.notifyOs),
                                model.minNotifyUrgency || ""
                            )
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormSwitchDelegate {
                            text: "Deliver Plasma Desktop Notifications"
                            icon.name: "notifications-symbolic"
                            checked: Boolean(model.notifyOs)
                            onToggled: Core.setAccountDeliveryPolicy(
                                model.id,
                                Boolean(model.includeInBadge),
                                checked,
                                model.minNotifyUrgency || ""
                            )
                        }

                        FormCard.FormDelegateSeparator {
                            visible: Boolean(model.scopeApplicable) && (!model.scopeHasRequired || !model.scopeHasRecommended)
                        }

                        FormCard.FormTextDelegate {
                            visible: Boolean(model.scopeApplicable) && (!model.scopeHasRequired || !model.scopeHasRecommended)
                            text: "OAuth Scope Health"
                            description: "Missing scopes: " + (model.scopeMissingRequired || []).concat(model.scopeMissingRecommended || []).join(", ")
                                + (model.scopeExternallyManagedCli ? " (run: gh auth refresh -s notifications)" : "")
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormButtonDelegate {
                            visible: !model.isPrimary
                            text: "Set as Primary Account"
                            icon.name: "favorite"
                            onClicked: Core.setPrimaryAccount(model.id)
                        }

                        FormCard.FormButtonDelegate {
                            text: "Open Web Notifications"
                            icon.name: "external-link-symbolic"
                            onClicked: {
                                const urls = Core.accountWebUrls(model.id)
                                if (urls && urls.notifications) {
                                    Core.openExternalUrl(urls.notifications)
                                }
                            }
                        }

                        FormCard.FormButtonDelegate {
                            text: "Refresh Account Metadata"
                            icon.name: "view-refresh-symbolic"
                            onClicked: Core.refreshAccountMetadata(model.id)
                        }

                        FormCard.FormButtonDelegate {
                            text: I18n.strings.remove
                            icon.name: "edit-delete"
                            onClicked: Core.removeAccount(model.id)
                        }
                    }
                }
            }
        }
    }

    // ---- 5. Data & Storage (Advanced) Module ----
    readonly property Component advancedPageComp: Component {
        FormCard.FormCardPage {
            id: advPage
            title: I18n.strings.settingsAdvanced

            property string checkResultText: ""
            property bool checkResultValid: true

            FormCard.FormHeader {
                title: I18n.strings.configFile
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.AbstractFormDelegate {
                    background: null
                    contentItem: ColumnLayout {
                        spacing: 2

                        QQC2.Label {
                            text: I18n.strings.configPathLabel
                            color: Kirigami.Theme.textColor
                        }

                        Kirigami.SelectableLabel {
                            Layout.fillWidth: true
                            text: Core.configPath || "(in-memory session)"
                            font.family: Kirigami.Theme.fixedWidthFont.family
                            font.pointSize: Kirigami.Theme.smallFont.pointSize
                            color: Kirigami.Theme.disabledTextColor
                            wrapMode: Text.WrapAnywhere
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
                            ? "Configuration is valid and up to date."
                            : (st.error || "Configuration check failed.")
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormTextFieldDelegate {
                    id: gitifyPathField
                    label: I18n.strings.importGitify
                    placeholderText: "/path/to/gitify/config.json"
                    trailing: QQC2.Button {
                        text: "Import"
                        icon.name: "document-import"
                        enabled: gitifyPathField.text.trim().length > 0
                        onClicked: Core.importGitifyConfig(gitifyPathField.text.trim())
                    }
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.maximumWidth: configView.cardMaxWidth
                Layout.alignment: Qt.AlignHCenter
                Layout.topMargin: Kirigami.Units.largeSpacing
                visible: advPage.checkResultText.length > 0
                type: advPage.checkResultValid ? Kirigami.MessageType.Positive : Kirigami.MessageType.Error
                text: advPage.checkResultText
            }

            FormCard.FormHeader {
                title: I18n.strings.dangerZone
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

                FormCard.FormButtonDelegate {
                    text: I18n.strings.resetSettings
                    description: "Reset preferences to defaults while keeping accounts and filters."
                    icon.name: "edit-undo"
                    onClicked: Core.resetSettings()
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.resetConfigFile
                    description: "Rewrite config.json with clean default settings."
                    icon.name: "document-revert"
                    onClicked: Core.resetConfigFile()
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.fullReset
                    description: "Remove all enrolled accounts, tokens, local cache, and settings."
                    icon.name: "edit-delete"
                    onClicked: fullResetDialog.open()
                }
            }

            Kirigami.PromptDialog {
                id: fullResetDialog
                title: I18n.strings.fullResetTitle
                subtitle: I18n.strings.fullResetBody
                standardButtons: Kirigami.Dialog.Cancel
                customFooterActions: [
                    Kirigami.Action {
                        text: I18n.strings.fullReset
                        icon.name: "edit-delete"
                        onTriggered: {
                            Core.fullReset()
                            fullResetDialog.close()
                        }
                    }
                ]
            }
        }
    }
}

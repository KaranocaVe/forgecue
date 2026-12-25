import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
import org.kde.kirigamiaddons.formcard as FormCard
import org.kde.kirigamiaddons.settings as Settings

Settings.ConfigurationView {
    id: configView

    signal addAccountRequested()

    title: I18n.strings.settings

    function cloneConfig() {
        return JSON.parse(JSON.stringify(Core.config))
    }

    function updateSectionField(sectionName, fieldName, value) {
        let cfg = cloneConfig()
        if (!cfg[sectionName]) cfg[sectionName] = {}
        cfg[sectionName][fieldName] = value
        Core.updateConfig(cfg)
    }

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
            icon.name: "notifications"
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
            icon.name: "applications-system"
            page: () => advancedPageComp
        },
        Settings.ConfigurationModule {
            moduleId: "about"
            text: "About ForgeCue"
            icon.name: "help-about"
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
            }

            FormCard.FormCard {
                FormCard.FormComboBoxDelegate {
                    text: I18n.strings.theme
                    model: [I18n.strings.themeSystem, I18n.strings.themeLight, I18n.strings.themeDark]
                    currentIndex: {
                        const t = (Core.config.ui && Core.config.ui.theme) ? Core.config.ui.theme : "SYSTEM"
                        if (t.indexOf("LIGHT") === 0) return 1
                        if (t.indexOf("DARK") === 0) return 2
                        return 0
                    }
                    onActivated: (idx) => {
                        const themes = ["SYSTEM", "LIGHT", "DARK"]
                        const chosen = themes[idx] || "SYSTEM"
                        configView.updateSectionField("ui", "theme", chosen)
                        ThemeCtrl.applyTheme(chosen)
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormComboBoxDelegate {
                    text: I18n.strings.language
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
            }

            FormCard.FormCard {
                FormCard.FormSpinBoxDelegate {
                    label: I18n.strings.fetchInterval
                    from: 1
                    to: 60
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
                    checked: Core.config.settings ? Boolean(Core.config.settings.detailedNotifications) : true
                    onToggled: configView.updateSectionField("settings", "detailedNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.participatingOnly
                    checked: Core.config.settings ? Boolean(Core.config.settings.participating) : false
                    onToggled: configView.updateSectionField("settings", "participating", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.fetchRead
                    checked: Core.config.settings ? Boolean(Core.config.settings.fetchReadNotifications) : false
                    onToggled: configView.updateSectionField("settings", "fetchReadNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.markDoneOnOpen
                    checked: Core.config.settings ? Boolean(Core.config.settings.markAsDoneOnOpen) : false
                    onToggled: configView.updateSectionField("settings", "markAsDoneOnOpen", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.delayState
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
            }

            FormCard.FormCard {
                FormCard.FormSwitchDelegate {
                    text: I18n.strings.showOsNotifications
                    description: "Deliver native Plasma desktop notifications via KNotification with Open and Mark Read actions."
                    checked: Core.config.platform ? Boolean(Core.config.platform.showNotifications) : true
                    onToggled: configView.updateSectionField("platform", "showNotifications", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.playSound
                    checked: Core.config.platform ? Boolean(Core.config.platform.playSound) : true
                    onToggled: configView.updateSectionField("platform", "playSound", checked)
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormSwitchDelegate {
                    text: I18n.strings.showTrayCount
                    description: "Keep the Plasma StatusNotifierItem active when unread notifications exist."
                    checked: Core.config.platform ? Boolean(Core.config.platform.useUnreadActiveIcon) : true
                    onToggled: configView.updateSectionField("platform", "useUnreadActiveIcon", checked)
                }
            }
        }
    }

    // ---- 3. Filters Module (with core search token validation) ----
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
            }

            FormCard.FormCard {
                FormCard.FormSwitchDelegate {
                    text: I18n.strings.hideBots
                    description: "Exclude bot-authored threads while preserving system alerts and push relays."
                    checked: Core.config.filters ? Boolean(Core.config.filters.hideBots) : false
                    onToggled: configView.updateSectionField("filters", "hideBots", checked)
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: filtersPage.tokenError.length > 0
                type: Kirigami.MessageType.Error
                text: filtersPage.tokenError
            }

            FormCard.FormHeader {
                title: I18n.strings.includeTokens
            }

            FormCard.FormCard {
                FormCard.FormTextFieldDelegate {
                    id: includeTokenField
                    label: I18n.strings.includeTokens
                    placeholderText: I18n.strings.addTokenPlaceholder
                    onAccepted: {
                        if (filtersPage.addToken("includeSearchTokens", text)) {
                            text = ""
                        }
                    }
                }

                FormCard.FormButtonDelegate {
                    text: I18n.strings.addToken
                    icon.name: "list-add"
                    onClicked: {
                        if (filtersPage.addToken("includeSearchTokens", includeTokenField.text)) {
                            includeTokenField.text = ""
                        }
                    }
                }

                Repeater {
                    model: (Core.config.filters && Core.config.filters.includeSearchTokens) || []

                    delegate: FormCard.FormButtonDelegate {
                        required property string modelData
                        text: modelData
                        icon.name: "edit-delete"
                        onClicked: filtersPage.removeToken("includeSearchTokens", modelData)
                    }
                }
            }

            FormCard.FormHeader {
                title: I18n.strings.excludeTokens
            }

            FormCard.FormCard {
                FormCard.FormTextFieldDelegate {
                    id: excludeTokenField
                    label: I18n.strings.excludeTokens
                    placeholderText: I18n.strings.addTokenPlaceholder
                    onAccepted: {
                        if (filtersPage.addToken("excludeSearchTokens", text)) {
                            text = ""
                        }
                    }
                }

                FormCard.FormButtonDelegate {
                    text: I18n.strings.addToken
                    icon.name: "list-add"
                    onClicked: {
                        if (filtersPage.addToken("excludeSearchTokens", excludeTokenField.text)) {
                            excludeTokenField.text = ""
                        }
                    }
                }

                Repeater {
                    model: (Core.config.filters && Core.config.filters.excludeSearchTokens) || []

                    delegate: FormCard.FormButtonDelegate {
                        required property string modelData
                        text: modelData
                        icon.name: "edit-delete"
                        onClicked: filtersPage.removeToken("excludeSearchTokens", modelData)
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
            }

            FormCard.FormCard {
                FormCard.FormButtonDelegate {
                    text: I18n.strings.addAccount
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
                        title: (model.login || model.platform) + " (" + model.platform + ")"
                    }

                    FormCard.FormCard {
                        FormCard.FormTextDelegate {
                            text: "Connection"
                            description: model.hostname + " · " + model.method + (model.isPrimary ? " · Primary" : "")
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormSwitchDelegate {
                            text: "Include in Unread Badge"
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
                            icon.name: "internet-web-browser"
                            onClicked: {
                                const urls = Core.accountWebUrls(model.id)
                                if (urls && urls.notifications) {
                                    Core.openExternalUrl(urls.notifications)
                                }
                            }
                        }

                        FormCard.FormButtonDelegate {
                            text: "Refresh Account Metadata"
                            icon.name: "view-refresh"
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

    // ---- 5. Advanced Module ----
    readonly property Component advancedPageComp: Component {
        FormCard.FormCardPage {
            id: advPage
            title: I18n.strings.settingsAdvanced

            property string checkResultText: ""
            property bool checkResultValid: true

            FormCard.FormHeader {
                title: I18n.strings.configFile
            }

            FormCard.FormCard {
                FormCard.FormTextDelegate {
                    text: I18n.strings.configPathLabel
                    description: Core.configPath || "(in-memory session)"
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
                }

                FormCard.FormButtonDelegate {
                    text: I18n.strings.importGitify
                    icon.name: "document-import"
                    enabled: gitifyPathField.text.trim().length > 0
                    onClicked: Core.importGitifyConfig(gitifyPathField.text.trim())
                }
            }

            Kirigami.InlineMessage {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.largeSpacing
                visible: advPage.checkResultText.length > 0
                type: advPage.checkResultValid ? Kirigami.MessageType.Positive : Kirigami.MessageType.Error
                text: advPage.checkResultText
            }

            FormCard.FormHeader {
                title: I18n.strings.dangerZone
            }

            FormCard.FormCard {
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

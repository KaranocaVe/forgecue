import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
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
            text: I18n.strings.aboutForgeCue
            icon.name: "help-about-symbolic"
            category: I18n.strings.aboutCategory
            page: () => Qt.createComponent("org.kde.kirigamiaddons.formcard", "AboutPage")
        }
    ]

    // ---- 1. General Module (Authentic Plasma 6 System Settings Visual Theme Picker + Breeze Segmented Switch) ----
    readonly property Component generalPageComp: Component {
        FormCard.FormCardPage {
            title: I18n.strings.settingsGeneral

            FormCard.FormHeader {
                title: I18n.strings.appearance
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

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
                            currentTheme: (Core.config.ui && Core.config.ui.theme) ? Core.config.ui.theme : "SYSTEM"
                            labelSystem: I18n.strings.themeSystem
                            labelLight: I18n.strings.themeLight
                            labelDark: I18n.strings.themeDark
                            onThemeSelected: (themeId) => {
                                configView.updateSectionField("ui", "theme", themeId)
                                ThemeCtrl.applyTheme(themeId)
                            }
                        }
                    }
                }

                FormCard.FormDelegateSeparator {}

                // Inbox Density: Enclosed BreezeSegmentedControl (Zero floating empty whitespace!)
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
                                    font: Kirigami.Theme.smallFont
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

                FormCard.FormComboBoxDelegate {
                    text: I18n.strings.language
                    description: I18n.strings.languageDesc
                    icon.name: "languages"
                    model: [I18n.strings.systemDefault, "English (en)", "简体中文 (zh-Hans)"]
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
                    id: fetchIntervalSpin
                    property bool syncing: true

                    function syncFromConfig() {
                        syncing = true
                        const mins = Math.max(
                            1,
                            Math.min(60, Math.round(((Core.config.settings && Core.config.settings.fetchIntervalMs) || 60000) / 60000))
                        )
                        if (value !== mins) {
                            value = mins
                        }
                        syncing = false
                    }

                    label: I18n.strings.fetchInterval
                    from: 1
                    to: 60
                    textFromValue: (v) => v + " " + I18n.strings.minutesShort
                    Component.onCompleted: syncFromConfig()

                    Connections {
                        target: Core
                        function onConfigChanged() {
                            fetchIntervalSpin.syncFromConfig()
                        }
                    }

                    onValueChanged: {
                        if (syncing) return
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

    // ---- 3. Filters Module ----
    readonly property Component filtersPageComp: Component {
        FormCard.FormCardPage {
            id: filtersPage
            title: I18n.strings.settingsFilters

            property string tokenError: ""

            function addToken(listKey, rawInput) {
                const res = Core.validateSearchToken(rawInput)
                if (!res.ok) {
                    tokenError = res.error || I18n.strings.invalidSearchToken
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

    // ---- 4. Accounts Module (ProviderIcon Plates + Crisp Icon/Text Status) ----
    readonly property Component accountsPageComp: Component {
        FormCard.FormCardPage {
            id: accountsPage
            title: I18n.strings.settingsAccounts

            property string pendingRemoveAccountId: ""
            property string pendingRemoveAccountLabel: ""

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
                        title: (model.login || model.platform) + " · " + model.platform
                        maximumWidth: configView.cardMaxWidth
                    }

                    FormCard.FormCard {
                        maximumWidth: configView.cardMaxWidth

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
                                        color: Kirigami.Theme.textColor
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: model.login || model.platform
                                        textFormat: Text.PlainText
                                        elide: Text.ElideRight
                                        color: Kirigami.Theme.textColor
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        text: model.hostname + " · " + model.method
                                        textFormat: Text.PlainText
                                        font: Kirigami.Theme.smallFont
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
                                            ? Kirigami.Theme.negativeTextColor
                                            : Kirigami.Theme.linkColor
                                    }

                                    QQC2.Label {
                                        text: model.ssoRequired
                                            ? I18n.strings.accountSsoRequired
                                            : (model.hasError ? I18n.strings.accountError : I18n.strings.primaryAccount)
                                        textFormat: Text.PlainText
                                        font: Kirigami.Theme.smallFont
                                        color: (model.hasError || model.ssoRequired)
                                            ? Kirigami.Theme.negativeTextColor
                                            : Kirigami.Theme.linkColor
                                    }
                                }
                            }
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormSwitchDelegate {
                            text: I18n.strings.includeInBadge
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
                            text: I18n.strings.deliverDesktopNotifications
                            icon.name: "notifications-symbolic"
                            checked: Boolean(model.notifyOs)
                            onToggled: Core.setAccountDeliveryPolicy(
                                model.id,
                                Boolean(model.includeInBadge),
                                checked,
                                model.minNotifyUrgency || ""
                            )
                        }

                        FormCard.FormDelegateSeparator {}

                        FormCard.FormComboBoxDelegate {
                            readonly property var urgencyValues: ["", "low", "normal", "high", "urgent"]
                            text: I18n.strings.minNotifyUrgency
                            description: I18n.strings.minNotifyUrgencyDesc
                            icon.name: "security-medium"
                            enabled: Boolean(model.notifyOs)
                            model: [
                                I18n.strings.urgencyAll,
                                I18n.strings.urgencyLow,
                                I18n.strings.urgencyNormal,
                                I18n.strings.urgencyHigh,
                                I18n.strings.urgencyUrgent
                            ]
                            currentIndex: {
                                const cur = (model.minNotifyUrgency || "").toLowerCase()
                                const idx = urgencyValues.indexOf(cur)
                                return idx >= 0 ? idx : 0
                            }
                            onActivated: (idx) => {
                                const chosen = urgencyValues[idx] || ""
                                Core.setAccountDeliveryPolicy(
                                    model.id,
                                    Boolean(model.includeInBadge),
                                    Boolean(model.notifyOs),
                                    chosen
                                )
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
                            contentItem: ColumnLayout {
                                spacing: 2

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: I18n.strings.oauthScopeHealth
                                    textFormat: Text.PlainText
                                    color: Kirigami.Theme.textColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    textFormat: Text.PlainText
                                    font: Kirigami.Theme.smallFont
                                    color: Kirigami.Theme.disabledTextColor
                                    wrapMode: Text.Wrap
                                    text: {
                                        let desc = I18n.strings.missingScopesPrefix + " " + missingScopes.join(", ")
                                        if (model.scopeExternallyManagedCli) {
                                            const hostArg = (model.hostname && model.hostname !== "github.com")
                                                ? (" -h " + model.hostname)
                                                : ""
                                            const cmd = "gh auth refresh" + hostArg + " -s " + missingScopes.join(",")
                                            desc += " (" + I18n.strings.runCliRefreshHint.replace("%1", cmd) + ")"
                                        }
                                        return desc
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

                        FormCard.FormButtonDelegate {
                            text: I18n.strings.openWebNotifications
                            icon.name: "external-link-symbolic"
                            onClicked: {
                                const urls = Core.accountWebUrls(model.id)
                                if (urls && urls.notifications) {
                                    Core.openExternalUrl(urls.notifications)
                                }
                            }
                        }

                        FormCard.FormButtonDelegate {
                            text: I18n.strings.refreshAccountMetadata
                            icon.name: "view-refresh-symbolic"
                            onClicked: Core.refreshAccountMetadata(model.id)
                        }

                        FormCard.FormButtonDelegate {
                            text: I18n.strings.remove
                            icon.name: "edit-delete"
                            onClicked: {
                                accountsPage.pendingRemoveAccountId = model.id
                                accountsPage.pendingRemoveAccountLabel = (model.login || model.platform)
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
                standardButtons: Kirigami.Dialog.Cancel
                mainItem: QQC2.Label {
                    text: accountsPage.pendingRemoveAccountLabel.length > 0
                        ? accountsPage.pendingRemoveAccountLabel + "\n\n" + I18n.strings.removeAccountConfirmBody
                        : I18n.strings.removeAccountConfirmBody
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
                customFooterActions: [
                    Kirigami.Action {
                        text: I18n.strings.remove
                        icon.name: "edit-delete"
                        onTriggered: {
                            Core.removeAccount(accountsPage.pendingRemoveAccountId)
                            removeAccountDialog.close()
                        }
                    }
                ]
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

                        QQC2.Label {
                            id: cfgSmallProbe
                            visible: false
                            font: Kirigami.Theme.smallFont
                        }

                        Kirigami.SelectableLabel {
                            Layout.fillWidth: true
                            text: Core.configPath || I18n.strings.inMemorySession
                            textFormat: Text.PlainText
                            font.family: Kirigami.Theme.fixedWidthFont.family
                            font.pointSize: cfgSmallProbe.font.pointSize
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
                            ? I18n.strings.configValidMessage
                            : (st.error || I18n.strings.configCheckFailed)
                    }
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormTextFieldDelegate {
                    id: gitifyPathField
                    label: I18n.strings.importGitify
                    placeholderText: "/path/to/gitify/config.json"
                    trailing: QQC2.Button {
                        text: I18n.strings.importAction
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
                    description: I18n.strings.resetSettingsDesc
                    icon.name: "edit-undo"
                    onClicked: Core.resetSettings()
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.resetConfigFile
                    description: I18n.strings.resetConfigFileDesc
                    icon.name: "document-revert"
                    onClicked: Core.resetConfigFile()
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.fullReset
                    description: I18n.strings.fullResetDesc
                    icon.name: "edit-delete"
                    onClicked: fullResetDialog.open()
                }
            }

            Kirigami.PromptDialog {
                id: fullResetDialog
                title: I18n.strings.fullResetTitle
                standardButtons: Kirigami.Dialog.Cancel
                mainItem: QQC2.Label {
                    text: I18n.strings.fullResetBody
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                }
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

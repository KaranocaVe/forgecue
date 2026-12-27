import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import QtQuick.Dialogs as Dialogs
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard
import org.kde.kirigamiaddons.settings as Settings
import "components" as Ui

Settings.ConfigurationView {
    id: configView

    signal addAccountRequested()

    // Balanced Plasma 6 System Settings FormCard width (612px inside 646px right pane)
    readonly property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    readonly property color negativeFg: ThemeCtrl.isDark
        ? Qt.lighter(Kirigami.Theme.negativeTextColor, 1.24)
        : Kirigami.Theme.negativeTextColor

    property var activeWindow: null

    title: I18n.strings.settings

    function findDrawerListView(item) {
        if (!item) return null
        if (item.model !== undefined
            && item.currentIndex !== undefined
            && item.count !== undefined
            && item.filterText !== undefined) {
            return item
        }
        const kids = item.children || []
        for (let i = 0; i < kids.length; ++i) {
            const found = findDrawerListView(kids[i])
            if (found) return found
        }
        if (item.contentItem && item.contentItem !== item) {
            return findDrawerListView(item.contentItem)
        }
        return null
    }

    function openSized(defaultModule) {
        const targetMod = defaultModule || "general"
        if (activeWindow) {
            activeWindow.title = configView.title
            const mod = activeWindow.getModuleByName ? activeWindow.getModuleByName(targetMod) : null
            if (mod && activeWindow.pageForModule && activeWindow.pageStack) {
                const pg = activeWindow.pageForModule(mod)
                if (pg && activeWindow.pageStack.currentItem !== pg) {
                    activeWindow.pageStack.replace(pg)
                }
                const lv = findDrawerListView(activeWindow.globalDrawer)
                if (lv) {
                    for (let i = 0; i < configView.modules.length; ++i) {
                        if (configView.modules[i].moduleId === targetMod) {
                            lv.currentIndex = i
                            break
                        }
                    }
                }
            }
            activeWindow.show()
            activeWindow.raise()
            activeWindow.requestActivate()
            Qt.callLater(function() {
                if (activeWindow && activeWindow.contentItem) {
                    activeWindow.contentItem.forceActiveFocus()
                }
            })
            return
        }

        if (Kirigami.Settings.isMobile) {
            configView.open(targetMod)
            return
        }

        const component = Qt.createComponent("org.kde.kirigamiaddons.settings.private", "ConfigWindow")
        if (component.status === Component.Ready) {
            const win = component.createObject(null, {
                defaultModule: targetMod,
                modules: configView.modules,
                width: 880,
                height: 620,
                minimumWidth: 720,
                minimumHeight: 520,
                title: configView.title
            })
            if (win) {
                activeWindow = win
                win.closing.connect(function() {
                    if (activeWindow === win) {
                        activeWindow = null
                    }
                    win.destroy()
                })
                win.Component.destruction.connect(function() {
                    if (activeWindow === win) {
                        activeWindow = null
                    }
                })
                win.show()
                win.raise()
                win.requestActivate()
                Qt.callLater(function() {
                    if (activeWindow === win && win.contentItem) {
                        win.contentItem.forceActiveFocus()
                    }
                })
                return
            }
        }
        configView.open(targetMod)
    }

    function closeSettings() {
        if (activeWindow) {
            const win = activeWindow
            activeWindow = null
            win.close()
        }
    }

    readonly property Connections _i18nConn: Connections {
        target: I18n
        function onLanguageChanged() {
            if (configView.activeWindow) {
                configView.activeWindow.title = configView.title
            }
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
            page: () => aboutPageComp
        }
    ]

    readonly property Component aboutPageComp: Component {
        FormCard.AboutPage {
            aboutData: AppAbout.aboutData
        }
    }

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
                            currentTheme: ThemeCtrl.currentTheme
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
                                let cfg = configView.cloneConfig()
                                if (!cfg.ui) cfg.ui = {}
                                if (idx > 0 && idx <= supportedList.length) {
                                    const code = supportedList[idx - 1].code
                                    cfg.ui.language = code
                                    Core.updateConfig(cfg)
                                    I18n.language = code
                                } else {
                                    delete cfg.ui.language
                                    Core.updateConfig(cfg)
                                    I18n.language = "system"
                                }
                            }
                        }
                    }
                }
            }

            FormCard.FormHeader {
                title: I18n.strings.syncBehavior
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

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
                                    configView.updateSectionField("settings", "fetchIntervalMs", targetMs)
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
                    icon.name: "globe"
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
                    enabled: Core.config.platform ? Boolean(Core.config.platform.showNotifications) : true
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

                FormCard.AbstractFormDelegate {
                    background: null
                    topPadding: Kirigami.Units.largeSpacing
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: ColumnLayout {
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: I18n.strings.addFilterTokenLabel
                            color: Kirigami.Theme.disabledTextColor
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            QQC2.TextField {
                                id: includeTokenField
                                Layout.fillWidth: true
                                placeholderText: I18n.strings.addTokenPlaceholder
                                onAccepted: {
                                    if (filtersPage.addToken("includeSearchTokens", text)) {
                                        text = ""
                                    }
                                }
                            }

                            QQC2.Button {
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

                FormCard.AbstractFormDelegate {
                    background: null
                    topPadding: Kirigami.Units.largeSpacing
                    bottomPadding: Kirigami.Units.largeSpacing
                    contentItem: ColumnLayout {
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.Label {
                            Layout.fillWidth: true
                            text: I18n.strings.addFilterTokenLabel
                            color: Kirigami.Theme.disabledTextColor
                        }

                        RowLayout {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            QQC2.TextField {
                                id: excludeTokenField
                                Layout.fillWidth: true
                                placeholderText: I18n.strings.addTokenPlaceholder
                                onAccepted: {
                                    if (filtersPage.addToken("excludeSearchTokens", text)) {
                                        text = ""
                                    }
                                }
                            }

                            QQC2.Button {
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
                    id: accountDelegate
                    required property var model
                    readonly property string localizedPlatform: I18n.localizePlatform(model.platform || "", I18n.language)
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
                        title: model.login ? (model.login + " · " + localizedPlatform) : localizedPlatform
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
                                        text: model.login || localizedPlatform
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
                                            ? configView.negativeFg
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
                                            ? configView.negativeFg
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
                                    readonly property var urgencyValues: ["", "normal", "high", "urgent"]
                                    Layout.preferredWidth: 200
                                    model: [
                                        I18n.strings.urgencyAll,
                                        I18n.strings.urgencyNormal,
                                        I18n.strings.urgencyHigh,
                                        I18n.strings.urgencyUrgent
                                    ]
                                    currentIndex: {
                                        const cur = (accountDelegate.model.minNotifyUrgency || "").toLowerCase()
                                        if (cur === "" || cur === "low") return 0
                                        const idx = urgencyValues.indexOf(cur)
                                        return idx >= 0 ? idx : 0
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
                            icon.color: configView.negativeFg
                            Kirigami.Theme.inherit: false
                            Kirigami.Theme.textColor: configView.negativeFg
                            onClicked: {
                                accountsPage.pendingRemoveAccountId = model.id
                                accountsPage.pendingRemoveAccountLabel = (model.login || localizedPlatform)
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
                    wrapMode: Text.Wrap
                }
                footerTrailingComponent: QQC2.Button {
                    text: I18n.strings.remove
                    icon.name: "edit-delete"
                    icon.color: configView.negativeFg
                    Kirigami.Theme.inherit: false
                    Kirigami.Theme.textColor: configView.negativeFg
                    onClicked: {
                        Core.removeAccount(accountsPage.pendingRemoveAccountId)
                        removeAccountDialog.close()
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
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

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
                                configView.updateSectionField("platform", "automaticUpdates", policyValues[idx] || "default")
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
                    onToggled: configView.updateSectionField("platform", "showUpdateNotifications", checked)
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
                maximumWidth: configView.cardMaxWidth
            }

            FormCard.FormCard {
                maximumWidth: configView.cardMaxWidth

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
                    onClicked: resetConfigDialog.open()
                }

                FormCard.FormDelegateSeparator {}

                FormCard.FormButtonDelegate {
                    text: I18n.strings.fullReset
                    description: I18n.strings.fullResetDesc
                    icon.name: "edit-delete"
                    icon.color: configView.negativeFg
                    Kirigami.Theme.inherit: false
                    Kirigami.Theme.textColor: configView.negativeFg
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
                    icon.color: configView.negativeFg
                    Kirigami.Theme.inherit: false
                    Kirigami.Theme.textColor: configView.negativeFg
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
                    icon.color: configView.negativeFg
                    Kirigami.Theme.inherit: false
                    Kirigami.Theme.textColor: configView.negativeFg
                    onClicked: {
                        Core.fullReset()
                        fullResetDialog.close()
                    }
                }
            }
        }
    }
}

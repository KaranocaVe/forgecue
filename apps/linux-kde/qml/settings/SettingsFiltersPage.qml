import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

FormCard.FormCardPage {
    id: filtersPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34
    property string tokenError: ""

    title: I18n.strings.settingsFilters

    onTokenErrorChanged: {
        if (tokenErrorBanner) {
            tokenErrorBanner.visible = tokenError.length > 0
        }
    }

    function syncFromConfig() {
        hideBotsSwitch.checked = Core.config.filters ? Boolean(Core.config.filters.hideBots) : false
    }

    Component.onCompleted: syncFromConfig()

    Connections {
        target: Core
        function onConfigChanged() {
            filtersPage.syncFromConfig()
        }
    }

    function addToken(listKey, rawInput) {
        if (Core.configReadOnly) return false
        const res = Core.parseFilterTokenList(rawInput)
        if (!res.ok || !res.tokens || res.tokens.length === 0) {
            tokenError = (res && res.error) || I18n.strings.invalidSearchToken
            return false
        }
        tokenError = ""
        const current = (Core.config.filters && Core.config.filters[listKey])
            ? Core.config.filters[listKey].slice()
            : []
        for (let i = 0; i < res.tokens.length; ++i) {
            const tok = res.tokens[i]
            if (current.indexOf(tok) === -1) {
                current.push(tok)
            }
        }
        Core.patchConfigFieldAsync("filters", listKey, current)
        return true
    }

    function removeToken(listKey, token) {
        if (!Core.config.filters || !Core.config.filters[listKey]) {
            return
        }
        const next = Core.config.filters[listKey].filter(t => t !== token)
        Core.patchConfigFieldAsync("filters", listKey, next)
    }

    FormCard.FormHeader {
        title: I18n.strings.settingsFilters
        maximumWidth: filtersPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: filtersPage.cardMaxWidth

        FormCard.FormSwitchDelegate {
            id: hideBotsSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.hideBots
            description: I18n.strings.hideBotsDesc
            icon.name: "im-user"
            onToggled: Core.patchConfigFieldAsync("filters", "hideBots", checked)
        }
    }

    Kirigami.InlineMessage {
        id: tokenErrorBanner
        Layout.fillWidth: true
        Layout.maximumWidth: filtersPage.cardMaxWidth
        Layout.alignment: Qt.AlignHCenter
        Layout.topMargin: Kirigami.Units.largeSpacing
        visible: false
        showCloseButton: true
        type: Kirigami.MessageType.Error
        text: filtersPage.tokenError
        onVisibleChanged: {
            if (!visible && filtersPage.tokenError.length > 0) {
                filtersPage.tokenError = ""
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.includeTokens
        maximumWidth: filtersPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: filtersPage.cardMaxWidth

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
                        enabled: !Core.configReadOnly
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
                        enabled: !Core.configReadOnly && includeTokenField.text.trim().length > 0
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
                        closable: !Core.configReadOnly
                        onRemoved: filtersPage.removeToken("includeSearchTokens", modelData)
                    }
                }
            }
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.excludeTokens
        maximumWidth: filtersPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: filtersPage.cardMaxWidth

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
                        enabled: !Core.configReadOnly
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
                        enabled: !Core.configReadOnly && excludeTokenField.text.trim().length > 0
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
                        closable: !Core.configReadOnly
                        onRemoved: filtersPage.removeToken("excludeSearchTokens", modelData)
                    }
                }
            }
        }
    }
}

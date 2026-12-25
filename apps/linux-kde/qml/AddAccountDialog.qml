import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import "components" as Ui

Kirigami.Dialog {
    id: dialog

    title: I18n.strings.addAccountTitle
    preferredWidth: Kirigami.Units.gridUnit * 48
    standardButtons: Kirigami.Dialog.Close

    property string selectedProviderId: "github"
    property var selectedProvider: Core.providers.findById(selectedProviderId)
    // "pat" | "public" | "device" | "ghcli"
    property string authMode: "pat"
    property string errorMessage: ""

    function selectProvider(providerId) {
        selectedProviderId = providerId
        selectedProvider = Core.providers.findById(providerId)
        errorMessage = ""
        Core.cancelGitHubDeviceFlow()

        if (selectedProvider) {
            hostField.text = selectedProvider.defaultHostname || ""
            tokenField.text = ""
            usernameField.text = ""
            if (selectedProvider.credentialRequirement === "optional") {
                authMode = "public"
            } else {
                authMode = "pat"
            }
        }
    }

    onOpened: {
        Core.providers.categoryFilter = ""
        Core.providers.searchFilter = ""
        errorMessage = ""
        selectProvider("github")
    }

    onClosed: {
        Core.cancelGitHubDeviceFlow()
    }

    Connections {
        target: Core

        function onAccountAdded() {
            if (dialog.visible) {
                dialog.close()
            }
        }

        function onAccountOperationError(msg) {
            if (dialog.visible) {
                dialog.errorMessage = msg
            }
        }
    }

    function providerIcon(category, id) {
        if (id === "sentry") return "dialog-warning-symbolic"
        if (id === "gotify" || id === "ntfy") return "notifications"
        if (id === "feed") return "application-rss+xml"
        if (id === "linear") return "view-pim-tasks"
        if (id === "discourse") return "dialog-messages"
        if (category === "code_review") return "vcs-diff"
        return "vcs-branch"
    }

    contentItem: Item {
        implicitWidth: Kirigami.Units.gridUnit * 48
        implicitHeight: Kirigami.Units.gridUnit * 35

        RowLayout {
            anchors.fill: parent
            spacing: 0

            // Left Pane: All 15 Categorized Sources
            ColumnLayout {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 21
                Layout.minimumWidth: Kirigami.Units.gridUnit * 19
                Layout.fillHeight: true
                spacing: Kirigami.Units.smallSpacing

            ColumnLayout {
                Layout.fillWidth: true
                Layout.margins: Kirigami.Units.smallSpacing + 2
                spacing: Kirigami.Units.smallSpacing

                Kirigami.SearchField {
                    id: providerSearch
                    Layout.fillWidth: true
                    placeholderText: I18n.strings.searchProviders
                    text: Core.providers.searchFilter
                    onTextChanged: Core.providers.searchFilter = text
                }

                Flow {
                    Layout.fillWidth: true
                    spacing: 4

                    Kirigami.Chip {
                        text: I18n.strings.allCategories + " (" + Core.providers.totalCount + ")"
                        checkable: true
                        closable: false
                        checked: Core.providers.categoryFilter.length === 0
                        onClicked: Core.providers.categoryFilter = ""
                    }

                    Repeater {
                        model: Core.providers.categories

                        delegate: Kirigami.Chip {
                            required property var modelData
                            text: modelData.label
                            checkable: true
                            closable: false
                            checked: Core.providers.categoryFilter === modelData.id
                            onClicked: {
                                Core.providers.categoryFilter = (Core.providers.categoryFilter === modelData.id) ? "" : modelData.id
                            }
                        }
                    }
                }
            }

            Kirigami.Separator { Layout.fillWidth: true }

            QQC2.ScrollView {
                Layout.fillWidth: true
                Layout.fillHeight: true

                ListView {
                    id: providerListView
                    model: Core.providers
                    clip: true
                    spacing: 1

                    section.property: "categoryDisplayName"
                    section.criteria: ViewSection.FullString
                    section.delegate: Kirigami.ListSectionHeader {
                        required property string section
                        width: providerListView.width
                        label: section
                    }

                    delegate: Delegates.RoundedItemDelegate {
                        required property var model
                        width: providerListView.width
                        highlighted: dialog.selectedProviderId === model.id
                        onClicked: dialog.selectProvider(model.id)

                        contentItem: RowLayout {
                            spacing: Kirigami.Units.smallSpacing + 2

                            Kirigami.Icon {
                                source: dialog.providerIcon(model.category, model.id)
                                implicitWidth: Kirigami.Units.iconSizes.small
                                implicitHeight: Kirigami.Units.iconSizes.small
                                isMask: true
                                color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: model.displayName
                                    elide: Text.ElideRight
                                    color: highlighted ? Kirigami.Theme.highlightedTextColor : Kirigami.Theme.textColor
                                }

                                QQC2.Label {
                                    Layout.fillWidth: true
                                    text: model.hostnamePlaceholder
                                    font: Kirigami.Theme.smallFont
                                    elide: Text.ElideRight
                                    color: highlighted
                                        ? Qt.alpha(Kirigami.Theme.highlightedTextColor, 0.85)
                                        : Kirigami.Theme.disabledTextColor
                                }
                            }
                        }
                    }
                }
            }
        }

        Kirigami.Separator {
            Layout.fillHeight: true
        }

        // Right Pane: Dynamic Auth Form for Selected Provider
        QQC2.ScrollView {
            Layout.fillWidth: true
            Layout.minimumWidth: Kirigami.Units.gridUnit * 24
            Layout.fillHeight: true
            contentWidth: availableWidth

            ColumnLayout {
                width: parent.width
                spacing: Kirigami.Units.largeSpacing

                ColumnLayout {
                    Layout.fillWidth: true
                    Layout.margins: Kirigami.Units.largeSpacing
                    spacing: Kirigami.Units.largeSpacing

                    // Provider Header + Capability Badges
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        RowLayout {
                            spacing: Kirigami.Units.smallSpacing + 2

                            Kirigami.Icon {
                                source: dialog.providerIcon(
                                    dialog.selectedProvider ? dialog.selectedProvider.category : "",
                                    dialog.selectedProviderId
                                )
                                implicitWidth: Kirigami.Units.iconSizes.medium
                                implicitHeight: Kirigami.Units.iconSizes.medium
                                isMask: true
                            }

                            ColumnLayout {
                                Layout.fillWidth: true
                                spacing: 0

                                Kirigami.Heading {
                                    text: dialog.selectedProvider ? dialog.selectedProvider.displayName : ""
                                    level: 3
                                }

                                QQC2.Label {
                                    text: dialog.selectedProvider ? dialog.selectedProvider.categoryDisplayName : ""
                                    font: Kirigami.Theme.smallFont
                                    color: Kirigami.Theme.disabledTextColor
                                }
                            }
                        }

                        Flow {
                            Layout.fillWidth: true
                            spacing: Kirigami.Units.smallSpacing

                            Ui.StatusChip {
                                text: dialog.selectedProvider && dialog.selectedProvider.readStateOwnership === "local_watermark"
                                    ? "Local Watermark"
                                    : "Server Read State"
                                tone: "neutral"
                            }

                            Ui.StatusChip {
                                visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsRemoteResolve)
                                text: "Remote Resolve"
                                tone: "positive"
                            }

                            Ui.StatusChip {
                                visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.doneSemantics === "delete_remote")
                                text: "Remote Delete Confirmation"
                                tone: "warning"
                            }
                        }
                    }

                    // Error Message
                    Kirigami.InlineMessage {
                        Layout.fillWidth: true
                        visible: dialog.errorMessage.length > 0
                        type: Kirigami.MessageType.Error
                        text: dialog.errorMessage
                    }

                    // Auth Method Selector Chips (adapts strictly to provider capabilities)
                    Flow {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing
                        visible: Boolean(dialog.selectedProvider && (
                            dialog.selectedProvider.credentialRequirement === "optional"
                            || dialog.selectedProvider.supportsDeviceFlow
                            || dialog.selectedProvider.supportsCliAuth
                        ))

                        Kirigami.Chip {
                            visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.credentialRequirement === "optional")
                            text: I18n.strings.authPublic
                            checkable: true
                            closable: false
                            checked: dialog.authMode === "public"
                            onClicked: dialog.authMode = "public"
                        }

                        Kirigami.Chip {
                            text: I18n.strings.authPat
                            checkable: true
                            closable: false
                            checked: dialog.authMode === "pat"
                            onClicked: dialog.authMode = "pat"
                        }

                        Kirigami.Chip {
                            visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsDeviceFlow)
                            text: I18n.strings.authDeviceFlow
                            checkable: true
                            closable: false
                            checked: dialog.authMode === "device"
                            onClicked: dialog.authMode = "device"
                        }

                        Kirigami.Chip {
                            visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsCliAuth)
                            text: I18n.strings.authGhCli
                            checkable: true
                            closable: false
                            checked: dialog.authMode === "ghcli"
                            onClicked: dialog.authMode = "ghcli"
                        }
                    }

                    // Main FormLayout
                    Kirigami.FormLayout {
                        Layout.fillWidth: true

                        QQC2.TextField {
                            id: hostField
                            Kirigami.FormData.label: I18n.strings.hostname + ":"
                            Layout.fillWidth: true
                            placeholderText: dialog.selectedProvider ? dialog.selectedProvider.hostnamePlaceholder : ""
                            enabled: !dialog.selectedProvider || Boolean(dialog.selectedProvider.hostnameEditable)
                        }

                        QQC2.TextField {
                            id: usernameField
                            visible: dialog.authMode === "pat" && Boolean(dialog.selectedProvider && (
                                dialog.selectedProvider.credentialRequirement === "basic_required"
                                || dialog.selectedProvider.credentialRequirement === "token_with_optional_username"
                                || dialog.selectedProvider.credentialRequirement === "optional"
                            ))
                            Kirigami.FormData.label: I18n.strings.username + ":"
                            Layout.fillWidth: true
                            placeholderText: dialog.selectedProvider && dialog.selectedProvider.credentialRequirement === "basic_required"
                                ? "Required username or email"
                                : "Optional (for Basic Auth / admin API)"
                        }

                        Kirigami.PasswordField {
                            id: tokenField
                            visible: dialog.authMode === "pat"
                            Kirigami.FormData.label: I18n.strings.token + ":"
                            Layout.fillWidth: true
                            placeholderText: "Paste personal access token or API key"
                        }

                        QQC2.TextField {
                            id: clientIdField
                            visible: dialog.authMode === "device"
                            Kirigami.FormData.label: I18n.strings.clientId + ":"
                            Layout.fillWidth: true
                            placeholderText: "GitHub OAuth App Client ID"
                        }

                        QQC2.CheckBox {
                            id: fullScopesCheck
                            visible: dialog.authMode === "device"
                            text: I18n.strings.fullScopes
                            checked: true
                        }
                    }

                    // Device Flow Live Authorization Card
                    Kirigami.AbstractCard {
                        Layout.fillWidth: true
                        visible: dialog.authMode === "device" && Core.deviceFlowActive
                        contentItem: ColumnLayout {
                            spacing: Kirigami.Units.smallSpacing

                            QQC2.Label {
                                text: "Enter this code on GitHub:"
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }

                            RowLayout {
                                spacing: Kirigami.Units.smallSpacing

                                Kirigami.Heading {
                                    text: Core.deviceFlowUserCode
                                    level: 2
                                    font.family: "monospace"
                                }

                                QQC2.Button {
                                    text: "Copy Code"
                                    icon.name: "edit-copy"
                                    onClicked: Core.copyToClipboard(Core.deviceFlowUserCode)
                                }

                                QQC2.Button {
                                    text: "Open GitHub"
                                    icon.name: "internet-web-browser"
                                    onClicked: Core.openExternalUrl(Core.deviceFlowVerificationUri)
                                }
                            }

                            QQC2.Label {
                                text: Core.deviceFlowStatus
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                            }
                        }
                    }

                    // GitHub CLI Discovery Section
                    ColumnLayout {
                        Layout.fillWidth: true
                        visible: dialog.authMode === "ghcli"
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.Button {
                            text: I18n.strings.discoverGhCli
                            icon.name: "system-search"
                            enabled: !Core.ghCliDiscovering
                            onClicked: Core.discoverGitHubCliAccounts(hostField.text)
                        }

                        Repeater {
                            model: Core.ghCliAccounts

                            delegate: Delegates.RoundedItemDelegate {
                                required property var modelData
                                Layout.fillWidth: true
                                text: (modelData.login || "GH_TOKEN environment")
                                    + (modelData.active ? " (active)" : "")
                                icon.name: "user-identity"
                                onClicked: Core.addAccountGitHubCli(
                                    hostField.text || "github.com",
                                    modelData.kind || "account",
                                    modelData.login || ""
                                )
                            }
                        }
                    }

                    // Submit / Action Row
                    RowLayout {
                        Layout.fillWidth: true
                        spacing: Kirigami.Units.smallSpacing

                        QQC2.BusyIndicator {
                            visible: Core.accountBusy
                            running: Core.accountBusy
                            implicitWidth: Kirigami.Units.iconSizes.smallMedium
                            implicitHeight: Kirigami.Units.iconSizes.smallMedium
                        }

                        Item { Layout.fillWidth: true }

                        QQC2.Button {
                            visible: dialog.authMode === "device" && Core.deviceFlowActive
                            text: I18n.strings.cancel
                            icon.name: "dialog-cancel"
                            onClicked: Core.cancelGitHubDeviceFlow()
                        }

                        QQC2.Button {
                            visible: dialog.authMode === "public" || dialog.authMode === "pat"
                            text: I18n.strings.connect
                            icon.name: "dialog-ok-apply"
                            highlighted: true
                            enabled: !Core.accountBusy
                                && hostField.text.trim().length > 0
                                && (dialog.authMode === "public" || tokenField.text.trim().length > 0)
                            onClicked: {
                                dialog.errorMessage = ""
                                if (dialog.authMode === "public") {
                                    Core.addAccountPublic(dialog.selectedProviderId, hostField.text)
                                } else {
                                    Core.addAccountPat(
                                        dialog.selectedProviderId,
                                        hostField.text,
                                        tokenField.text,
                                        usernameField.text
                                    )
                                }
                            }
                        }

                        QQC2.Button {
                            visible: dialog.authMode === "device" && !Core.deviceFlowActive
                            text: I18n.strings.startDeviceFlow
                            icon.name: "network-connect"
                            highlighted: true
                            enabled: !Core.accountBusy && clientIdField.text.trim().length > 0
                            onClicked: {
                                dialog.errorMessage = ""
                                Core.startGitHubDeviceFlow(
                                    hostField.text || "github.com",
                                    clientIdField.text,
                                    fullScopesCheck.checked
                                )
                            }
                        }
                    }
                }
            }
        }
        }
    }
}

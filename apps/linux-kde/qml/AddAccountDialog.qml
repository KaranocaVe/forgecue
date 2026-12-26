import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import "components" as Ui

Kirigami.Dialog {
    id: dialog

    title: I18n.strings.addAccountTitle
    preferredWidth: Kirigami.Units.gridUnit * 46
    standardButtons: Kirigami.Dialog.Close

    property string selectedProviderId: "github"
    property var selectedProvider: Core.providers.findById(selectedProviderId)
    // "pat" | "public" | "device" | "ghcli"
    property string authMode: "pat"
    property string errorMessage: ""

    readonly property bool hasMultipleAuthModes: Boolean(selectedProvider && (
        selectedProvider.credentialRequirement === "optional"
        || selectedProvider.supportsDeviceFlow
        || selectedProvider.supportsCliAuth
    ))

    readonly property var authModeOptions: {
        if (!selectedProvider) return []
        if (selectedProvider.supportsDeviceFlow && selectedProvider.supportsCliAuth) {
            return [
                { id: "pat", text: I18n.strings.authPat },
                { id: "device", text: I18n.strings.authDeviceFlow },
                { id: "ghcli", text: I18n.strings.authGhCli }
            ]
        }
        if (selectedProvider.supportsDeviceFlow) {
            return [
                { id: "pat", text: I18n.strings.authPat },
                { id: "device", text: I18n.strings.authDeviceFlow }
            ]
        }
        if (selectedProvider.credentialRequirement === "optional") {
            return [
                { id: "public", text: I18n.strings.authPublic },
                { id: "pat", text: I18n.strings.authPat }
            ]
        }
        return []
    }

    readonly property int currentAuthModeIndex: {
        const opts = authModeOptions
        for (let i = 0; i < opts.length; ++i) {
            if (opts[i].id === authMode) return i
        }
        return 0
    }

    readonly property bool canSubmitCredentials: !Core.accountBusy
        && hostField.text.trim().length > 0
        && (authMode === "public" || tokenField.text.trim().length > 0)

    readonly property bool canStartDeviceFlow: !Core.accountBusy
        && clientIdField.text.trim().length > 0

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

    function submitPrimaryAction() {
        dialog.errorMessage = ""
        if (dialog.authMode === "public") {
            Core.addAccountPublic(dialog.selectedProviderId, hostField.text)
        } else if (dialog.authMode === "pat") {
            Core.addAccountPat(
                dialog.selectedProviderId,
                hostField.text,
                tokenField.text,
                usernameField.text
            )
        } else if (dialog.authMode === "device" && !Core.deviceFlowActive) {
            Core.startGitHubDeviceFlow(
                hostField.text || "github.com",
                clientIdField.text,
                fullScopesCheck.checked
            )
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

    // Complete descriptions for all 15 canonical ForgeKind slugs
    function providerDescription(id, category) {
        switch (id) {
        case "github":
            return "Sync pull request reviews, GraphQL CI check suites, mentions, and discussions from GitHub Cloud or Enterprise Server."
        case "gitlab":
            return "Monitor merge request reviews, pipeline failures, and issue to-dos from GitLab.com or self-managed instances."
        case "gitea":
            return "Receive pull request, review, and issue activity from self-hosted Gitea or Forgejo servers."
        case "bitbucket":
            return "Track Bitbucket Cloud pull request reviews, mentions, and build statuses across your workspaces."
        case "bitbucket_dc":
            return "Track Bitbucket Data Center pull request inbox reviews with non-destructive local read-state tracking."
        case "gitee":
            return "Sync Gitee pull request reviews, issue assignments, and @mentions in your unified desktop inbox."
        case "gitcode":
            return "Monitor GitCode merge requests, issue mentions, and repository notifications from your account."
        case "huggingface":
            return "Follow Hugging Face Hub model, dataset, and Space pull requests, discussions, and @mentions."
        case "gerrit":
            return "Follow Gerrit Code Review attention set changes, patchset updates, and inline review comments."
        case "linear":
            return "Track assigned issues, status updates, and team mentions from Linear workspaces."
        case "discourse":
            return "Stay up to date with replies, mentions, and group messages across Discourse forums and communities."
        case "sentry":
            return "Triage unresolved production exceptions with one-click remote issue resolution."
        case "gotify":
            return "Receive real-time self-hosted push alerts with confirmed remote message deletion."
        case "ntfy":
            return "Subscribe to public or authenticated ntfy.sh topics for instant operational alerts."
        case "feed":
            return "Follow RSS 2.0 and Atom 1.0 release notes, security advisories, and engineering blogs."
        default:
            return "Connect this " + (category || "notification") + " source into your unified ForgeCue inbox."
        }
    }

    // Complete scope & auth guidance for all 15 canonical ForgeKind slugs
    function scopeGuidance(id, mode) {
        switch (id) {
        case "github":
            if (mode === "device") {
                return "Create a GitHub OAuth App with Device Flow enabled and paste its Client ID above."
            }
            if (mode === "ghcli") {
                return "Uses authenticated sessions from the local gh CLI without copying tokens manually."
            }
            return "Requires notifications and read:user scopes (add repo for private repositories and GraphQL enrichment)."
        case "gitlab":
            return "Create a Personal Access Token with api (or read_api + read_user) scope to mark to-dos done remotely."
        case "gitea":
            return "Generate a Gitea / Forgejo access token with read:user and write:notification permissions."
        case "bitbucket":
            return "Use your Atlassian account email and a Bitbucket Cloud API token with pullrequest:read and account:read."
        case "bitbucket_dc":
            return "Uses an HTTP Access Token (Bearer) or username + password. Read state is tracked safely via local watermark."
        case "gitee":
            return "Create a Gitee Personal Access Token with user_info, projects, and notifications scopes."
        case "gitcode":
            return "Create a GitCode Personal Access Token with read_user and notification access."
        case "huggingface":
            return "Paste a Hugging Face User Access Token (read scope) to monitor discussions and pull requests."
        case "gerrit":
            return "Provide your Gerrit HTTP username and generated HTTP password from Gerrit Settings → HTTP Credentials."
        case "linear":
            return "Generate a Personal API Key in Linear Settings → Security & Access to sync inbox notifications."
        case "discourse":
            return "Create a User API Key (or Admin API Key with username) with notifications read/write scope."
        case "sentry":
            return "Use an Auth Token with event:read and project:write scopes to enable remote issue resolution."
        case "gotify":
            return "Provide a Gotify Client Token (starts with C…), not an Application Token."
        case "ntfy":
            return "Enter a topic URL such as https://ntfy.sh/my-alerts. Add an Access Token only for protected topics."
        case "feed":
            return "Paste any Atom 1.0 or RSS 2.0 URL. Most feeds work directly with Public URL mode."
        default:
            return "Credentials are stored securely in your system keyring and never written to config.json."
        }
    }

    // Footer-anchored primary action
    customFooterActions: [
        Kirigami.Action {
            visible: dialog.authMode === "device" && Core.deviceFlowActive
            text: I18n.strings.cancel
            icon.name: "dialog-cancel"
            onTriggered: Core.cancelGitHubDeviceFlow()
        },
        Kirigami.Action {
            visible: dialog.authMode === "public" || dialog.authMode === "pat"
            text: I18n.strings.connect
            icon.name: "dialog-ok-apply"
            enabled: dialog.canSubmitCredentials
            onTriggered: dialog.submitPrimaryAction()
        },
        Kirigami.Action {
            visible: dialog.authMode === "device" && !Core.deviceFlowActive
            text: I18n.strings.startDeviceFlow
            icon.name: "network-connect"
            enabled: dialog.canStartDeviceFlow
            onTriggered: dialog.submitPrimaryAction()
        }
    ]

    contentItem: Item {
        implicitWidth: Kirigami.Units.gridUnit * 46
        implicitHeight: Kirigami.Units.gridUnit * 27.2

        RowLayout {
            anchors.fill: parent
            spacing: 0

            // ---- Left Pane: Breeze Window Sidebar with 15 Unique Monochrome Provider SVGs ----
            Rectangle {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 16.5
                Layout.minimumWidth: Kirigami.Units.gridUnit * 15.5
                Layout.fillHeight: true
                Kirigami.Theme.colorSet: Kirigami.Theme.Window
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                ColumnLayout {
                    anchors.fill: parent
                    spacing: 0

                    Item {
                        Layout.fillWidth: true
                        implicitHeight: providerSearch.implicitHeight + Kirigami.Units.largeSpacing * 2

                        Kirigami.SearchField {
                            id: providerSearch
                            anchors {
                                verticalCenter: parent.verticalCenter
                                left: parent.left
                                right: parent.right
                                leftMargin: Kirigami.Units.largeSpacing
                                rightMargin: Kirigami.Units.largeSpacing
                            }
                            placeholderText: I18n.strings.searchProviders
                            text: Core.providers.searchFilter
                            onTextChanged: Core.providers.searchFilter = text
                        }
                    }

                    Kirigami.Separator { Layout.fillWidth: true }

                    QQC2.ScrollView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        background: Item {}
                        contentWidth: availableWidth
                        QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                        QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

                        ListView {
                            id: providerListView
                            model: Core.providers
                            clip: true
                            spacing: 0

                            section.property: "categoryDisplayName"
                            section.criteria: ViewSection.FullString
                            section.delegate: Kirigami.ListSectionHeader {
                                required property string section
                                width: providerListView.width
                                label: section
                            }

                            delegate: Delegates.RoundedItemDelegate {
                                required property var model
                                readonly property bool isSelected: dialog.selectedProviderId === model.id

                                width: providerListView.width
                                topPadding: 3
                                bottomPadding: 3
                                highlighted: isSelected
                                onClicked: dialog.selectProvider(model.id)

                                contentItem: RowLayout {
                                    spacing: Kirigami.Units.smallSpacing + 3

                                    Ui.ProviderIcon {
                                        forge: model.id || ""
                                        category: model.category || ""
                                        size: 16
                                        color: isSelected ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 0

                                        QQC2.Label {
                                            Layout.fillWidth: true
                                            text: model.displayName
                                            font.weight: isSelected ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                            color: Kirigami.Theme.textColor
                                        }

                                        QQC2.Label {
                                            Layout.fillWidth: true
                                            text: model.hostnamePlaceholder
                                            font: Kirigami.Theme.smallFont
                                            elide: Text.ElideRight
                                            color: Kirigami.Theme.disabledTextColor
                                        }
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

            // ---- Right Pane: De-Carded Unified Breeze View Surface (ZERO stacked bordered card soup!) ----
            Rectangle {
                Layout.fillWidth: true
                Layout.minimumWidth: Kirigami.Units.gridUnit * 26
                Layout.fillHeight: true
                Kirigami.Theme.colorSet: Kirigami.Theme.View
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                QQC2.ScrollView {
                    id: rightScroll
                    anchors.fill: parent
                    background: Item {}
                    contentWidth: availableWidth
                    QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                    QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

                    ColumnLayout {
                        width: rightScroll.availableWidth
                        spacing: 0

                        // ---- Section 1: Provider Hero Header + Quiet Inline Capabilities ----
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.margins: 20
                            spacing: 12

                            RowLayout {
                                Layout.fillWidth: true
                                spacing: 14

                                Rectangle {
                                    Layout.preferredWidth: 40
                                    Layout.preferredHeight: 40
                                    radius: Kirigami.Units.cornerRadius
                                    color: Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.20 : 0.12)

                                    Ui.ProviderIcon {
                                        anchors.centerIn: parent
                                        forge: dialog.selectedProviderId
                                        category: dialog.selectedProvider ? dialog.selectedProvider.category : ""
                                        size: 22
                                        color: Kirigami.Theme.linkColor
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    Kirigami.Heading {
                                        text: dialog.selectedProvider ? dialog.selectedProvider.displayName : ""
                                        level: 2
                                        font.weight: Font.Bold
                                    }

                                    QQC2.Label {
                                        text: dialog.selectedProvider ? dialog.selectedProvider.categoryDisplayName : ""
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                    }
                                }
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: dialog.providerDescription(
                                    dialog.selectedProviderId,
                                    dialog.selectedProvider ? dialog.selectedProvider.categoryDisplayName : ""
                                )
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                                lineHeight: 1.38
                            }

                            // Quiet inline capability strip (ZERO boxed StatusChip pills!)
                            Flow {
                                Layout.fillWidth: true
                                spacing: 10

                                Row {
                                    spacing: 5
                                    readonly property bool isLocal: Boolean(dialog.selectedProvider
                                        && dialog.selectedProvider.readStateOwnership === "local_watermark")

                                    Kirigami.Icon {
                                        source: parent.isLocal ? "help-hint" : "checkmark-symbolic"
                                        implicitWidth: 13
                                        implicitHeight: 13
                                        isMask: true
                                        color: parent.isLocal
                                            ? Kirigami.Theme.disabledTextColor
                                            : Kirigami.Theme.positiveTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }

                                    QQC2.Label {
                                        text: parent.isLocal
                                            ? I18n.strings.localWatermarkReadState
                                            : I18n.strings.serverReadState
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }

                                Row {
                                    visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsRemoteResolve)
                                    spacing: 5

                                    QQC2.Label {
                                        text: "·"
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                    }

                                    Kirigami.Icon {
                                        source: "task-complete"
                                        implicitWidth: 13
                                        implicitHeight: 13
                                        isMask: true
                                        color: Kirigami.Theme.positiveTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }

                                    QQC2.Label {
                                        text: I18n.strings.remoteResolveCap
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }

                                Row {
                                    visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.doneSemantics === "delete_remote")
                                    spacing: 5

                                    QQC2.Label {
                                        text: "·"
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                    }

                                    Kirigami.Icon {
                                        source: "dialog-warning"
                                        implicitWidth: 13
                                        implicitHeight: 13
                                        isMask: true
                                        color: Kirigami.Theme.neutralTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }

                                    QQC2.Label {
                                        text: I18n.strings.confirmedRemoteDelete
                                        font: Kirigami.Theme.smallFont
                                        color: Kirigami.Theme.disabledTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }
                            }
                        }

                        Kirigami.Separator {
                            Layout.fillWidth: true
                            Layout.leftMargin: 20
                            Layout.rightMargin: 20
                        }

                        // ---- Section 2: Auth Method + Credentials Form directly on View Canvas ----
                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.margins: 20
                            spacing: 16

                            Kirigami.InlineMessage {
                                Layout.fillWidth: true
                                visible: dialog.errorMessage.length > 0
                                type: Kirigami.MessageType.Error
                                text: dialog.errorMessage
                            }

                            // Enclosed BreezeSegmentedControl (Zero stretched white voids!)
                            Ui.BreezeSegmentedControl {
                                visible: dialog.hasMultipleAuthModes && dialog.authModeOptions.length > 1
                                Layout.fillWidth: true
                                options: dialog.authModeOptions
                                currentIndex: dialog.currentAuthModeIndex
                                onActivated: (idx, optionId) => {
                                    if (optionId && optionId.length > 0) {
                                        dialog.authMode = optionId
                                    }
                                }
                            }

                            GridLayout {
                                Layout.fillWidth: true
                                columns: 2
                                columnSpacing: 12
                                rowSpacing: 10

                                QQC2.Label {
                                    text: I18n.strings.hostname + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.preferredWidth: 96
                                    Layout.alignment: Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                QQC2.TextField {
                                    id: hostField
                                    Layout.fillWidth: true
                                    placeholderText: dialog.selectedProvider ? dialog.selectedProvider.hostnamePlaceholder : ""
                                    enabled: !dialog.selectedProvider || Boolean(dialog.selectedProvider.hostnameEditable)
                                }

                                QQC2.Label {
                                    visible: usernameField.visible
                                    text: I18n.strings.username + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.preferredWidth: 96
                                    Layout.alignment: Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                QQC2.TextField {
                                    id: usernameField
                                    visible: dialog.authMode === "pat" && Boolean(dialog.selectedProvider && (
                                        dialog.selectedProvider.credentialRequirement === "basic_required"
                                        || dialog.selectedProvider.credentialRequirement === "token_with_optional_username"
                                        || dialog.selectedProvider.credentialRequirement === "optional"
                                    ))
                                    Layout.fillWidth: true
                                    placeholderText: dialog.selectedProvider && dialog.selectedProvider.credentialRequirement === "basic_required"
                                        ? "Required username or email"
                                        : "Optional (for Basic Auth / admin API)"
                                }

                                QQC2.Label {
                                    visible: tokenField.visible
                                    text: I18n.strings.token + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.preferredWidth: 96
                                    Layout.alignment: Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                Kirigami.PasswordField {
                                    id: tokenField
                                    visible: dialog.authMode === "pat"
                                    Layout.fillWidth: true
                                    placeholderText: "Paste personal access token or API key"
                                }

                                QQC2.Label {
                                    visible: clientIdField.visible
                                    text: I18n.strings.clientId + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.preferredWidth: 96
                                    Layout.alignment: Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                QQC2.TextField {
                                    id: clientIdField
                                    visible: dialog.authMode === "device"
                                    Layout.fillWidth: true
                                    placeholderText: "GitHub OAuth App Client ID"
                                }

                                Item {
                                    visible: fullScopesCheck.visible
                                    Layout.preferredWidth: 96
                                }
                                QQC2.CheckBox {
                                    id: fullScopesCheck
                                    visible: dialog.authMode === "device"
                                    text: I18n.strings.fullScopes
                                    checked: true
                                }
                            }

                            // GitHub CLI Discovery Controls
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

                            // Live Device Flow Code Banner (shown only during active device auth)
                            Rectangle {
                                Layout.fillWidth: true
                                visible: dialog.authMode === "device" && Core.deviceFlowActive
                                implicitHeight: deviceCol.implicitHeight + Kirigami.Units.largeSpacing * 2.5
                                radius: Kirigami.Units.cornerRadius
                                color: Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.14 : 0.08)
                                border.width: 1
                                border.color: Qt.alpha(Kirigami.Theme.highlightColor, 0.50)

                                ColumnLayout {
                                    id: deviceCol
                                    anchors {
                                        fill: parent
                                        margins: Kirigami.Units.largeSpacing * 1.25
                                    }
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
                                            font.family: Kirigami.Theme.fixedWidthFont.family
                                        }

                                        Item { Layout.fillWidth: true }

                                        QQC2.Button {
                                            text: "Copy Code"
                                            icon.name: "edit-copy"
                                            onClicked: Core.copyToClipboard(Core.deviceFlowUserCode)
                                        }

                                        QQC2.Button {
                                            text: "Open GitHub"
                                            icon.name: "external-link-symbolic"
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

                            RowLayout {
                                visible: Core.accountBusy
                                Layout.fillWidth: true
                                spacing: Kirigami.Units.smallSpacing

                                QQC2.BusyIndicator {
                                    running: Core.accountBusy
                                    implicitWidth: 16
                                    implicitHeight: 16
                                }

                                QQC2.Label {
                                    text: "Verifying credentials…"
                                    font: Kirigami.Theme.smallFont
                                    color: Kirigami.Theme.disabledTextColor
                                }
                            }
                        }

                        Kirigami.Separator {
                            Layout.fillWidth: true
                            Layout.leftMargin: 20
                            Layout.rightMargin: 20
                        }

                        // ---- Section 3: Quiet Inline Scope / Token Guidance ----
                        RowLayout {
                            Layout.fillWidth: true
                            Layout.leftMargin: 20
                            Layout.rightMargin: 20
                            Layout.topMargin: 14
                            Layout.bottomMargin: 20
                            spacing: 10

                            Kirigami.Icon {
                                source: "help-hint"
                                implicitWidth: 16
                                implicitHeight: 16
                                isMask: true
                                color: Kirigami.Theme.disabledTextColor
                                Layout.alignment: Qt.AlignTop
                                Layout.topMargin: 1
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: dialog.scopeGuidance(dialog.selectedProviderId, dialog.authMode)
                                font: Kirigami.Theme.smallFont
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                                lineHeight: 1.38
                            }
                        }
                    }
                }
            }
        }
    }
}

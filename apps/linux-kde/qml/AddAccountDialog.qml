import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.components as Components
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

    function providerIcon(category, id) {
        if (id === "sentry") return "error-symbolic"
        if (id === "gotify" || id === "ntfy") return "notifications-symbolic"
        if (id === "feed") return "feed-subscribe"
        if (id === "linear" || id === "jira") return "view-pim-tasks"
        if (id === "discourse") return "dialog-messages"
        if (category === "code_review") return "vcs-diff"
        return "vcs-branch"
    }

    function providerDescription(id, category) {
        switch (id) {
        case "github": return "Sync pull request reviews, GraphQL CI check suites, mentions, and discussions from GitHub Cloud or Enterprise Server."
        case "gitlab": return "Monitor merge request reviews, pipeline failures, and issue to-dos from GitLab.com or self-managed instances."
        case "gitea": return "Receive pull request, review, and issue activity from self-hosted Gitea servers."
        case "forgejo": return "Track federated pull requests, issues, and mentions across Forgejo instances."
        case "codeberg": return "Connect your Codeberg account for unified pull request and issue notifications."
        case "bitbucket_dc": return "Track Bitbucket Data Center pull request inbox reviews with local read-state tracking."
        case "azure_devops": return "Monitor Azure DevOps pull requests and code reviews across your organizations."
        case "gerrit": return "Follow Gerrit Code Review attention set changes and patchset comments."
        case "linear": return "Track assigned issues, status updates, and team mentions from Linear workspaces."
        case "jira": return "Follow Jira Cloud and Server issue mentions, assignments, and workflow transitions."
        case "discourse": return "Stay up to date with replies, mentions, and group messages in Discourse communities."
        case "sentry": return "Triage unresolved production exceptions with one-click remote issue resolution."
        case "gotify": return "Receive real-time self-hosted push alerts with confirmed remote message deletion."
        case "ntfy": return "Subscribe to public or authenticated ntfy.sh topics for instant operational alerts."
        case "feed": return "Follow RSS 2.0 and Atom 1.0 release notes, security advisories, and engineering blogs."
        default:
            return "Connect this " + (category || "notification") + " source into your unified ForgeCue inbox."
        }
    }

    function scopeGuidance(id, mode) {
        if (id === "github") {
            if (mode === "device") {
                return "Create a GitHub OAuth App with Device Flow enabled and paste its Client ID above."
            }
            if (mode === "ghcli") {
                return "Uses authenticated sessions from the local gh CLI without copying tokens manually."
            }
            return "Requires notifications and read:user scopes (add repo for private repositories and GraphQL enrichment)."
        }
        if (id === "gitlab") {
            return "Create a Personal Access Token with api (or read_api + read_user) scope to mark to-dos done remotely."
        }
        if (id === "bitbucket_dc") {
            return "Uses an HTTP Access Token (Bearer) or username + password. Read state is tracked safely via local watermark."
        }
        if (id === "sentry") {
            return "Use an Auth Token with event:read and project:write scopes to enable remote issue resolution."
        }
        if (id === "gotify") {
            return "Provide a Gotify Client Token (starts with C…), not an Application Token."
        }
        if (id === "feed") {
            return "Paste any Atom 1.0 or RSS 2.0 URL. Most feeds work directly with Public URL mode."
        }
        if (id === "ntfy") {
            return "Enter a topic URL such as https://ntfy.sh/my-alerts. Add an Access Token only for protected topics."
        }
        return "Credentials are stored securely in your system keyring and never written to config.json."
    }

    // Footer-anchored primary action (NEVER floating mid-pane over whitespace!)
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

            // ---- Left Pane: Search + Categorized Source List (ZERO 3-row chip wall!) ----
            Rectangle {
                Layout.preferredWidth: Kirigami.Units.gridUnit * 17
                Layout.minimumWidth: Kirigami.Units.gridUnit * 16
                Layout.fillHeight: true
                Kirigami.Theme.colorSet: Kirigami.Theme.View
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
                        contentWidth: availableWidth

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
                                    spacing: Kirigami.Units.smallSpacing + 2

                                    Kirigami.Icon {
                                        source: dialog.providerIcon(model.category, model.id)
                                        implicitWidth: Kirigami.Units.iconSizes.small
                                        implicitHeight: Kirigami.Units.iconSizes.small
                                        isMask: true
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

            // ---- Right Pane: Breeze Window Canvas + Elevated Configuration Cards ----
            Rectangle {
                Layout.fillWidth: true
                Layout.minimumWidth: Kirigami.Units.gridUnit * 26
                Layout.fillHeight: true
                Kirigami.Theme.colorSet: Kirigami.Theme.Window
                Kirigami.Theme.inherit: false
                color: Kirigami.Theme.backgroundColor

                QQC2.ScrollView {
                    anchors.fill: parent
                    contentWidth: availableWidth

                    ColumnLayout {
                        width: parent.width
                        spacing: Kirigami.Units.largeSpacing

                        ColumnLayout {
                            Layout.fillWidth: true
                            Layout.margins: Kirigami.Units.largeSpacing * 1.5
                            spacing: Kirigami.Units.largeSpacing

                            // Card 1: Provider Hero Card
                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: heroCol.implicitHeight + Kirigami.Units.largeSpacing * 3
                                radius: Kirigami.Units.cornerRadius
                                Kirigami.Theme.colorSet: Kirigami.Theme.View
                                Kirigami.Theme.inherit: false
                                color: Kirigami.Theme.backgroundColor
                                border.width: 1
                                border.color: Kirigami.ColorUtils.linearInterpolation(
                                    Kirigami.Theme.backgroundColor,
                                    Kirigami.Theme.textColor,
                                    ThemeCtrl.isDark ? 0.16 : 0.14
                                )

                                ColumnLayout {
                                    id: heroCol
                                    anchors {
                                        fill: parent
                                        margins: Kirigami.Units.largeSpacing * 1.5
                                    }
                                    spacing: Kirigami.Units.smallSpacing + 4

                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: Kirigami.Units.largeSpacing

                                        Rectangle {
                                            Layout.preferredWidth: 38
                                            Layout.preferredHeight: 38
                                            radius: Kirigami.Units.cornerRadius
                                            color: Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.22 : 0.14)

                                            Kirigami.Icon {
                                                anchors.centerIn: parent
                                                source: dialog.providerIcon(
                                                    dialog.selectedProvider ? dialog.selectedProvider.category : "",
                                                    dialog.selectedProviderId
                                                )
                                                implicitWidth: 22
                                                implicitHeight: 22
                                                isMask: true
                                                color: Kirigami.Theme.linkColor
                                            }
                                        }

                                        ColumnLayout {
                                            Layout.fillWidth: true
                                            spacing: 1

                                            Kirigami.Heading {
                                                text: dialog.selectedProvider ? dialog.selectedProvider.displayName : ""
                                                level: 2
                                                font.weight: Font.DemiBold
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
                                        lineHeight: 1.35
                                    }

                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: Kirigami.Units.smallSpacing

                                        Ui.StatusChip {
                                            text: dialog.selectedProvider && dialog.selectedProvider.readStateOwnership === "local_watermark"
                                                ? "Local Watermark"
                                                : "Server Read State"
                                            tone: "neutral"
                                            subtle: true
                                        }

                                        Ui.StatusChip {
                                            visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsRemoteResolve)
                                            text: "Remote Resolve"
                                            tone: "positive"
                                            subtle: true
                                        }

                                        Ui.StatusChip {
                                            visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.doneSemantics === "delete_remote")
                                            text: "Remote Delete Confirmation"
                                            tone: "warning"
                                            subtle: true
                                        }
                                    }
                                }
                            }

                            // Error Banner
                            Kirigami.InlineMessage {
                                Layout.fillWidth: true
                                visible: dialog.errorMessage.length > 0
                                type: Kirigami.MessageType.Error
                                text: dialog.errorMessage
                            }

                            // Auth Method Native Components.RadioSelector (replaces bordered Kirigami.Chips!)
                            Loader {
                                id: authSelectorLoader
                                visible: dialog.hasMultipleAuthModes
                                active: dialog.visible && dialog.hasMultipleAuthModes
                                Layout.fillWidth: true

                                property string providerKey: dialog.selectedProviderId
                                onProviderKeyChanged: {
                                    if (dialog.visible && dialog.hasMultipleAuthModes) {
                                        active = false
                                        active = true
                                    }
                                }

                                sourceComponent: {
                                    if (!dialog.selectedProvider) return null
                                    if (dialog.selectedProvider.supportsDeviceFlow && dialog.selectedProvider.supportsCliAuth) {
                                        return githubAllAuthComp
                                    }
                                    if (dialog.selectedProvider.supportsDeviceFlow) {
                                        return githubDeviceAuthComp
                                    }
                                    if (dialog.selectedProvider.credentialRequirement === "optional") {
                                        return optionalPublicAuthComp
                                    }
                                    return null
                                }
                            }

                            // Card 2: Credentials Form Card + Inline Scope Guidance
                            Rectangle {
                                Layout.fillWidth: true
                                implicitHeight: credCol.implicitHeight + Kirigami.Units.largeSpacing * 3
                                radius: Kirigami.Units.cornerRadius
                                Kirigami.Theme.colorSet: Kirigami.Theme.View
                                Kirigami.Theme.inherit: false
                                color: Kirigami.Theme.backgroundColor
                                border.width: 1
                                border.color: Kirigami.ColorUtils.linearInterpolation(
                                    Kirigami.Theme.backgroundColor,
                                    Kirigami.Theme.textColor,
                                    ThemeCtrl.isDark ? 0.16 : 0.14
                                )

                                ColumnLayout {
                                    id: credCol
                                    anchors {
                                        fill: parent
                                        margins: Kirigami.Units.largeSpacing * 1.5
                                    }
                                    spacing: Kirigami.Units.largeSpacing

                                    Kirigami.FormLayout {
                                        Layout.fillWidth: true
                                        wideMode: true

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

                                    Kirigami.Separator { Layout.fillWidth: true }

                                    // Inline Contextual Scope / Token Guidance
                                    RowLayout {
                                        Layout.fillWidth: true
                                        spacing: Kirigami.Units.smallSpacing + 2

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
                                            lineHeight: 1.35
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
                            }

                            // Card 3: Live Device Flow Code Card
                            Rectangle {
                                Layout.fillWidth: true
                                visible: dialog.authMode === "device" && Core.deviceFlowActive
                                implicitHeight: deviceCol.implicitHeight + Kirigami.Units.largeSpacing * 3
                                radius: Kirigami.Units.cornerRadius
                                Kirigami.Theme.colorSet: Kirigami.Theme.View
                                Kirigami.Theme.inherit: false
                                color: Kirigami.Theme.backgroundColor
                                border.width: 1
                                border.color: Kirigami.Theme.highlightColor

                                ColumnLayout {
                                    id: deviceCol
                                    anchors {
                                        fill: parent
                                        margins: Kirigami.Units.largeSpacing * 1.5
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
                        }
                    }
                }
            }
        }
    }

    // Native Components.RadioSelector variants (strictly visible actions only!)
    Component {
        id: githubAllAuthComp
        Components.RadioSelector {
            consistentWidth: true
            selectedIndex: dialog.authMode === "device" ? 1 : (dialog.authMode === "ghcli" ? 2 : 0)
            actions: [
                Kirigami.Action {
                    text: I18n.strings.authPat
                    checkable: true
                    checked: dialog.authMode === "pat"
                    onTriggered: dialog.authMode = "pat"
                },
                Kirigami.Action {
                    text: I18n.strings.authDeviceFlow
                    checkable: true
                    checked: dialog.authMode === "device"
                    onTriggered: dialog.authMode = "device"
                },
                Kirigami.Action {
                    text: I18n.strings.authGhCli
                    checkable: true
                    checked: dialog.authMode === "ghcli"
                    onTriggered: dialog.authMode = "ghcli"
                }
            ]
        }
    }

    Component {
        id: githubDeviceAuthComp
        Components.RadioSelector {
            consistentWidth: true
            selectedIndex: dialog.authMode === "device" ? 1 : 0
            actions: [
                Kirigami.Action {
                    text: I18n.strings.authPat
                    checkable: true
                    checked: dialog.authMode === "pat"
                    onTriggered: dialog.authMode = "pat"
                },
                Kirigami.Action {
                    text: I18n.strings.authDeviceFlow
                    checkable: true
                    checked: dialog.authMode === "device"
                    onTriggered: dialog.authMode = "device"
                }
            ]
        }
    }

    Component {
        id: optionalPublicAuthComp
        Components.RadioSelector {
            consistentWidth: true
            selectedIndex: dialog.authMode === "pat" ? 1 : 0
            actions: [
                Kirigami.Action {
                    text: I18n.strings.authPublic
                    checkable: true
                    checked: dialog.authMode === "public"
                    onTriggered: dialog.authMode = "public"
                },
                Kirigami.Action {
                    text: I18n.strings.authPat
                    checkable: true
                    checked: dialog.authMode === "pat"
                    onTriggered: dialog.authMode = "pat"
                }
            ]
        }
    }
}

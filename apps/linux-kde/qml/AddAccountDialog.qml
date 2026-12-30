import QtQuick
import QtQuick.Layouts
import QtQuick.Controls as QQC2
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.delegates as Delegates
import "components" as Ui

Kirigami.Dialog {
    id: dialog

    readonly property real availableOverlayWidth: QQC2.Overlay.overlay
        ? Math.max(300, QQC2.Overlay.overlay.width - Kirigami.Units.gridUnit * 2)
        : Kirigami.Units.gridUnit * 46
    readonly property real availableOverlayHeight: QQC2.Overlay.overlay
        ? Math.max(320, QQC2.Overlay.overlay.height - Kirigami.Units.gridUnit * 8)
        : Kirigami.Units.gridUnit * 30.2
    // Left provider pane (15.5 gridUnits) + right auth pane (26 gridUnits) + spacing require ~43 gridUnits;
    // switch to compact layout dynamically using gridUnit scaling so narrow/HiDPI dialogs never clip.
    readonly property bool compactLayout: preferredWidth < Kirigami.Units.gridUnit * 43

    title: I18n.strings.addAccountTitle
    preferredWidth: Math.min(Kirigami.Units.gridUnit * 46, availableOverlayWidth)
    standardButtons: Kirigami.Dialog.NoButton

    property string selectedProviderId: "github"
    property var selectedProvider: Core.providers.findById(selectedProviderId)
    // "pat" | "public" | "device" | "ghcli"
    property string authMode: "pat"
    property string _prevAuthMode: "pat"
    property string errorMessage: ""
    property string pendingDemoProviderId: ""
    property string pendingDemoAuthMode: ""

    onErrorMessageChanged: {
        if (errorBanner) {
            errorBanner.visible = errorMessage.length > 0
        }
    }

    onAuthModeChanged: {
        if (_prevAuthMode === "device" && authMode !== "device") {
            Core.cancelGitHubDeviceFlow()
        }
        _prevAuthMode = authMode
    }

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

    readonly property bool requiresUsername: Boolean(
        authMode === "pat"
        && selectedProvider
        && selectedProvider.credentialRequirement === "basic_required"
    )

    readonly property bool canSubmitCredentials: !Core.accountBusy
        && hostField.text.trim().length > 0
        && (authMode === "public" || tokenField.text.trim().length > 0)
        && (!requiresUsername || usernameField.text.trim().length > 0)

    readonly property bool canStartDeviceFlow: !Core.accountBusy
        && clientIdField.text.trim().length > 0

    function selectProvider(providerId) {
        selectedProviderId = providerId
        selectedProvider = Core.providers.findById(providerId)
        errorMessage = ""
        Core.cancelGitHubDeviceFlow()
        Core.clearGitHubCliAccounts()

        if (selectedProvider) {
            hostField.text = selectedProvider.defaultHostname || ""
            tokenField.text = ""
            usernameField.text = ""
            clientIdField.text = ""
            fullScopesCheck.checked = true
            if (selectedProvider.credentialRequirement === "optional") {
                authMode = "public"
            } else {
                authMode = "pat"
            }
        }
        if (rightScroll.contentItem) {
            rightScroll.contentItem.contentY = 0
        }
        for (let i = 0; i < Core.providers.count; ++i) {
            const p = Core.providers.get(i)
            if (p && p.id === providerId) {
                providerListView.positionViewAtIndex(i, ListView.Contain)
                break
            }
        }
    }

    function openWithDemoSelection(providerId, mode) {
        if (!demoHarnessEnabled) return
        if (dialog.visible) {
            Core.providers.categoryFilter = ""
            Core.providers.searchFilter = ""
            errorMessage = ""
            Core.clearGitHubCliAccounts()
            selectProvider(providerId && providerId.length > 0 ? providerId : "github")
            if (mode && mode.length > 0) {
                authMode = mode
            }
        } else {
            pendingDemoProviderId = providerId || ""
            pendingDemoAuthMode = mode || ""
            open()
        }
    }

    function categoryDisplayName(categorySlug, fallbackDisplayName) {
        if (categorySlug && categorySlug.length > 0) {
            const key = "sourceCat_" + categorySlug
            if (I18n.strings[key]) {
                return I18n.strings[key]
            }
        }
        return fallbackDisplayName || categorySlug || ""
    }

    function submitPrimaryAction() {
        const trimmedHost = hostField.text.trim()
        if (dialog.authMode === "public" || dialog.authMode === "pat") {
            if (!dialog.canSubmitCredentials) return
        } else if (dialog.authMode === "device") {
            if (Core.deviceFlowActive || !dialog.canStartDeviceFlow) return
        } else if (dialog.authMode === "ghcli") {
            if (!Core.ghCliDiscovering && !Core.accountBusy) {
                dialog.errorMessage = ""
                Core.discoverGitHubCliAccounts(trimmedHost.length > 0 ? trimmedHost : "github.com")
            }
            return
        } else {
            return
        }

        dialog.errorMessage = ""
        if (dialog.authMode === "public") {
            Core.addAccountPublic(dialog.selectedProviderId, trimmedHost)
        } else if (dialog.authMode === "pat") {
            Core.addAccountPat(
                dialog.selectedProviderId,
                trimmedHost,
                tokenField.text,
                usernameField.text
            )
        } else if (dialog.authMode === "device" && !Core.deviceFlowActive) {
            Core.startGitHubDeviceFlow(
                trimmedHost.length > 0 ? trimmedHost : "github.com",
                clientIdField.text,
                fullScopesCheck.checked
            )
        }
    }

    onOpened: {
        Core.providers.categoryFilter = ""
        Core.providers.searchFilter = ""
        providerSearch.text = ""
        clientIdField.text = ""
        fullScopesCheck.checked = true
        errorMessage = ""
        Core.clearGitHubCliAccounts()
        selectProvider(pendingDemoProviderId.length > 0 ? pendingDemoProviderId : "github")
        if (pendingDemoAuthMode.length > 0) {
            authMode = pendingDemoAuthMode
        }
        if (rightScroll.contentItem) {
            rightScroll.contentItem.contentY = 0
        }
        pendingDemoProviderId = ""
        pendingDemoAuthMode = ""
    }

    onClosed: {
        Core.cancelGitHubDeviceFlow()
        Core.clearGitHubCliAccounts()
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

    // Complete localized descriptions for all 15 canonical ForgeKind slugs
    function providerDescription(id, category) {
        const key = "providerDesc_" + (id || "")
        if (I18n.strings[key]) {
            return I18n.strings[key]
        }
        return I18n.strings.providerDescDefault.replace("%1", category || "")
    }

    // Complete localized scope & auth guidance for all 15 canonical ForgeKind slugs
    function scopeGuidance(id, mode) {
        if (id === "github") {
            if (mode === "device") return I18n.strings.scopeGuide_github_device
            if (mode === "ghcli") return I18n.strings.scopeGuide_github_ghcli
            return I18n.strings.scopeGuide_github
        }
        const key = "scopeGuide_" + (id || "")
        if (I18n.strings[key]) {
            return I18n.strings[key]
        }
        return I18n.strings.scopeGuideDefault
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
        },
        Kirigami.Action {
            text: I18n.strings.close
            icon.name: "dialog-close"
            onTriggered: dialog.close()
        }
    ]

    contentItem: Item {
        implicitWidth: dialog.preferredWidth
        implicitHeight: Math.min(Kirigami.Units.gridUnit * 30.2, dialog.availableOverlayHeight)

        GridLayout {
            anchors.fill: parent
            columns: dialog.compactLayout ? 1 : 3
            rowSpacing: 0
            columnSpacing: 0

            // ---- Left/Top Pane: Breeze Window Sidebar with 15 Unique Monochrome Provider SVGs ----
            Rectangle {
                Layout.preferredWidth: dialog.compactLayout ? -1 : Kirigami.Units.gridUnit * 16.5
                Layout.minimumWidth: dialog.compactLayout ? 0 : Kirigami.Units.gridUnit * 15.5
                Layout.fillWidth: dialog.compactLayout
                Layout.fillHeight: !dialog.compactLayout
                Layout.preferredHeight: dialog.compactLayout ? Kirigami.Units.gridUnit * 10 : -1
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
                            Component.onCompleted: text = Core.providers.searchFilter
                            onTextChanged: {
                                if (Core.providers.searchFilter !== text) {
                                    Core.providers.searchFilter = text
                                }
                            }

                            Connections {
                                target: Core.providers
                                function onFilterChanged() {
                                    if (providerSearch.text !== Core.providers.searchFilter) {
                                        providerSearch.text = Core.providers.searchFilter
                                    }
                                }
                            }
                        }
                    }

                    Kirigami.Separator { Layout.fillWidth: true }

                    QQC2.ScrollView {
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        Kirigami.Theme.colorSet: Kirigami.Theme.Window
                        Kirigami.Theme.inherit: false
                        background: Item {}
                        contentWidth: availableWidth
                        QQC2.ScrollBar.horizontal.policy: QQC2.ScrollBar.AlwaysOff
                        QQC2.ScrollBar.vertical.policy: QQC2.ScrollBar.AsNeeded

                        ListView {
                            id: providerListView
                            model: Core.providers
                            clip: true
                            spacing: 0

                            section.property: "category"
                            section.criteria: ViewSection.FullString
                            section.delegate: Kirigami.ListSectionHeader {
                                required property string section
                                width: providerListView.width
                                label: dialog.categoryDisplayName(section, section)
                            }

                            delegate: Delegates.RoundedItemDelegate {
                                id: providerDel
                                required property var model
                                readonly property bool isSelected: dialog.selectedProviderId === model.id

                                width: providerListView.width
                                topPadding: 3
                                bottomPadding: 3
                                highlighted: isSelected
                                onClicked: dialog.selectProvider(model.id)

                                background: Rectangle {
                                    readonly property int _themeRev: ThemeCtrl.themeRevision
                                    radius: Kirigami.Units.cornerRadius
                                    color: {
                                        void(_themeRev)
                                        if (providerDel.highlighted || providerDel.down) {
                                            return Qt.alpha(Kirigami.Theme.highlightColor, ThemeCtrl.isDark ? 0.28 : 0.18)
                                        }
                                        if (providerDel.hovered) {
                                            return Qt.alpha(Kirigami.Theme.textColor, ThemeCtrl.isDark ? 0.08 : 0.06)
                                        }
                                        return "transparent"
                                    }
                                    border.width: providerDel.visualFocus ? 1 : 0
                                    border.color: Kirigami.Theme.highlightColor
                                }

                                contentItem: RowLayout {
                                    spacing: Kirigami.Units.smallSpacing + 3

                                    Ui.ProviderIcon {
                                        forge: model.id || ""
                                        category: model.category || ""
                                        size: 16
                                        color: {
                                            void(ThemeCtrl.themeRevision)
                                            return isSelected ? Kirigami.Theme.linkColor : Kirigami.Theme.textColor
                                        }
                                    }

                                    ColumnLayout {
                                        Layout.fillWidth: true
                                        spacing: 0

                                        QQC2.Label {
                                            Layout.fillWidth: true
                                            text: I18n.localizePlatform(model.displayName || "", I18n.language)
                                            textFormat: Text.PlainText
                                            font.weight: isSelected ? Font.DemiBold : Font.Normal
                                            elide: Text.ElideRight
                                            color: Kirigami.Theme.textColor
                                        }

                                        QQC2.Label {
                                            Layout.fillWidth: true
                                            text: model.hostnamePlaceholder
                                            textFormat: Text.PlainText
                                            font.pointSize: ThemeCtrl.smallFontPointSize
                                            elide: Text.ElideRight
                                            color: Kirigami.Theme.disabledTextColor
                                        }
                                    }
                                }
                            }

                            Kirigami.PlaceholderMessage {
                                anchors.centerIn: parent
                                width: parent.width - Kirigami.Units.largeSpacing * 2
                                visible: providerListView.count === 0
                                icon.name: "edit-find"
                                text: I18n.strings.noMatchingSources
                            }
                        }
                    }
                }
            }

            Kirigami.Separator {
                Layout.fillHeight: !dialog.compactLayout
                Layout.fillWidth: dialog.compactLayout
                Layout.preferredWidth: dialog.compactLayout ? -1 : 1
                Layout.preferredHeight: dialog.compactLayout ? 1 : -1
            }

            // ---- Right/Bottom Pane: De-Carded Unified Breeze View Surface (ZERO stacked bordered card soup!) ----
            Rectangle {
                Layout.fillWidth: true
                Layout.minimumWidth: dialog.compactLayout ? 0 : Kirigami.Units.gridUnit * 26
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
                                        color: {
                                            void(ThemeCtrl.themeRevision)
                                            return Kirigami.Theme.linkColor
                                        }
                                    }
                                }

                                ColumnLayout {
                                    Layout.fillWidth: true
                                    spacing: 1

                                    Kirigami.Heading {
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: dialog.selectedProvider
                                            ? I18n.localizePlatform(dialog.selectedProvider.displayName || "", I18n.language)
                                            : ""
                                        textFormat: Text.PlainText
                                        level: 2
                                        font.weight: Font.Bold
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        elide: Text.ElideRight
                                        text: dialog.selectedProvider
                                            ? dialog.categoryDisplayName(
                                                dialog.selectedProvider.category,
                                                dialog.selectedProvider.categoryDisplayName
                                            )
                                            : ""
                                        textFormat: Text.PlainText
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.disabledTextColor
                                    }
                                }
                            }

                            QQC2.Label {
                                Layout.fillWidth: true
                                text: dialog.providerDescription(
                                    dialog.selectedProviderId,
                                    dialog.selectedProvider
                                        ? dialog.categoryDisplayName(
                                            dialog.selectedProvider.category,
                                            dialog.selectedProvider.categoryDisplayName
                                        )
                                        : ""
                                )
                                font.pointSize: ThemeCtrl.smallFontPointSize
                                color: Kirigami.Theme.disabledTextColor
                                wrapMode: Text.Wrap
                                lineHeight: 1.38
                            }

                            // Quiet inline capability strip (ZERO boxed StatusChip pills, ZERO dangling dots on wrap!)
                            Flow {
                                Layout.fillWidth: true
                                spacing: 14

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
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.disabledTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }

                                Row {
                                    visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.supportsRemoteResolve)
                                    spacing: 5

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
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.disabledTextColor
                                        anchors.verticalCenter: parent.verticalCenter
                                    }
                                }

                                Row {
                                    visible: Boolean(dialog.selectedProvider && dialog.selectedProvider.isDestructiveDone)
                                    spacing: 5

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
                                        font.pointSize: ThemeCtrl.smallFontPointSize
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
                                id: errorBanner
                                Layout.fillWidth: true
                                visible: false
                                showCloseButton: true
                                type: Kirigami.MessageType.Error
                                text: dialog.errorMessage
                                onVisibleChanged: {
                                    if (!visible && dialog.errorMessage.length > 0) {
                                        dialog.errorMessage = ""
                                    }
                                }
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
                                    Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                QQC2.TextField {
                                    id: hostField
                                    Layout.fillWidth: true
                                    placeholderText: dialog.selectedProvider ? dialog.selectedProvider.hostnamePlaceholder : ""
                                    enabled: (!dialog.selectedProvider || Boolean(dialog.selectedProvider.hostnameEditable))
                                        && !(dialog.authMode === "device" && Core.deviceFlowActive)
                                    onTextEdited: {
                                        if (dialog.authMode === "ghcli") {
                                            Core.clearGitHubCliAccounts()
                                        }
                                    }
                                    onAccepted: dialog.submitPrimaryAction()
                                }

                                QQC2.Label {
                                    visible: usernameField.visible
                                    text: I18n.strings.username + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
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
                                        ? I18n.strings.usernameRequiredPlaceholder
                                        : I18n.strings.usernameOptionalPlaceholder
                                    onAccepted: dialog.submitPrimaryAction()
                                }

                                QQC2.Label {
                                    visible: tokenField.visible
                                    text: I18n.strings.token + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                Kirigami.PasswordField {
                                    id: tokenField
                                    visible: dialog.authMode === "pat"
                                    Layout.fillWidth: true
                                    placeholderText: I18n.strings.tokenPlaceholder
                                    onAccepted: dialog.submitPrimaryAction()
                                }

                                QQC2.Label {
                                    visible: clientIdField.visible
                                    text: I18n.strings.clientId + ":"
                                    horizontalAlignment: Text.AlignRight
                                    Layout.alignment: Qt.AlignRight | Qt.AlignVCenter
                                    color: Kirigami.Theme.textColor
                                }
                                QQC2.TextField {
                                    id: clientIdField
                                    visible: dialog.authMode === "device"
                                    enabled: !Core.deviceFlowActive && !Core.accountBusy
                                    Layout.fillWidth: true
                                    placeholderText: I18n.strings.clientIdPlaceholder
                                    onAccepted: dialog.submitPrimaryAction()
                                }

                                Item {
                                    visible: fullScopesCheck.visible
                                }
                                QQC2.CheckBox {
                                    id: fullScopesCheck
                                    visible: dialog.authMode === "device"
                                    enabled: !Core.deviceFlowActive && !Core.accountBusy
                                    Layout.fillWidth: true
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
                                    enabled: !Core.ghCliDiscovering && !Core.accountBusy
                                    onClicked: {
                                        const host = hostField.text.trim()
                                        Core.discoverGitHubCliAccounts(host.length > 0 ? host : "github.com")
                                    }
                                }

                                RowLayout {
                                    visible: Core.ghCliDiscovering
                                    Layout.fillWidth: true
                                    spacing: Kirigami.Units.smallSpacing

                                    QQC2.BusyIndicator {
                                        running: Core.ghCliDiscovering
                                        implicitWidth: 16
                                        implicitHeight: 16
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        wrapMode: Text.Wrap
                                        text: I18n.strings.ghCliDiscovering
                                        textFormat: Text.PlainText
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.disabledTextColor
                                    }
                                }

                                QQC2.Label {
                                    visible: Core.ghCliDiscoveryAttempted
                                        && !Core.ghCliDiscovering
                                        && Core.ghCliAccounts.length === 0
                                    Layout.fillWidth: true
                                    text: I18n.strings.ghCliEmptyHint
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
                                    color: Kirigami.Theme.disabledTextColor
                                    wrapMode: Text.Wrap
                                }

                                Repeater {
                                    model: Core.ghCliAccounts

                                    delegate: Delegates.RoundedItemDelegate {
                                        required property var modelData
                                        Layout.fillWidth: true
                                        enabled: !Core.accountBusy
                                        onClicked: {
                                            const host = hostField.text.trim()
                                            Core.addAccountGitHubCli(
                                                host.length > 0 ? host : "github.com",
                                                modelData.kind || "account",
                                                modelData.login || ""
                                            )
                                        }

                                        contentItem: RowLayout {
                                            spacing: Kirigami.Units.smallSpacing + 2

                                            Kirigami.Icon {
                                                source: "user-identity"
                                                implicitWidth: Kirigami.Units.iconSizes.small
                                                implicitHeight: Kirigami.Units.iconSizes.small
                                                isMask: true
                                                color: Kirigami.Theme.textColor
                                            }

                                            QQC2.Label {
                                                Layout.fillWidth: true
                                                text: (modelData.login || I18n.strings.ghTokenEnv)
                                                    + (modelData.active ? I18n.strings.ghCliActiveSuffix : "")
                                                textFormat: Text.PlainText
                                                elide: Text.ElideRight
                                                color: Kirigami.Theme.textColor
                                            }
                                        }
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
                                        Layout.fillWidth: true
                                        wrapMode: Text.Wrap
                                        text: I18n.strings.deviceFlowEnterCode
                                        textFormat: Text.PlainText
                                        font.pointSize: ThemeCtrl.smallFontPointSize
                                        color: Kirigami.Theme.disabledTextColor
                                    }

                                    Flow {
                                        Layout.fillWidth: true
                                        spacing: Kirigami.Units.smallSpacing

                                        Kirigami.Heading {
                                            text: Core.deviceFlowUserCode
                                            textFormat: Text.PlainText
                                            level: 2
                                            font.family: ThemeCtrl.fixedFont.family
                                            height: Math.max(implicitHeight, copyCodeBtn.implicitHeight)
                                            verticalAlignment: Text.AlignVCenter
                                            rightPadding: Kirigami.Units.smallSpacing
                                        }

                                        QQC2.Button {
                                            id: copyCodeBtn
                                            text: I18n.strings.copyCode
                                            icon.name: "edit-copy"
                                            onClicked: Core.copyToClipboard(Core.deviceFlowUserCode)
                                        }

                                        QQC2.Button {
                                            text: I18n.strings.openGitHub
                                            icon.name: "globe"
                                            onClicked: Core.openExternalUrl(Core.deviceFlowVerificationUri)
                                        }
                                    }

                                    QQC2.Label {
                                        Layout.fillWidth: true
                                        wrapMode: Text.Wrap
                                        text: Core.deviceFlowStatus
                                        textFormat: Text.PlainText
                                        font.pointSize: ThemeCtrl.smallFontPointSize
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
                                    Layout.fillWidth: true
                                    wrapMode: Text.Wrap
                                    text: I18n.strings.verifyingCredentials
                                    textFormat: Text.PlainText
                                    font.pointSize: ThemeCtrl.smallFontPointSize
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
                                font.pointSize: ThemeCtrl.smallFontPointSize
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

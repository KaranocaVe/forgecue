import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

FormCard.FormCardPage {
    id: notificationsPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34

    title: I18n.strings.settingsNotifications

    function syncFromConfig() {
        const p = Core.config.platform || ({})
        showOsSwitch.checked = p.showNotifications !== undefined ? Boolean(p.showNotifications) : true
        playSoundSwitch.checked = p.playSound !== undefined ? Boolean(p.playSound) : true
        trayCountSwitch.checked = p.useUnreadActiveIcon !== undefined ? Boolean(p.useUnreadActiveIcon) : true
    }

    Component.onCompleted: syncFromConfig()

    Connections {
        target: Core
        function onConfigChanged() {
            notificationsPage.syncFromConfig()
        }
    }

    FormCard.FormHeader {
        title: I18n.strings.desktopAlerts
        maximumWidth: notificationsPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: notificationsPage.cardMaxWidth

        FormCard.FormSwitchDelegate {
            id: showOsSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.showOsNotifications
            description: I18n.strings.showOsNotificationsDesc
            icon.name: "notifications-symbolic"
            onToggled: Core.patchConfigFieldAsync("platform", "showNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: playSoundSwitch
            enabled: !Core.configReadOnly && showOsSwitch.checked
            text: I18n.strings.playSound
            description: I18n.strings.playSoundDesc
            icon.name: "audio-volume-high"
            onToggled: Core.patchConfigFieldAsync("platform", "playSound", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            id: trayCountSwitch
            enabled: !Core.configReadOnly
            text: I18n.strings.showTrayCount
            description: I18n.strings.showTrayCountDesc
            icon.name: "mail-folder-inbox"
            onToggled: Core.patchConfigFieldAsync("platform", "useUnreadActiveIcon", checked)
        }
    }
}

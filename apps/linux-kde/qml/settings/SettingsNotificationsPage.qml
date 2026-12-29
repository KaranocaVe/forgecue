import QtQuick
import org.kde.kirigami as Kirigami
import org.kde.kirigamiaddons.formcard as FormCard

FormCard.FormCardPage {
    id: notificationsPage

    property real cardMaxWidth: Kirigami.Units.gridUnit * 34

    title: I18n.strings.settingsNotifications

    FormCard.FormHeader {
        title: I18n.strings.desktopAlerts
        maximumWidth: notificationsPage.cardMaxWidth
    }

    FormCard.FormCard {
        maximumWidth: notificationsPage.cardMaxWidth

        FormCard.FormSwitchDelegate {
            text: I18n.strings.showOsNotifications
            description: I18n.strings.showOsNotificationsDesc
            icon.name: "notifications-symbolic"
            checked: Core.config.platform ? Boolean(Core.config.platform.showNotifications) : true
            onToggled: Core.patchConfigFieldAsync("platform", "showNotifications", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.playSound
            description: I18n.strings.playSoundDesc
            icon.name: "audio-volume-high"
            enabled: Core.config.platform ? Boolean(Core.config.platform.showNotifications) : true
            checked: Core.config.platform ? Boolean(Core.config.platform.playSound) : true
            onToggled: Core.patchConfigFieldAsync("platform", "playSound", checked)
        }

        FormCard.FormDelegateSeparator {}

        FormCard.FormSwitchDelegate {
            text: I18n.strings.showTrayCount
            description: I18n.strings.showTrayCountDesc
            icon.name: "mail-folder-inbox"
            checked: Core.config.platform ? Boolean(Core.config.platform.useUnreadActiveIcon) : true
            onToggled: Core.patchConfigFieldAsync("platform", "useUnreadActiveIcon", checked)
        }
    }
}

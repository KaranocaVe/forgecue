import QtQuick
import org.kde.kirigami as Kirigami

Kirigami.Icon {
    id: icon

    property string forge: ""
    property string category: ""
    property int size: Kirigami.Units.iconSizes.small

    readonly property var bundledSlugs: ({
        "github": true,
        "gitlab": true,
        "gitea": true,
        "bitbucket": true,
        "bitbucket_dc": true,
        "gitee": true,
        "gitcode": true,
        "huggingface": true,
        "gerrit": true,
        "linear": true,
        "discourse": true,
        "sentry": true,
        "gotify": true,
        "ntfy": true,
        "feed": true
    })

    readonly property string normalizedSlug: (forge || "").trim().toLowerCase()

    implicitWidth: size
    implicitHeight: size
    isMask: true
    color: {
        void(ThemeCtrl.themeRevision)
        return Kirigami.Theme.textColor
    }

    source: {
        void(ThemeCtrl.themeRevision)
        if (bundledSlugs[normalizedSlug]) {
            const tinted = ThemeCtrl.providerIcon(normalizedSlug, icon.color)
            if (tinted !== undefined && tinted !== null) {
                return tinted
            }
        }
        if (category === "code_review") return "vcs-diff"
        if (category === "issue_tracker") return "view-pim-tasks"
        if (category === "community") return "dialog-messages"
        if (category === "observability") return "error-symbolic"
        if (category === "push_relay") return "notifications-symbolic"
        if (category === "feed") return "feed-subscribe"
        return "vcs-branch"
    }
}

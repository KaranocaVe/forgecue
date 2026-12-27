#pragma once

#include <QObject>
#include <QPointer>
#include <QString>
#include <QThreadPool>

#include <memory>

namespace forgecue {

class I18nHelper;

class UpdateController : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool selfUpdateSupported READ selfUpdateSupported CONSTANT)
    Q_PROPERTY(QString installSourceLabel READ installSourceLabel NOTIFY installSourceChanged)
    Q_PROPERTY(bool checking READ checking NOTIFY stateChanged)
    Q_PROPERTY(bool downloading READ downloading NOTIFY stateChanged)
    Q_PROPERTY(int downloadProgress READ downloadProgress NOTIFY stateChanged)
    Q_PROPERTY(QString availableVersion READ availableVersion NOTIFY stateChanged)
    Q_PROPERTY(QString statusText READ statusText NOTIFY stateChanged)

public:
    enum class InstallSource {
        VelopackAppImage,
        Flatpak,
        Nix,
        SystemPackage,
        PortableArchive,
    };

    explicit UpdateController(I18nHelper *i18n = nullptr, QObject *parent = nullptr);
    ~UpdateController() override;

    bool selfUpdateSupported() const { return m_source == InstallSource::VelopackAppImage; }
    QString installSourceLabel() const;
    bool checking() const { return m_checking; }
    bool downloading() const { return m_downloading; }
    int downloadProgress() const { return m_downloadProgress; }
    QString availableVersion() const { return m_availableVersion; }
    QString statusText() const { return m_statusText; }

    Q_INVOKABLE void checkForUpdates(bool userInitiated = true);
    Q_INVOKABLE void downloadAndApplyUpdate();

    void runStartupCheck(const QString &policy, bool showNotifications);

Q_SIGNALS:
    void installSourceChanged();
    void stateChanged();
    void updateNotificationRequested(const QString &message, const QString &level);
    void restartRequested();

private:
    enum class StatusKind {
        Idle,
        ManagedExternally,
        Checking,
        UpToDate,
        UpdateAvailable,
        Downloading,
        DownloadedReady,
        Restarting,
        Error,
    };

    struct Guard;
    struct VelopackState;

    void detectInstallSource();
    void updateStatusText();
    QString trStr(const char *key, const char *fallback) const;
    static QString formatVersionTag(const QString &version);

    QPointer<I18nHelper> m_i18n;
    InstallSource m_source = InstallSource::PortableArchive;
    StatusKind m_statusKind = StatusKind::ManagedExternally;

    bool m_checking = false;
    bool m_downloading = false;
    int m_downloadProgress = 0;
    QString m_availableVersion;
    QString m_statusText;
    QString m_lastError;

    std::shared_ptr<Guard> m_guard;
    std::unique_ptr<VelopackState> m_velopack;
    QThreadPool m_workerPool;
};

} // namespace forgecue

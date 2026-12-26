#include "UpdateController.h"

#include "I18nHelper.h"

#include <QCoreApplication>
#include <QFileInfo>
#include <QMetaObject>

#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
#include "Velopack.hpp"
#include <QThread>
#include <algorithm>
#include <cstddef>
#include <exception>
#include <functional>
#include <optional>
#endif

#include <mutex>

namespace forgecue {

struct UpdateController::Guard {
    std::mutex mutex;
    QPointer<UpdateController> controller;
    bool alive = true;
};

struct UpdateController::VelopackState {
#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
    std::optional<Velopack::UpdateInfo> pendingUpdate;
    bool downloaded = false;
#endif
};

#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
namespace {

constexpr const char *kGitHubRepoUrl = "https://github.com/KaranocaVe/forgecue";

struct ProgressForwarder {
    int lastReported = -1;
    std::function<void(int)> onProgress;
};

} // namespace

extern "C" {
static void forgecueVelopackProgressCallback(void *userData, size_t progress) {
    auto *fwd = static_cast<ProgressForwarder *>(userData);
    if (fwd == nullptr || !fwd->onProgress) {
        return;
    }
    const int clamped = static_cast<int>(std::min<size_t>(progress, 100));
    if (clamped == fwd->lastReported) {
        return;
    }
    fwd->lastReported = clamped;
    fwd->onProgress(clamped);
}
}

namespace {

std::unique_ptr<Velopack::UpdateManager> createUpdateManager() {
    auto source = std::make_unique<Velopack::GithubSource>(kGitHubRepoUrl, "", false);
    return std::make_unique<Velopack::UpdateManager>(std::move(source));
}

template <typename GuardT>
void invokeOnMain(
    const std::shared_ptr<GuardT> &guard,
    std::function<void(UpdateController *)> fn
) {
    std::lock_guard<std::mutex> lock(guard->mutex);
    if (!guard->alive || !guard->controller) {
        return;
    }
    QObject *target = guard->controller.data();
    QMetaObject::invokeMethod(
        target,
        [guard, fn = std::move(fn)]() {
            UpdateController *ctrl = nullptr;
            {
                std::lock_guard<std::mutex> innerLock(guard->mutex);
                if (!guard->alive || !guard->controller) {
                    return;
                }
                ctrl = guard->controller.data();
            }
            fn(ctrl);
        },
        Qt::QueuedConnection
    );
}

void startDetachedWorker(std::function<void()> task) {
    QThread *worker = QThread::create(std::move(task));
    QObject::connect(worker, &QThread::finished, worker, &QObject::deleteLater);
    worker->start();
}

} // namespace
#endif

UpdateController::UpdateController(I18nHelper *i18n, QObject *parent)
    : QObject(parent)
    , m_i18n(i18n)
    , m_guard(std::make_shared<Guard>())
    , m_velopack(std::make_unique<VelopackState>()) {
    m_guard->controller = this;

    detectInstallSource();
    updateStatusText();

    if (m_i18n) {
        connect(m_i18n.data(), &I18nHelper::languageChanged, this, [this]() {
            updateStatusText();
            Q_EMIT installSourceChanged();
            Q_EMIT stateChanged();
        });
    }
}

UpdateController::~UpdateController() {
    if (m_guard) {
        std::lock_guard<std::mutex> lock(m_guard->mutex);
        m_guard->alive = false;
        m_guard->controller = nullptr;
    }
}

QString UpdateController::trStr(const char *key, const char *fallback) const {
    if (m_i18n) {
        return m_i18n->trKeyOr(QString::fromLatin1(key), QString::fromUtf8(fallback));
    }
    return QString::fromUtf8(fallback);
}

QString UpdateController::formatVersionTag(const QString &version) {
    QString trimmed = version.trimmed();
    while (trimmed.startsWith(QLatin1Char('v')) || trimmed.startsWith(QLatin1Char('V'))) {
        trimmed.remove(0, 1);
    }
    return QStringLiteral("v") + trimmed;
}

void UpdateController::detectInstallSource() {
#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
    try {
        auto manager = createUpdateManager();
        m_source = InstallSource::VelopackAppImage;
        if (const auto pending = manager->UpdatePendingRestart(); pending.has_value()) {
            m_availableVersion = QString::fromStdString(pending->Version);
            m_velopack->downloaded = true;
            m_statusKind = StatusKind::DownloadedReady;
        } else {
            m_statusKind = StatusKind::Idle;
        }
        return;
    } catch (const std::exception &) {
        // Not running inside a Velopack-managed AppImage; classify installation path below.
    }
#endif

    if (QFileInfo::exists(QStringLiteral("/.flatpak-info"))) {
        m_source = InstallSource::Flatpak;
    } else {
        const QString exePath = QCoreApplication::applicationFilePath();
        if (exePath.startsWith(QStringLiteral("/nix/store/"))) {
            m_source = InstallSource::Nix;
        } else if (exePath.startsWith(QStringLiteral("/usr/"))) {
            m_source = InstallSource::SystemPackage;
        } else {
            m_source = InstallSource::PortableArchive;
        }
    }
    m_statusKind = StatusKind::ManagedExternally;
}

QString UpdateController::installSourceLabel() const {
    const QString version = QCoreApplication::applicationVersion();
    QString base;
    switch (m_source) {
    case InstallSource::VelopackAppImage:
        base = trStr("installSourceAppImage", "AppImage (Velopack)");
        break;
    case InstallSource::Flatpak:
        base = trStr("installSourceFlatpak", "Flatpak");
        break;
    case InstallSource::Nix:
        base = trStr("installSourceNix", "Nix");
        break;
    case InstallSource::SystemPackage:
        base = trStr("installSourceSystem", "System Package");
        break;
    case InstallSource::PortableArchive:
        base = trStr("installSourcePortable", "Portable Archive");
        break;
    }

    if (!version.isEmpty()) {
        return QStringLiteral("%1 (%2)").arg(base, formatVersionTag(version));
    }
    return base;
}

void UpdateController::updateStatusText() {
    switch (m_statusKind) {
    case StatusKind::Idle:
        m_statusText = trStr(
            "updateStatusReady",
            "Ready to check for AppImage updates via GitHub Releases."
        );
        break;
    case StatusKind::ManagedExternally:
        switch (m_source) {
        case InstallSource::Flatpak:
            m_statusText = trStr("updateManagedFlatpak", "Updates are managed by Flatpak.");
            break;
        case InstallSource::Nix:
            m_statusText = trStr("updateManagedNix", "Updates are managed by Nix.");
            break;
        case InstallSource::SystemPackage:
            m_statusText = trStr(
                "updateManagedSystem",
                "Updates are managed by your distribution package manager."
            );
            break;
        case InstallSource::PortableArchive:
            m_statusText = trStr(
                "updateManagedPortable",
                "Download newer releases manually from GitHub Releases."
            );
            break;
        case InstallSource::VelopackAppImage:
            m_statusText = trStr(
                "updateStatusReady",
                "Ready to check for AppImage updates via GitHub Releases."
            );
            break;
        }
        break;
    case StatusKind::Checking:
        m_statusText = trStr("updateStatusChecking", "Checking GitHub Releases for updates…");
        break;
    case StatusKind::UpToDate:
        m_statusText = trStr("updateStatusUpToDate", "You are running the latest version.");
        break;
    case StatusKind::UpdateAvailable:
        m_statusText = trStr("updateStatusAvailableFmt", "Update available: %1")
                           .arg(formatVersionTag(m_availableVersion));
        break;
    case StatusKind::Downloading:
        if (m_downloadProgress > 0) {
            m_statusText = trStr("updateStatusDownloadingFmt", "Downloading update… %1%")
                               .arg(m_downloadProgress);
        } else {
            m_statusText = trStr("updateStatusDownloading", "Downloading update…");
        }
        break;
    case StatusKind::DownloadedReady:
        m_statusText = trStr("updateStatusReadyApplyFmt", "Update ready to apply: %1")
                           .arg(formatVersionTag(m_availableVersion));
        break;
    case StatusKind::Restarting:
        m_statusText = trStr("updateStatusRestarting", "Restarting to apply update…");
        break;
    case StatusKind::Error:
        m_statusText = m_lastError.isEmpty()
            ? trStr("updateStatusError", "Failed to check for updates.")
            : m_lastError;
        break;
    }
}

void UpdateController::checkForUpdates(bool userInitiated) {
#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
    if (!selfUpdateSupported() || m_checking || m_downloading) {
        return;
    }

    m_checking = true;
    m_lastError.clear();
    m_statusKind = StatusKind::Checking;
    updateStatusText();
    Q_EMIT stateChanged();

    auto guard = m_guard;
    startDetachedWorker([guard, userInitiated]() {
        try {
            auto manager = createUpdateManager();
            auto updInfo = manager->CheckForUpdates();
            invokeOnMain(guard, [updInfo = std::move(updInfo), userInitiated](UpdateController *self) mutable {
                self->m_checking = false;
                if (updInfo.has_value()) {
                    const QString version = QString::fromStdString(updInfo->TargetFullRelease.Version);
                    const bool alreadyDownloaded = self->m_velopack->downloaded
                        && self->m_availableVersion == version;
                    self->m_velopack->pendingUpdate = std::move(updInfo);
                    self->m_availableVersion = version;
                    self->m_velopack->downloaded = alreadyDownloaded;
                    self->m_statusKind = alreadyDownloaded
                        ? StatusKind::DownloadedReady
                        : StatusKind::UpdateAvailable;
                    self->updateStatusText();
                    Q_EMIT self->stateChanged();
                    if (userInitiated) {
                        Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("info"));
                    }
                } else {
                    self->m_velopack->pendingUpdate.reset();
                    self->m_availableVersion.clear();
                    self->m_velopack->downloaded = false;
                    self->m_statusKind = StatusKind::UpToDate;
                    self->updateStatusText();
                    Q_EMIT self->stateChanged();
                    if (userInitiated) {
                        Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("info"));
                    }
                }
            });
        } catch (const std::exception &ex) {
            const QString errMsg = QString::fromUtf8(ex.what());
            invokeOnMain(guard, [errMsg, userInitiated](UpdateController *self) {
                self->m_checking = false;
                self->m_lastError = errMsg;
                self->m_statusKind = StatusKind::Error;
                self->updateStatusText();
                Q_EMIT self->stateChanged();
                if (userInitiated) {
                    Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("error"));
                }
            });
        } catch (...) {
            invokeOnMain(guard, [userInitiated](UpdateController *self) {
                self->m_checking = false;
                self->m_lastError = self->trStr("updateStatusError", "Failed to check for updates.");
                self->m_statusKind = StatusKind::Error;
                self->updateStatusText();
                Q_EMIT self->stateChanged();
                if (userInitiated) {
                    Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("error"));
                }
            });
        }
    });
#else
    Q_UNUSED(userInitiated)
#endif
}

void UpdateController::downloadAndApplyUpdate() {
#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
    if (!selfUpdateSupported() || m_checking || m_downloading) {
        return;
    }

    m_downloading = true;
    m_downloadProgress = 0;
    m_lastError.clear();
    m_statusKind = StatusKind::Downloading;
    updateStatusText();
    Q_EMIT stateChanged();

    auto guard = m_guard;
    auto cachedInfo = m_velopack->pendingUpdate;

    startDetachedWorker([guard, cachedInfo = std::move(cachedInfo)]() mutable {
        try {
            auto manager = createUpdateManager();

            if (!cachedInfo.has_value()) {
                if (const auto pendingAsset = manager->UpdatePendingRestart(); pendingAsset.has_value()) {
                    manager->WaitExitThenApplyUpdates(*pendingAsset, false, true, {});
                    invokeOnMain(guard, [](UpdateController *self) {
                        self->m_downloading = false;
                        self->m_velopack->downloaded = true;
                        self->m_downloadProgress = 100;
                        self->m_statusKind = StatusKind::Restarting;
                        self->updateStatusText();
                        Q_EMIT self->stateChanged();
                        Q_EMIT self->restartRequested();
                        QCoreApplication::quit();
                    });
                    return;
                }

                cachedInfo = manager->CheckForUpdates();
                if (!cachedInfo.has_value()) {
                    invokeOnMain(guard, [](UpdateController *self) {
                        self->m_downloading = false;
                        self->m_availableVersion.clear();
                        self->m_velopack->downloaded = false;
                        self->m_statusKind = StatusKind::UpToDate;
                        self->updateStatusText();
                        Q_EMIT self->stateChanged();
                    });
                    return;
                }
            }

            ProgressForwarder progressFwd{
                -1,
                [guard](int clamped) {
                    invokeOnMain(guard, [clamped](UpdateController *self) {
                        if (self->m_downloadProgress != clamped) {
                            self->m_downloadProgress = clamped;
                            self->updateStatusText();
                            Q_EMIT self->stateChanged();
                        }
                    });
                },
            };

            manager->DownloadUpdates(*cachedInfo, &forgecueVelopackProgressCallback, &progressFwd);
            manager->WaitExitThenApplyUpdates(*cachedInfo, false, true, {});

            invokeOnMain(guard, [](UpdateController *self) {
                self->m_downloading = false;
                self->m_velopack->downloaded = true;
                self->m_downloadProgress = 100;
                self->m_statusKind = StatusKind::Restarting;
                self->updateStatusText();
                Q_EMIT self->stateChanged();
                Q_EMIT self->restartRequested();
                QCoreApplication::quit();
            });
        } catch (const std::exception &ex) {
            const QString errMsg = QString::fromUtf8(ex.what());
            invokeOnMain(guard, [errMsg](UpdateController *self) {
                self->m_downloading = false;
                self->m_lastError = errMsg;
                self->m_statusKind = StatusKind::Error;
                self->updateStatusText();
                Q_EMIT self->stateChanged();
                Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("error"));
            });
        } catch (...) {
            invokeOnMain(guard, [](UpdateController *self) {
                self->m_downloading = false;
                self->m_lastError = self->trStr("updateDownloadError", "Failed to download update.");
                self->m_statusKind = StatusKind::Error;
                self->updateStatusText();
                Q_EMIT self->stateChanged();
                Q_EMIT self->updateNotificationRequested(self->m_statusText, QStringLiteral("error"));
            });
        }
    });
#endif
}

void UpdateController::runStartupCheck(const QString &policy, bool showNotifications) {
    const QString normalized = policy.trimmed().toLower();
    if (normalized == QStringLiteral("disabled") || !selfUpdateSupported()) {
        return;
    }

#if defined(FORGECUE_ENABLE_VELOPACK) && FORGECUE_ENABLE_VELOPACK
    if (m_checking || m_downloading) {
        return;
    }

    const bool autoDownload = (normalized == QStringLiteral("enabled"));
    m_checking = true;
    m_statusKind = StatusKind::Checking;
    updateStatusText();
    Q_EMIT stateChanged();

    auto guard = m_guard;
    startDetachedWorker([guard, autoDownload, showNotifications]() {
        try {
            auto manager = createUpdateManager();
            auto updInfo = manager->CheckForUpdates();
            if (!updInfo.has_value()) {
                invokeOnMain(guard, [](UpdateController *self) {
                    self->m_checking = false;
                    self->m_velopack->pendingUpdate.reset();
                    self->m_availableVersion.clear();
                    self->m_velopack->downloaded = false;
                    self->m_statusKind = StatusKind::UpToDate;
                    self->updateStatusText();
                    Q_EMIT self->stateChanged();
                });
                return;
            }

            bool downloaded = false;
            if (autoDownload) {
                manager->DownloadUpdates(*updInfo);
                downloaded = true;
            }

            invokeOnMain(
                guard,
                [updInfo = std::move(updInfo), downloaded, showNotifications](UpdateController *self) mutable {
                    const QString version = QString::fromStdString(updInfo->TargetFullRelease.Version);
                    self->m_checking = false;
                    self->m_velopack->pendingUpdate = std::move(updInfo);
                    self->m_availableVersion = version;
                    self->m_velopack->downloaded = downloaded;
                    self->m_statusKind = downloaded
                        ? StatusKind::DownloadedReady
                        : StatusKind::UpdateAvailable;
                    self->updateStatusText();
                    Q_EMIT self->stateChanged();

                    if (showNotifications) {
                        const QString tag = formatVersionTag(version);
                        const QString toast = downloaded
                            ? self->trStr(
                                  "updateToastDownloadedFmt",
                                  "ForgeCue %1 downloaded — restart in Settings → Data & Storage to apply."
                              ).arg(tag)
                            : self->trStr(
                                  "updateToastAvailableFmt",
                                  "ForgeCue %1 is available — update in Settings → Data & Storage."
                              ).arg(tag);
                        Q_EMIT self->updateNotificationRequested(toast, QStringLiteral("info"));
                    }
                }
            );
        } catch (const std::exception &) {
            // Do not spam error notifications during silent background startup checks.
            invokeOnMain(guard, [](UpdateController *self) {
                self->m_checking = false;
                if (self->m_statusKind == StatusKind::Checking) {
                    self->m_statusKind = StatusKind::Idle;
                    self->updateStatusText();
                }
                Q_EMIT self->stateChanged();
            });
        } catch (...) {
            invokeOnMain(guard, [](UpdateController *self) {
                self->m_checking = false;
                if (self->m_statusKind == StatusKind::Checking) {
                    self->m_statusKind = StatusKind::Idle;
                    self->updateStatusText();
                }
                Q_EMIT self->stateChanged();
            });
        }
    });
#else
    Q_UNUSED(showNotifications)
#endif
}

} // namespace forgecue

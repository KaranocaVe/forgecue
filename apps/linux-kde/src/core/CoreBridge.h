#pragma once

#include "AccountListModel.h"
#include "CabiHelpers.h"
#include "ContainerListModel.h"
#include "NotificationListModel.h"
#include "ProviderListModel.h"
#include "platform/I18nHelper.h"

#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

#include <functional>
#include <memory>
#include <mutex>

namespace forgecue {

class I18nHelper;

struct CallbackGuard {
    std::mutex mutex;
    QPointer<class CoreBridge> bridge;
    bool alive = true;
};

class CoreBridge : public QObject {
    Q_OBJECT

    Q_PROPERTY(QString contractVersion READ contractVersion CONSTANT)
    Q_PROPERTY(bool initialized READ isInitialized NOTIFY initializedChanged)
    Q_PROPERTY(bool running READ isRunning NOTIFY runningChanged)

    // Snapshot & sync properties
    Q_PROPERTY(QString status READ status NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isOnline READ isOnline NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isPaused READ isPaused NOTIFY snapshotUpdated)
    Q_PROPERTY(bool isRecovering READ isRecovering NOTIFY snapshotUpdated)
    Q_PROPERTY(bool syncInProgress READ syncInProgress NOTIFY syncProgressChanged)
    Q_PROPERTY(int syncCompletedAccounts READ syncCompletedAccounts NOTIFY syncProgressChanged)
    Q_PROPERTY(int syncTotalAccounts READ syncTotalAccounts NOTIFY syncProgressChanged)
    Q_PROPERTY(int totalCount READ totalCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int unreadCount READ unreadCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int badgeCount READ badgeCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int urgentUnreadCount READ urgentUnreadCount NOTIFY snapshotUpdated)
    Q_PROPERTY(int failedAccountCount READ failedAccountCount NOTIFY snapshotUpdated)
    Q_PROPERTY(QString lastSyncAtIso READ lastSyncAtIso NOTIFY snapshotUpdated)
    Q_PROPERTY(QString lastSyncRelativeTime READ lastSyncRelativeTime NOTIFY lastSyncRelativeTimeChanged)
    Q_PROPERTY(bool compactDensity READ compactDensity WRITE setCompactDensity NOTIFY compactDensityChanged)
    Q_PROPERTY(QString globalError READ globalError NOTIFY snapshotUpdated)
    Q_PROPERTY(bool hasSsoError READ hasSsoError NOTIFY snapshotUpdated)
    Q_PROPERTY(QString actionFailureMessage READ actionFailureMessage NOTIFY snapshotUpdated)

    // Config properties
    Q_PROPERTY(bool configValid READ configValid NOTIFY configChanged)
    Q_PROPERTY(bool configReadOnly READ configReadOnly NOTIFY configChanged)
    Q_PROPERTY(bool configNewerSchema READ configNewerSchema NOTIFY configChanged)
    Q_PROPERTY(QString configError READ configError NOTIFY configChanged)
    Q_PROPERTY(QString configPath READ configPath NOTIFY configChanged)
    Q_PROPERTY(QVariantMap config READ config NOTIFY configChanged)
    Q_PROPERTY(QVariantMap categoryCounts READ categoryCounts NOTIFY snapshotUpdated)

    // Models
    Q_PROPERTY(forgecue::NotificationListModel *notifications READ notifications CONSTANT)
    Q_PROPERTY(forgecue::AccountListModel *accounts READ accounts CONSTANT)
    Q_PROPERTY(forgecue::ProviderListModel *providers READ providers CONSTANT)
    Q_PROPERTY(forgecue::ContainerListModel *containers READ containers CONSTANT)

    // Query & selection state
    Q_PROPERTY(QString activeCategory READ activeCategory WRITE setActiveCategory NOTIFY queryChanged)
    Q_PROPERTY(QString activeAccountId READ activeAccountId WRITE setActiveAccountId NOTIFY queryChanged)
    Q_PROPERTY(QString activeRepository READ activeRepository WRITE setActiveRepository NOTIFY queryChanged)
    Q_PROPERTY(QString searchQuery READ searchQuery WRITE setSearchQuery NOTIFY queryChanged)
    Q_PROPERTY(QString groupBy READ groupBy WRITE setGroupBy NOTIFY queryChanged)
    Q_PROPERTY(QString sortOrder READ sortOrder WRITE setSortOrder NOTIFY queryChanged)
    Q_PROPERTY(bool showRead READ showRead WRITE setShowRead NOTIFY queryChanged)
    Q_PROPERTY(QString selectedCompositeKey READ selectedCompositeKey NOTIFY selectionChanged)
    Q_PROPERTY(QVariantMap selectedNotification READ selectedNotification NOTIFY selectionChanged)

    // Account onboarding state
    Q_PROPERTY(bool accountBusy READ accountBusy NOTIFY accountBusyChanged)
    Q_PROPERTY(bool deviceFlowActive READ deviceFlowActive NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowUserCode READ deviceFlowUserCode NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowVerificationUri READ deviceFlowVerificationUri NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowStatus READ deviceFlowStatus NOTIFY deviceFlowChanged)
    Q_PROPERTY(bool ghCliDiscovering READ ghCliDiscovering NOTIFY ghCliChanged)
    Q_PROPERTY(bool ghCliDiscoveryAttempted READ ghCliDiscoveryAttempted NOTIFY ghCliChanged)
    Q_PROPERTY(QVariantList ghCliAccounts READ ghCliAccounts NOTIFY ghCliChanged)

public:
    explicit CoreBridge(QObject *parent = nullptr);
    ~CoreBridge() override;

    void setI18nHelper(I18nHelper *i18n);
    I18nHelper *i18nHelper() const { return m_i18n.data(); }

    bool initialize(const QJsonObject &engineConfig = {});
    Q_INVOKABLE void start();
    Q_INVOKABLE void shutdown();

    QString contractVersion() const;
    bool isInitialized() const { return m_engine != nullptr; }
    bool isRunning() const;
    QString lastInitError() const { return m_lastInitError; }

    QString status() const { return m_status; }
    bool isOnline() const { return m_isOnline; }
    bool isPaused() const { return m_isPaused; }
    bool isRecovering() const { return m_isRecovering; }
    bool syncInProgress() const { return m_syncInProgress; }
    int syncCompletedAccounts() const { return m_syncCompletedAccounts; }
    int syncTotalAccounts() const { return m_syncTotalAccounts; }
    int totalCount() const { return m_totalCount; }
    int unreadCount() const { return m_unreadCount; }
    int badgeCount() const { return m_badgeCount; }
    int urgentUnreadCount() const { return m_urgentUnreadCount; }
    int failedAccountCount() const { return m_failedAccountCount; }
    QString lastSyncAtIso() const { return m_lastSyncAtIso; }
    QString lastSyncRelativeTime() const;
    bool compactDensity() const { return m_compactDensity; }
    void setCompactDensity(bool compact);
    QString globalError() const { return m_globalError; }
    bool hasSsoError() const { return m_hasSsoError; }
    QString actionFailureMessage() const { return m_actionFailureMessage; }

    bool configValid() const { return m_configValid; }
    bool configReadOnly() const { return m_configReadOnly; }
    bool configNewerSchema() const { return m_configNewerSchema; }
    QString configError() const { return m_configError; }
    QString configPath() const { return m_configPath; }
    QVariantMap config() const { return m_config; }
    QVariantMap categoryCounts() const { return m_categoryCounts; }

    NotificationListModel *notifications() { return &m_notifications; }
    AccountListModel *accounts() { return &m_accounts; }
    ProviderListModel *providers() { return &m_providers; }
    ContainerListModel *containers() { return &m_containers; }

    QString activeCategory() const { return m_activeCategory; }
    void setActiveCategory(const QString &category);

    QString activeAccountId() const { return m_activeAccountId; }
    void setActiveAccountId(const QString &accountId);

    QString activeRepository() const { return m_activeRepository; }
    void setActiveRepository(const QString &repository);

    QString searchQuery() const { return m_searchQuery; }
    void setSearchQuery(const QString &query);

    QString groupBy() const { return m_groupBy; }
    void setGroupBy(const QString &groupBy);

    QString sortOrder() const { return m_sortOrder; }
    void setSortOrder(const QString &sortOrder);

    bool showRead() const { return m_showRead; }
    void setShowRead(bool showRead);

    QString selectedCompositeKey() const { return m_selectedCompositeKey; }
    QVariantMap selectedNotification() const { return m_selectedNotification; }

    bool accountBusy() const { return m_accountBusy; }
    bool deviceFlowActive() const { return m_deviceFlowSession != nullptr; }
    QString deviceFlowUserCode() const { return m_deviceFlowUserCode; }
    QString deviceFlowVerificationUri() const { return m_deviceFlowVerificationUri; }
    QString deviceFlowStatus() const { return m_deviceFlowStatus; }
    bool ghCliDiscovering() const { return m_ghCliDiscovering; }
    bool ghCliDiscoveryAttempted() const { return m_ghCliDiscoveryAttempted; }
    QVariantList ghCliAccounts() const { return m_ghCliAccounts; }

    // Query & selection
    Q_INVOKABLE void selectNotification(const QString &compositeKey);
    Q_INVOKABLE void selectContainer(const QString &accountId, const QString &fullName);
    Q_INVOKABLE void clearFilters();
    Q_INVOKABLE void requeryNotifications();
    Q_INVOKABLE void refreshSnapshotSync();

    // Sync & platform hooks (CoreBridgeActions.cpp)
    Q_INVOKABLE void refresh(bool force = false);
    Q_INVOKABLE void notifySystemSleep();
    Q_INVOKABLE void notifySystemWake();
    Q_INVOKABLE void notifyNetworkChange(bool online);
    Q_INVOKABLE void notifyWindowFocused();

    // Notification actions (CoreBridgeActions.cpp)
    Q_INVOKABLE void markAsRead(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markAsDone(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markBatchAsRead(const QVariantList &items);
    Q_INVOKABLE void markBatchAsDone(const QVariantList &items);
    Q_INVOKABLE void resolveNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void unsubscribeNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void openNotification(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void copyNotificationLink(const QString &accountId, const QString &notificationId);
    Q_INVOKABLE void markRepository(const QString &accountId, const QString &repoFullName, bool asDone);
    Q_INVOKABLE void markAll(bool asDone);

    // Account management (CoreBridgeAccounts.cpp)
    Q_INVOKABLE void addAccountPat(
        const QString &forge,
        const QString &hostname,
        const QString &token,
        const QString &username = {}
    );
    Q_INVOKABLE void addAccountPublic(const QString &forge, const QString &hostname);
    Q_INVOKABLE void startGitHubDeviceFlow(
        const QString &hostname,
        const QString &clientId,
        bool fullScopes
    );
    Q_INVOKABLE void cancelGitHubDeviceFlow();
    Q_INVOKABLE void clearGitHubCliAccounts();
    Q_INVOKABLE void discoverGitHubCliAccounts(const QString &hostname);
    Q_INVOKABLE void addAccountGitHubCli(
        const QString &hostname,
        const QString &identityKind,
        const QString &cliLogin
    );
    Q_INVOKABLE void removeAccount(const QString &accountId);
    Q_INVOKABLE void setPrimaryAccount(const QString &accountId);
    Q_INVOKABLE void setAccountDeliveryPolicy(
        const QString &accountId,
        bool includeInBadge,
        bool notifyOs,
        const QString &minNotifyUrgency
    );
    Q_INVOKABLE void resetAccountDeliveryPolicy(const QString &accountId);
    Q_INVOKABLE void refreshAccountMetadata(const QString &accountId);
    Q_INVOKABLE QVariantMap accountWebUrls(const QString &accountId) const;

    // Configuration & diagnostics (CoreBridgeConfig.cpp)
    Q_INVOKABLE bool patchConfig(const QVariantMap &patchMap);
    Q_INVOKABLE void patchConfigAsync(const QVariantMap &patchMap);
    Q_INVOKABLE void patchConfigFieldAsync(const QString &section, const QString &field, const QVariant &value);
    Q_INVOKABLE bool updateConfig(const QVariantMap &configMap);
    Q_INVOKABLE bool reloadConfig();
    Q_INVOKABLE QVariantMap checkConfigStrict() const;
    Q_INVOKABLE QVariantMap validateSearchToken(const QString &rawToken) const;
    Q_INVOKABLE QVariantMap validateShortcut(const QString &rawShortcut) const;
    Q_INVOKABLE QVariantMap importGitifyConfig(const QString &filePath);
    Q_INVOKABLE bool resetSettings();
    Q_INVOKABLE bool resetConfigFile();
    Q_INVOKABLE void fullReset();

    // Utilities for QML
    Q_INVOKABLE void copyToClipboard(const QString &text) const;
    Q_INVOKABLE void openExternalUrl(const QString &url) const;

Q_SIGNALS:
    void initializedChanged();
    void runningChanged();
    void snapshotUpdated();
    void lastSyncRelativeTimeChanged();
    void configChanged();
    void configPatchCompleted(bool ok, const QString &errorMessage);
    void queryChanged();
    void selectionChanged();
    void syncProgressChanged();
    void accountBusyChanged();
    void deviceFlowChanged();
    void ghCliChanged();
    void compactDensityChanged();

    void engineStarted();
    void engineStopped();
    void syncCompleted(bool ok, const QString &errorMessage);
    void accountAdded(const QVariantMap &account);
    void accountOperationError(const QString &message);
    void newNotificationsArrived(const QVariantList &notifications);
    void notificationsCleared(const QStringList &compositeKeys);
    void toastRequested(const QString &message, const QString &level);
    void openSettingsRequested();

private:
    using AsyncHandler = std::function<void(bool ok, const QByteArray &data, const QByteArray &error)>;

    struct AsyncContext {
        std::shared_ptr<CallbackGuard> guard;
        AsyncHandler handler;
    };

    struct DeviceFlowStartContext {
        std::shared_ptr<CallbackGuard> guard;
        bool isCustomApp = true;
        quint64 generation = 0;
    };

    static void asyncCallbackTrampoline(
        void *userData,
        int32_t ok,
        const char *dataJson,
        const char *errorJson
    );
    static void deviceFlowStartTrampoline(
        void *userData,
        int32_t ok,
        ForgeCueDeviceFlowSession *session,
        const char *infoJson,
        const char *errorJson
    );
    static void eventCallbackTrampoline(void *userData, const char *eventJson);
    static void progressCallbackTrampoline(void *userData, const char *progressJson);
    static void resyncCallbackTrampoline(void *userData, uint64_t latestRevision);
    static void subscriptionDropTrampoline(void *userData);

    void *makeAsyncContext(AsyncHandler handler);
    void handleStateEventJson(const QByteArray &json);
    void handleProgressJson(const QByteArray &json);
    void handleResync(quint64 latestRevision);

    void applySnapshotJson(const QJsonObject &snap);
    void loadProvidersSync();
    void loadConfigSync();
    void applyConfigObject(const QJsonObject &cfgObj, bool emitQueryIfChanged);
    void loadContainersAndFacetsSync();
    void syncSelectedNotification();
    void pollDeviceFlowStep();
    void clearDeviceFlowState(const QString &statusMsg = {});
    void setAccountBusy(bool busy);
    QString trStr(const char *key, const char *fallback) const;

    ForgeCueEngine *m_engine = nullptr;
    ForgeCueSubscription *m_subscription = nullptr;
    std::shared_ptr<CallbackGuard> m_guard;
    QPointer<I18nHelper> m_i18n;
    cabi::OwnedCancelToken m_refreshCancel;
    QString m_lastInitError;

    NotificationListModel m_notifications;
    AccountListModel m_accounts;
    ProviderListModel m_providers;
    ContainerListModel m_containers;

    QString m_status = QStringLiteral("idle");
    bool m_isOnline = true;
    bool m_isPaused = false;
    bool m_isRecovering = false;
    bool m_syncInProgress = false;
    int m_syncCompletedAccounts = 0;
    int m_syncTotalAccounts = 0;
    int m_totalCount = 0;
    int m_unreadCount = 0;
    int m_badgeCount = 0;
    int m_urgentUnreadCount = 0;
    int m_failedAccountCount = 0;
    QString m_lastSyncAtIso;
    bool m_compactDensity = false;
    bool m_inMemoryStorage = false;
    QString m_globalError;
    bool m_hasSsoError = false;
    QString m_actionFailureMessage;

    bool m_configValid = true;
    bool m_configReadOnly = false;
    bool m_configNewerSchema = false;
    QString m_configError;
    QString m_configPath;
    QVariantMap m_config;
    QVariantMap m_categoryCounts;

    QString m_activeCategory = QStringLiteral("all");
    QString m_activeAccountId;
    QString m_activeRepository;
    QString m_searchQuery;
    QString m_groupBy = QStringLiteral("REPOSITORY");
    QString m_sortOrder = QStringLiteral("stabilized");
    bool m_showRead = false;
    bool m_lastConfigFetchRead = false;
    QString m_selectedCompositeKey;
    QVariantMap m_selectedNotification;

    bool m_accountBusy = false;
    quint64 m_deviceFlowGeneration = 0;
    std::shared_ptr<ForgeCueDeviceFlowSession> m_deviceFlowSession;
    cabi::OwnedCancelToken m_deviceFlowCancel;
    QTimer m_deviceFlowPollTimer;
    QTimer m_relativeTimeTimer;
    bool m_deviceFlowCustomApp = true;
    QString m_deviceFlowUserCode;
    QString m_deviceFlowVerificationUri;
    QString m_deviceFlowStatus;

    quint64 m_ghCliGeneration = 0;
    bool m_ghCliDiscovering = false;
    bool m_ghCliDiscoveryAttempted = false;
    QVariantList m_ghCliAccounts;
};

} // namespace forgecue

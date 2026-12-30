#pragma once

#include "AccountListModel.h"
#include "AccountOnboardingController.h"
#include "CabiHelpers.h"
#include "ConfigController.h"
#include "ContainerListModel.h"
#include "CoreBridgeHost.h"
#include "InboxActionsController.h"
#include "NotificationListModel.h"
#include "ProviderListModel.h"
#include "SyncStatusController.h"
#include "platform/I18nHelper.h"

#include <QColor>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

#include <memory>

namespace forgecue {

class CoreBridge : public QObject, private CoreBridgeHost {
    Q_OBJECT

    Q_PROPERTY(QString contractVersion READ contractVersion CONSTANT)
    Q_PROPERTY(bool initialized READ isInitialized NOTIFY initializedChanged)
    Q_PROPERTY(bool running READ isRunning NOTIFY runningChanged)

    // Modular sub-controllers
    Q_PROPERTY(QObject *syncStatus READ syncStatus CONSTANT)
    Q_PROPERTY(QObject *onboarding READ onboarding CONSTANT)
    Q_PROPERTY(QObject *configController READ configController CONSTANT)
    Q_PROPERTY(QObject *actions READ actions CONSTANT)

    // Snapshot & sync properties (forwarded from SyncStatusController)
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

    // Config properties (forwarded from ConfigController)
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

    // Query, selection & in-flight mutation state
    Q_PROPERTY(QString activeCategory READ activeCategory WRITE setActiveCategory NOTIFY queryChanged)
    Q_PROPERTY(QString activeAccountId READ activeAccountId WRITE setActiveAccountId NOTIFY queryChanged)
    Q_PROPERTY(QString activeRepository READ activeRepository WRITE setActiveRepository NOTIFY queryChanged)
    Q_PROPERTY(QString searchQuery READ searchQuery WRITE setSearchQuery NOTIFY queryChanged)
    Q_PROPERTY(QString groupBy READ groupBy WRITE setGroupBy NOTIFY queryChanged)
    Q_PROPERTY(QString sortOrder READ sortOrder WRITE setSortOrder NOTIFY queryChanged)
    Q_PROPERTY(bool showRead READ showRead WRITE setShowRead NOTIFY queryChanged)
    Q_PROPERTY(QString selectedCompositeKey READ selectedCompositeKey NOTIFY selectionChanged)
    Q_PROPERTY(QVariantMap selectedNotification READ selectedNotification NOTIFY selectionChanged)
    Q_PROPERTY(int inFlightRevision READ inFlightRevision NOTIFY inFlightChanged)

    // Account onboarding state (forwarded from AccountOnboardingController)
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

    // Sub-controller accessors
    QObject *syncStatus() { return &m_syncStatus; }
    QObject *onboarding() { return &m_onboarding; }
    QObject *configController() { return &m_configController; }
    QObject *actions() { return &m_actions; }

    // Sync & snapshot getters
    QString status() const { return m_syncStatus.status(); }
    bool isOnline() const { return m_syncStatus.isOnline(); }
    bool isPaused() const { return m_syncStatus.isPaused(); }
    bool isRecovering() const { return m_syncStatus.isRecovering(); }
    bool syncInProgress() const { return m_syncStatus.syncInProgress(); }
    int syncCompletedAccounts() const { return m_syncStatus.syncCompletedAccounts(); }
    int syncTotalAccounts() const { return m_syncStatus.syncTotalAccounts(); }
    int totalCount() const { return m_syncStatus.totalCount(); }
    int unreadCount() const { return m_syncStatus.unreadCount(); }
    int badgeCount() const { return m_syncStatus.badgeCount(); }
    int urgentUnreadCount() const { return m_syncStatus.urgentUnreadCount(); }
    int failedAccountCount() const { return m_syncStatus.failedAccountCount(); }
    QString lastSyncAtIso() const { return m_syncStatus.lastSyncAtIso(); }
    QString lastSyncRelativeTime() const { return m_syncStatus.lastSyncRelativeTime(); }
    bool compactDensity() const { return m_compactDensity; }
    void setCompactDensity(bool compact);
    QString globalError() const { return m_syncStatus.globalError(); }
    bool hasSsoError() const { return m_syncStatus.hasSsoError(); }
    QString actionFailureMessage() const { return m_syncStatus.actionFailureMessage(); }
    QVariantMap categoryCounts() const { return m_syncStatus.categoryCounts(); }

    // Config getters
    bool configValid() const { return m_configController.configValid(); }
    bool configReadOnly() const { return m_configController.configReadOnly(); }
    bool configNewerSchema() const { return m_configController.configNewerSchema(); }
    QString configError() const { return m_configController.configError(); }
    QString configPath() const { return m_configController.configPath(); }
    QVariantMap config() const { return m_configController.config(); }

    // Models
    NotificationListModel *notifications() { return &m_notifications; }
    AccountListModel *accounts() { return &m_accounts; }
    ProviderListModel *providers() { return &m_providers; }
    ContainerListModel *containers() { return &m_containers; }

    // Query & selection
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
    int inFlightRevision() const { return m_actions.inFlightRevision(); }
    Q_INVOKABLE bool isInFlight(const QString &compositeKey) const { return m_actions.isInFlight(compositeKey); }

    // Account onboarding getters
    bool accountBusy() const { return m_onboarding.accountBusy(); }
    bool deviceFlowActive() const { return m_onboarding.deviceFlowActive(); }
    QString deviceFlowUserCode() const { return m_onboarding.deviceFlowUserCode(); }
    QString deviceFlowVerificationUri() const { return m_onboarding.deviceFlowVerificationUri(); }
    QString deviceFlowStatus() const { return m_onboarding.deviceFlowStatus(); }
    bool ghCliDiscovering() const { return m_onboarding.ghCliDiscovering(); }
    bool ghCliDiscoveryAttempted() const { return m_onboarding.ghCliDiscoveryAttempted(); }
    QVariantList ghCliAccounts() const { return m_onboarding.ghCliAccounts(); }

    // Query & selection actions (CoreBridgeQuery.cpp)
    Q_INVOKABLE void selectNotification(const QString &compositeKey);
    Q_INVOKABLE void selectContainer(const QString &accountId, const QString &fullName);
    Q_INVOKABLE void clearFilters() override;
    Q_INVOKABLE void requeryNotifications() override;
    Q_INVOKABLE void refreshSnapshotSync() override;
    Q_INVOKABLE QVariantMap facetCountsFiltered(int unreadOnlyMode) const;

    // Sync & platform hooks (delegated to InboxActionsController)
    Q_INVOKABLE void refresh(bool force = false) { m_actions.refresh(force); }
    Q_INVOKABLE void notifySystemSleep() { m_actions.notifySystemSleep(); }
    Q_INVOKABLE void notifySystemWake() { m_actions.notifySystemWake(); }
    Q_INVOKABLE void notifyNetworkChange(bool online) { m_actions.notifyNetworkChange(online); }
    Q_INVOKABLE void notifyWindowFocused() { m_actions.notifyWindowFocused(); }

    // Notification actions (delegated to InboxActionsController)
    Q_INVOKABLE void markAsRead(const QString &accountId, const QString &notificationId) {
        m_actions.markAsRead(accountId, notificationId);
    }
    Q_INVOKABLE void markAsDone(const QString &accountId, const QString &notificationId) {
        m_actions.markAsDone(accountId, notificationId);
    }
    Q_INVOKABLE void markBatchAsRead(const QVariantList &items) { m_actions.markBatchAsRead(items); }
    Q_INVOKABLE void markBatchAsDone(const QVariantList &items) { m_actions.markBatchAsDone(items); }
    Q_INVOKABLE void resolveNotification(const QString &accountId, const QString &notificationId) {
        m_actions.resolveNotification(accountId, notificationId);
    }
    Q_INVOKABLE void unsubscribeNotification(const QString &accountId, const QString &notificationId) {
        m_actions.unsubscribeNotification(accountId, notificationId);
    }
    Q_INVOKABLE void openNotification(const QString &accountId, const QString &notificationId) {
        m_actions.openNotification(accountId, notificationId);
    }
    Q_INVOKABLE void copyNotificationLink(const QString &accountId, const QString &notificationId) {
        m_actions.copyNotificationLink(accountId, notificationId);
    }
    Q_INVOKABLE void markRepository(const QString &accountId, const QString &repoFullName, bool asDone) {
        m_actions.markRepository(accountId, repoFullName, asDone);
    }
    Q_INVOKABLE void markAll(bool asDone) { m_actions.markAll(asDone); }

    // Account management (delegated to AccountOnboardingController)
    Q_INVOKABLE void addAccountPat(
        const QString &forge,
        const QString &hostname,
        const QString &token,
        const QString &username = {}
    ) {
        m_onboarding.addAccountPat(forge, hostname, token, username);
    }
    Q_INVOKABLE void addAccountPublic(const QString &forge, const QString &hostname) {
        m_onboarding.addAccountPublic(forge, hostname);
    }
    Q_INVOKABLE void startGitHubDeviceFlow(
        const QString &hostname,
        const QString &clientId,
        bool fullScopes
    ) {
        m_onboarding.startGitHubDeviceFlow(hostname, clientId, fullScopes);
    }
    Q_INVOKABLE void cancelGitHubDeviceFlow() { m_onboarding.cancelGitHubDeviceFlow(); }
    Q_INVOKABLE void clearGitHubCliAccounts() { m_onboarding.clearGitHubCliAccounts(); }
    Q_INVOKABLE void discoverGitHubCliAccounts(const QString &hostname) {
        m_onboarding.discoverGitHubCliAccounts(hostname);
    }
    Q_INVOKABLE void addAccountGitHubCli(
        const QString &hostname,
        const QString &identityKind,
        const QString &cliLogin
    ) {
        m_onboarding.addAccountGitHubCli(hostname, identityKind, cliLogin);
    }
    Q_INVOKABLE void removeAccount(const QString &accountId) { m_onboarding.removeAccount(accountId); }
    Q_INVOKABLE void setPrimaryAccount(const QString &accountId) { m_onboarding.setPrimaryAccount(accountId); }
    Q_INVOKABLE void setAccountDeliveryPolicy(
        const QString &accountId,
        bool includeInBadge,
        bool notifyOs,
        const QString &minNotifyUrgency
    ) {
        m_onboarding.setAccountDeliveryPolicy(accountId, includeInBadge, notifyOs, minNotifyUrgency);
    }
    Q_INVOKABLE void resetAccountDeliveryPolicy(const QString &accountId) {
        m_onboarding.resetAccountDeliveryPolicy(accountId);
    }
    Q_INVOKABLE void refreshAccountMetadata(const QString &accountId) {
        m_onboarding.refreshAccountMetadata(accountId);
    }
    Q_INVOKABLE QVariantMap accountWebUrls(const QString &accountId) const {
        return m_onboarding.accountWebUrls(accountId);
    }

    // Configuration & diagnostics (delegated to ConfigController)
    Q_INVOKABLE bool patchConfig(const QVariantMap &patchMap) { return m_configController.patchConfig(patchMap); }
    Q_INVOKABLE void patchConfigAsync(const QVariantMap &patchMap) { m_configController.patchConfigAsync(patchMap); }
    Q_INVOKABLE void patchConfigFieldAsync(const QString &section, const QString &field, const QVariant &value) {
        m_configController.patchConfigFieldAsync(section, field, value);
    }
    Q_INVOKABLE bool updateConfig(const QVariantMap &configMap) { return m_configController.updateConfig(configMap); }
    Q_INVOKABLE void reloadConfig() { m_configController.reloadConfig(); }
    Q_INVOKABLE QVariantMap checkConfigStrict() const { return m_configController.checkConfigStrict(); }
    Q_INVOKABLE QVariantMap validateSearchToken(const QString &rawToken) const {
        return m_configController.validateSearchToken(rawToken);
    }
    Q_INVOKABLE QVariantMap parseFilterTokenList(const QString &input) const {
        return m_configController.parseFilterTokenList(input);
    }
    Q_INVOKABLE QVariantMap validateShortcut(const QString &rawShortcut) const {
        return m_configController.validateShortcut(rawShortcut);
    }
    Q_INVOKABLE void importGitifyConfig(const QString &filePath) { m_configController.importGitifyConfig(filePath); }
    Q_INVOKABLE void resetSettings() { m_configController.resetSettings(); }
    Q_INVOKABLE void resetConfigFile() { m_configController.resetConfigFile(); }
    Q_INVOKABLE void fullReset() { m_configController.fullReset(); }

    // Bridge 0.8.0 pure presentation & batch helpers for QML
    Q_INVOKABLE QVariantMap classifyBatchDone(const QVariantList &items) const {
        return m_actions.classifyBatchDone(items);
    }
    Q_INVOKABLE bool isNetworkHostLabel(const QString &label) const;
    Q_INVOKABLE int avatarPaletteIndex(const QString &seed, int paletteLen) const;
    Q_INVOKABLE QVariantMap wcagAdjustedLabelRgb(const QString &hex, bool isDark) const;
    Q_INVOKABLE QString semanticTone(
        const QString &kind,
        const QString &value,
        const QString &subjectType = {}
    ) const;

    // Utilities for QML
    Q_INVOKABLE void copyToClipboard(const QString &text) const override;
    Q_INVOKABLE void openExternalUrl(const QString &url) const;

Q_SIGNALS:
    void initializedChanged();
    void runningChanged();
    void snapshotUpdated();
    void lastSyncRelativeTimeChanged();
    void configChanged();
    void configPatchCompleted(bool ok, const QString &errorMessage);
    void configReloadCompleted(bool ok, const QString &errorMessage);
    void gitifyImportCompleted(bool ok, const QStringList &warnings, const QString &errorMessage);
    void configResetCompleted(bool ok, const QString &kind, const QString &errorMessage);
    void queryChanged();
    void selectionChanged();
    void inFlightChanged();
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
    struct AsyncContext {
        std::shared_ptr<CallbackGuard> guard;
        AsyncHandler handler;
    };

    static void asyncCallbackTrampoline(
        void *userData,
        int32_t ok,
        const char *dataJson,
        const char *errorJson
    );
    static void eventCallbackTrampoline(void *userData, const char *eventJson);
    static void progressCallbackTrampoline(void *userData, const char *progressJson);
    static void resyncCallbackTrampoline(void *userData, uint64_t latestRevision);
    static void subscriptionDropTrampoline(void *userData);

    // CoreBridgeHost implementation
    ForgeCueEngine *engine() const override { return m_engine; }
    I18nHelper *i18n() const override { return m_i18n.data(); }
    std::shared_ptr<CallbackGuard> callbackGuard() const override { return m_guard; }
    void *makeAsyncContext(AsyncHandler handler) override;
    ForgeCueAsyncCallback asyncTrampoline() const override { return &CoreBridge::asyncCallbackTrampoline; }
    void applySnapshotJson(const QJsonObject &snap) override;
    void loadConfigSync() override { m_configController.loadConfigSync(); }
    void reloadFacetsSync() override;
    void onAccountRemoved(const QString &accountId) override;
    void setInFlightKeys(const QSet<QString> &keys) override;
    void emitToast(const QString &message, const QString &level) override {
        Q_EMIT toastRequested(message, level);
    }
    QString trStr(const char *key, const char *fallback) const override;
    QString localizeError(
        const QString &kind,
        const QString &fallback,
        bool ssoRequired = false
    ) const override;

    void handleStateEventJson(const QByteArray &json);
    void handleProgressJson(const QByteArray &json);
    void handleResync(quint64 latestRevision);
    void loadProvidersSync();
    void loadContainersAndFacetsSync();
    void syncSelectedNotification();
    bool isUnreadOnlyMode() const;

    ForgeCueEngine *m_engine = nullptr;
    ForgeCueSubscription *m_subscription = nullptr;
    std::shared_ptr<CallbackGuard> m_guard;
    QPointer<I18nHelper> m_i18n;
    QString m_lastInitError;

    NotificationListModel m_notifications;
    AccountListModel m_accounts;
    ProviderListModel m_providers;
    ContainerListModel m_containers;

    SyncStatusController m_syncStatus;
    AccountOnboardingController m_onboarding;
    ConfigController m_configController;
    InboxActionsController m_actions;

    bool m_compactDensity = false;
    bool m_inMemoryStorage = false;

    QString m_activeCategory = QStringLiteral("all");
    QString m_activeAccountId;
    QString m_activeRepository;
    QString m_searchQuery;
    QString m_groupBy = QStringLiteral("REPOSITORY");
    QString m_sortOrder = QStringLiteral("stabilized");
    bool m_showRead = false;
    QString m_selectedCompositeKey;
    QVariantMap m_selectedNotification;

    QTimer m_relativeTimeTimer;
};

} // namespace forgecue

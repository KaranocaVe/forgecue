#pragma once

#include "CoreBridgeHost.h"

#include <QObject>
#include <QPointer>
#include <QString>
#include <QTimer>
#include <QVariantList>
#include <QVariantMap>

#include <memory>

namespace forgecue {

class AccountOnboardingController : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool accountBusy READ accountBusy NOTIFY accountBusyChanged)
    Q_PROPERTY(bool deviceFlowActive READ deviceFlowActive NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowUserCode READ deviceFlowUserCode NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowVerificationUri READ deviceFlowVerificationUri NOTIFY deviceFlowChanged)
    Q_PROPERTY(QString deviceFlowStatus READ deviceFlowStatus NOTIFY deviceFlowChanged)
    Q_PROPERTY(bool ghCliDiscovering READ ghCliDiscovering NOTIFY ghCliChanged)
    Q_PROPERTY(bool ghCliDiscoveryAttempted READ ghCliDiscoveryAttempted NOTIFY ghCliChanged)
    Q_PROPERTY(QVariantList ghCliAccounts READ ghCliAccounts NOTIFY ghCliChanged)

public:
    explicit AccountOnboardingController(CoreBridgeHost *host, QObject *parent = nullptr);
    ~AccountOnboardingController() override;

    bool accountBusy() const { return m_accountBusy; }
    bool deviceFlowActive() const { return m_deviceFlowSession != nullptr; }
    QString deviceFlowUserCode() const { return m_deviceFlowUserCode; }
    QString deviceFlowVerificationUri() const { return m_deviceFlowVerificationUri; }
    QString deviceFlowStatus() const { return m_deviceFlowStatus; }
    bool ghCliDiscovering() const { return m_ghCliDiscovering; }
    bool ghCliDiscoveryAttempted() const { return m_ghCliDiscoveryAttempted; }
    QVariantList ghCliAccounts() const { return m_ghCliAccounts; }

    void cancelAll();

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

Q_SIGNALS:
    void accountBusyChanged();
    void deviceFlowChanged();
    void ghCliChanged();
    void accountAdded(const QVariantMap &account);
    void accountOperationError(const QString &message);

private:
    struct DeviceFlowStartContext {
        std::shared_ptr<CallbackGuard> guard;
        QPointer<AccountOnboardingController> controller;
        bool isCustomApp = true;
        quint64 generation = 0;
    };

    static void deviceFlowStartTrampoline(
        void *userData,
        int32_t ok,
        ForgeCueDeviceFlowSession *session,
        const char *infoJson,
        const char *errorJson
    );

    void pollDeviceFlowStep();
    void clearDeviceFlowState(const QString &statusMsg = {});
    void setAccountBusy(bool busy);

    CoreBridgeHost *m_host = nullptr;

    bool m_accountBusy = false;
    quint64 m_deviceFlowGeneration = 0;
    std::shared_ptr<ForgeCueDeviceFlowSession> m_deviceFlowSession;
    cabi::OwnedCancelToken m_deviceFlowCancel;
    QTimer m_deviceFlowPollTimer;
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

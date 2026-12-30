#pragma once

#include "CoreBridgeHost.h"

#include <QJsonObject>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariant>
#include <QVariantMap>

namespace forgecue {

class ConfigController : public QObject {
    Q_OBJECT

    Q_PROPERTY(bool configValid READ configValid NOTIFY configChanged)
    Q_PROPERTY(bool configReadOnly READ configReadOnly NOTIFY configChanged)
    Q_PROPERTY(bool configNewerSchema READ configNewerSchema NOTIFY configChanged)
    Q_PROPERTY(QString configError READ configError NOTIFY configChanged)
    Q_PROPERTY(QString configPath READ configPath NOTIFY configChanged)
    Q_PROPERTY(QVariantMap config READ config NOTIFY configChanged)

public:
    explicit ConfigController(CoreBridgeHost *host, QObject *parent = nullptr);

    bool configValid() const { return m_configValid; }
    bool configReadOnly() const { return m_configReadOnly; }
    bool configNewerSchema() const { return m_configNewerSchema; }
    QString configError() const { return m_configError; }
    QString configPath() const { return m_configPath; }
    QVariantMap config() const { return m_config; }

    bool delayNotificationState() const;

    void loadConfigSync();
    void applyConfigStatus(const QJsonObject &cfgStatus);
    void applyConfigObject(const QJsonObject &cfgObj, bool emitQueryIfChanged);

    Q_INVOKABLE bool patchConfig(const QVariantMap &patchMap);
    Q_INVOKABLE void patchConfigAsync(const QVariantMap &patchMap);
    Q_INVOKABLE void patchConfigFieldAsync(const QString &section, const QString &field, const QVariant &value);
    Q_INVOKABLE bool updateConfig(const QVariantMap &configMap);
    Q_INVOKABLE void reloadConfig();
    Q_INVOKABLE QVariantMap checkConfigStrict() const;
    Q_INVOKABLE QVariantMap validateSearchToken(const QString &rawToken) const;
    Q_INVOKABLE QVariantMap parseFilterTokenList(const QString &input) const;
    Q_INVOKABLE QVariantMap validateShortcut(const QString &rawShortcut) const;
    Q_INVOKABLE void importGitifyConfig(const QString &filePath);
    Q_INVOKABLE void resetSettings();
    Q_INVOKABLE void resetConfigFile();
    Q_INVOKABLE void fullReset();

Q_SIGNALS:
    void configChanged();
    void configPatchCompleted(bool ok, const QString &errorMessage);
    void configReloadCompleted(bool ok, const QString &errorMessage);
    void gitifyImportCompleted(bool ok, const QStringList &warnings, const QString &errorMessage);
    void configResetCompleted(bool ok, const QString &kind, const QString &errorMessage);
    void queryPreferencesUpdated(
        const QString &groupBy,
        bool fetchReadChanged,
        bool fetchRead,
        bool delayStateChanged,
        bool emitQuerySignal
    );

private:
    CoreBridgeHost *m_host = nullptr;

    bool m_configValid = true;
    bool m_configReadOnly = false;
    bool m_configNewerSchema = false;
    QString m_configError;
    QString m_configPath;
    QVariantMap m_config;
    bool m_lastConfigFetchRead = false;
    bool m_lastConfigDelayState = false;
};

} // namespace forgecue

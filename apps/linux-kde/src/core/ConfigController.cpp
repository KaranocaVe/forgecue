#include "ConfigController.h"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QMetaType>

namespace forgecue {

namespace {

QJsonValue variantToPatchJsonValue(const QVariant &v) {
    if (!v.isValid() || v.isNull() || v.metaType().id() == QMetaType::Nullptr) {
        return QJsonValue(QJsonValue::Null);
    }
    if (v.metaType().id() == QMetaType::QVariantMap) {
        QJsonObject obj;
        const QVariantMap map = v.toMap();
        for (auto it = map.cbegin(); it != map.cend(); ++it) {
            obj.insert(it.key(), variantToPatchJsonValue(it.value()));
        }
        return obj;
    }
    if (v.metaType().id() == QMetaType::QVariantList) {
        QJsonArray arr;
        const QVariantList list = v.toList();
        for (const QVariant &item : list) {
            arr.append(variantToPatchJsonValue(item));
        }
        return arr;
    }
    if (v.metaType().id() == QMetaType::QStringList) {
        return QJsonArray::fromStringList(v.toStringList());
    }
    return QJsonValue::fromVariant(v);
}

QJsonObject variantMapToPatchJsonObject(const QVariantMap &map) {
    QJsonObject obj;
    for (auto it = map.cbegin(); it != map.cend(); ++it) {
        obj.insert(it.key(), variantToPatchJsonValue(it.value()));
    }
    return obj;
}

} // namespace

ConfigController::ConfigController(CoreBridgeHost *host, QObject *parent)
    : QObject(parent)
    , m_host(host) {}

bool ConfigController::delayNotificationState() const {
    return m_config.value(QStringLiteral("settings"))
        .toMap()
        .value(QStringLiteral("delayNotificationState"), false)
        .toBool();
}

void ConfigController::applyConfigStatus(const QJsonObject &cfgStatus) {
    if (cfgStatus.isEmpty()) {
        return;
    }
    const bool nextValid = cfgStatus.value(QStringLiteral("valid")).toBool(true);
    const bool nextReadOnly = cfgStatus.value(QStringLiteral("readOnly")).toBool(false);
    const bool nextNewer = cfgStatus.value(QStringLiteral("newerSchema")).toBool(false);
    const QString nextErr = cfgStatus.value(QStringLiteral("error")).toString();
    const QString nextPath = cfgStatus.value(QStringLiteral("path")).toString();

    if (nextValid != m_configValid || nextReadOnly != m_configReadOnly
        || nextNewer != m_configNewerSchema || nextErr != m_configError
        || (!nextPath.isEmpty() && nextPath != m_configPath)) {
        m_configValid = nextValid;
        m_configReadOnly = nextReadOnly;
        m_configNewerSchema = nextNewer;
        m_configError = nextErr;
        if (!nextPath.isEmpty()) {
            m_configPath = nextPath;
        }
        Q_EMIT configChanged();
    }
}

void ConfigController::applyConfigObject(const QJsonObject &cfgObj, bool emitQueryIfChanged) {
    m_config = cfgObj.toVariantMap();

    const auto ui = m_config.value(QStringLiteral("ui")).toMap();
    const QString cfgGroupBy = ui.value(QStringLiteral("groupBy")).toString();

    const auto settings = m_config.value(QStringLiteral("settings")).toMap();
    const bool cfgFetchRead = settings.value(QStringLiteral("fetchReadNotifications"), false).toBool();
    const bool cfgDelayState = settings.value(QStringLiteral("delayNotificationState"), false).toBool();

    const bool fetchReadChanged = (cfgFetchRead != m_lastConfigFetchRead);
    const bool delayStateChanged = (cfgDelayState != m_lastConfigDelayState);
    m_lastConfigFetchRead = cfgFetchRead;
    m_lastConfigDelayState = cfgDelayState;

    Q_EMIT queryPreferencesUpdated(
        cfgGroupBy,
        fetchReadChanged,
        cfgFetchRead,
        delayStateChanged,
        emitQueryIfChanged
    );
}

void ConfigController::loadConfigSync() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    const auto cfgRes = cabi::takeJsonResult(forgecue_engine_get_config(eng));
    if (cfgRes.ok && cfgRes.document().isObject()) {
        applyConfigObject(cfgRes.document().object(), true);
    }
    const auto pathRes = cabi::takeJsonResult(forgecue_engine_config_path(eng));
    if (pathRes.ok) {
        const QString parsedPath = cabi::parseJsonStringValue(pathRes.data);
        if (!parsedPath.isEmpty()) {
            m_configPath = parsedPath;
        }
    }
    Q_EMIT configChanged();
}

bool ConfigController::patchConfig(const QVariantMap &patchMap) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return false;
    }
    const QByteArray json = cabi::toCompactJson(variantMapToPatchJsonObject(patchMap));
    const auto res = cabi::takeJsonResult(
        forgecue_engine_patch_config_json(eng, json.constData())
    );
    if (!res.ok) {
        m_host->emitToast(
            m_host->localizeError(res.error.effectiveKind(), res.error.message, res.error.ssoRequired),
            QStringLiteral("error")
        );
        return false;
    }
    if (res.document().isObject()) {
        applyConfigObject(res.document().object(), true);
    }
    Q_EMIT configChanged();
    m_host->reloadFacetsSync();
    m_host->requeryNotifications();
    return true;
}

void ConfigController::patchConfigAsync(const QVariantMap &patchMap) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    const QByteArray json = cabi::toCompactJson(variantMapToPatchJsonObject(patchMap));
    forgecue_engine_patch_config_json_async(
        eng,
        json.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                m_host->emitToast(msg, QStringLiteral("error"));
                // Reload authoritative config so controls snap back cleanly on validation rejection
                loadConfigSync();
                Q_EMIT configPatchCompleted(false, msg);
                return;
            }
            const auto doc = QJsonDocument::fromJson(data);
            if (doc.isObject()) {
                applyConfigObject(doc.object(), true);
            }
            Q_EMIT configChanged();
            m_host->reloadFacetsSync();
            m_host->requeryNotifications();
            Q_EMIT configPatchCompleted(true, {});
        })
    );
}

void ConfigController::patchConfigFieldAsync(const QString &section, const QString &field, const QVariant &value) {
    if (section.isEmpty() || field.isEmpty()) {
        return;
    }
    QVariantMap inner;
    inner.insert(field, value);
    QVariantMap patch;
    patch.insert(section, inner);
    patchConfigAsync(patch);
}

bool ConfigController::updateConfig(const QVariantMap &configMap) {
    // Route through RFC 7396 merge patch so unknown forward-compatible keys on disk are preserved.
    return patchConfig(configMap);
}

void ConfigController::reloadConfig() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        Q_EMIT configReloadCompleted(
            false,
            m_host->trStr("errEngineNotInitialized", "Engine not initialized")
        );
        return;
    }
    forgecue_engine_reload_config_async(
        eng,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                m_host->emitToast(msg, QStringLiteral("error"));
                Q_EMIT configReloadCompleted(false, msg);
                return;
            }
            loadConfigSync();
            m_host->refreshSnapshotSync();
            Q_EMIT configReloadCompleted(true, {});
        })
    );
}

QVariantMap ConfigController::checkConfigStrict() const {
    QVariantMap out;
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        out.insert(QStringLiteral("valid"), false);
        out.insert(QStringLiteral("error"), m_host->trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_config_check(eng));
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    out.insert(QStringLiteral("valid"), false);
    out.insert(
        QStringLiteral("error"),
        m_host->localizeError(res.error.effectiveKind(), res.error.message, res.error.ssoRequired)
    );
    return out;
}

QVariantMap ConfigController::validateSearchToken(const QString &rawToken) const {
    QVariantMap out;
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), m_host->trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const QByteArray token = rawToken.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_validate_search_token(eng, token.constData())
    );
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok) {
        const QString canonical = cabi::parseJsonStringValue(res.data);
        out.insert(QStringLiteral("canonical"), canonical.isEmpty() ? rawToken.trimmed() : canonical);
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
    }
    return out;
}

QVariantMap ConfigController::parseFilterTokenList(const QString &input) const {
    QVariantMap out;
    const QByteArray raw = input.toUtf8();
    const auto res = cabi::takeJsonResult(forgecue_parse_filter_token_list(raw.constData()));
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok && res.document().isArray()) {
        QStringList tokens;
        const auto arr = res.document().array();
        tokens.reserve(arr.size());
        for (const auto &v : arr) {
            if (v.isString()) {
                tokens.append(v.toString());
            }
        }
        out.insert(QStringLiteral("tokens"), tokens);
    } else {
        out.insert(QStringLiteral("tokens"), QStringList{});
        out.insert(
            QStringLiteral("error"),
            res.error.message.isEmpty()
                ? m_host->trStr("invalidSearchToken", "Invalid search token")
                : res.error.message
        );
    }
    return out;
}

QVariantMap ConfigController::validateShortcut(const QString &rawShortcut) const {
    QVariantMap out;
    const QByteArray raw = rawShortcut.toUtf8();
    const auto res = cabi::takeJsonResult(forgecue_validate_shortcut(raw.constData()));
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok && res.document().isObject()) {
        const auto obj = res.document().object();
        out.insert(QStringLiteral("canonical"), obj.value(QStringLiteral("canonical")).toString());
        out.insert(QStringLiteral("hasCommandOrControl"), obj.value(QStringLiteral("hasCommandOrControl")).toBool());
        out.insert(QStringLiteral("hasControl"), obj.value(QStringLiteral("hasControl")).toBool());
        out.insert(QStringLiteral("hasShift"), obj.value(QStringLiteral("hasShift")).toBool());
        out.insert(QStringLiteral("hasAlt"), obj.value(QStringLiteral("hasAlt")).toBool());
        out.insert(QStringLiteral("key"), obj.value(QStringLiteral("key")).toString());
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
    }
    return out;
}

void ConfigController::importGitifyConfig(const QString &filePath) {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        const QString err = m_host->trStr("errEngineNotInitialized", "Engine not initialized");
        Q_EMIT gitifyImportCompleted(false, {}, err);
        return;
    }
    const QByteArray path = filePath.toUtf8();
    forgecue_engine_import_gitify_config_async(
        eng,
        path.constData(),
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                m_host->emitToast(msg, QStringLiteral("error"));
                Q_EMIT gitifyImportCompleted(false, {}, msg);
                return;
            }
            QStringList warnings;
            const auto doc = QJsonDocument::fromJson(data);
            if (doc.isArray()) {
                for (const auto &v : doc.array()) {
                    warnings.append(v.toString());
                }
            }
            loadConfigSync();
            m_host->refreshSnapshotSync();
            m_host->emitToast(
                m_host->trStr("toastImportedGitify", "Imported Gitify configuration"),
                QStringLiteral("info")
            );
            Q_EMIT gitifyImportCompleted(true, warnings, {});
        })
    );
}

void ConfigController::resetSettings() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        Q_EMIT configResetCompleted(
            false,
            QStringLiteral("settings"),
            m_host->trStr("errEngineNotInitialized", "Engine not initialized")
        );
        return;
    }
    forgecue_engine_reset_settings_async(
        eng,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                m_host->emitToast(msg, QStringLiteral("error"));
                Q_EMIT configResetCompleted(false, QStringLiteral("settings"), msg);
                return;
            }
            loadConfigSync();
            m_host->refreshSnapshotSync();
            m_host->emitToast(
                m_host->trStr("toastSettingsReset", "Settings reset to defaults"),
                QStringLiteral("info")
            );
            Q_EMIT configResetCompleted(true, QStringLiteral("settings"), {});
        })
    );
}

void ConfigController::resetConfigFile() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        Q_EMIT configResetCompleted(
            false,
            QStringLiteral("config_file"),
            m_host->trStr("errEngineNotInitialized", "Engine not initialized")
        );
        return;
    }
    forgecue_engine_reset_config_file_async(
        eng,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                const QString msg = m_host->localizeError(
                    parsed.effectiveKind(),
                    parsed.message,
                    parsed.ssoRequired
                );
                m_host->emitToast(msg, QStringLiteral("error"));
                Q_EMIT configResetCompleted(false, QStringLiteral("config_file"), msg);
                return;
            }
            loadConfigSync();
            m_host->refreshSnapshotSync();
            m_host->emitToast(
                m_host->trStr("toastConfigFileReset", "Configuration file reset"),
                QStringLiteral("info")
            );
            Q_EMIT configResetCompleted(true, QStringLiteral("config_file"), {});
        })
    );
}

void ConfigController::fullReset() {
    ForgeCueEngine *eng = m_host->engine();
    if (eng == nullptr) {
        return;
    }
    forgecue_engine_full_reset(
        eng,
        m_host->asyncTrampoline(),
        m_host->makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (ok) {
                m_host->clearFilters();
                loadConfigSync();
                m_host->refreshSnapshotSync();
                m_host->emitToast(
                    m_host->trStr("toastFullResetDone", "ForgeCue reset completed"),
                    QStringLiteral("info")
                );
            } else {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                m_host->emitToast(
                    m_host->localizeError(parsed.effectiveKind(), parsed.message, parsed.ssoRequired),
                    QStringLiteral("error")
                );
            }
        })
    );
}

} // namespace forgecue

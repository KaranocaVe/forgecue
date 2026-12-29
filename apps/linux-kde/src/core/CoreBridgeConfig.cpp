#include "CoreBridge.h"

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

void CoreBridge::applyConfigObject(const QJsonObject &cfgObj, bool emitQueryIfChanged) {
    m_config = cfgObj.toVariantMap();

    bool queryChangedFlag = false;
    const auto ui = m_config.value(QStringLiteral("ui")).toMap();
    const QString cfgGroupBy = ui.value(QStringLiteral("groupBy")).toString();
    if (!cfgGroupBy.isEmpty() && cfgGroupBy != m_groupBy) {
        m_groupBy = cfgGroupBy;
        queryChangedFlag = true;
    }

    const auto settings = m_config.value(QStringLiteral("settings")).toMap();
    const bool cfgFetchRead = settings.value(QStringLiteral("fetchReadNotifications"), false).toBool();
    if (cfgFetchRead != m_lastConfigFetchRead) {
        m_lastConfigFetchRead = cfgFetchRead;
        if (m_showRead != cfgFetchRead) {
            m_showRead = cfgFetchRead;
            queryChangedFlag = true;
        }
    }

    if (emitQueryIfChanged && queryChangedFlag) {
        Q_EMIT queryChanged();
    }
}

void CoreBridge::loadConfigSync() {
    if (m_engine == nullptr) {
        return;
    }
    const auto cfgRes = cabi::takeJsonResult(forgecue_engine_get_config(m_engine));
    if (cfgRes.ok && cfgRes.document().isObject()) {
        applyConfigObject(cfgRes.document().object(), true);
    }
    const auto pathRes = cabi::takeJsonResult(forgecue_engine_config_path(m_engine));
    if (pathRes.ok) {
        const auto doc = pathRes.document();
        // JSON string value returned by serde_json
        if (doc.isNull() && !pathRes.data.isEmpty()) {
            const auto wrapped = QJsonDocument::fromJson(QByteArrayLiteral("[") + pathRes.data + QByteArrayLiteral("]"));
            if (wrapped.isArray() && !wrapped.array().isEmpty()) {
                m_configPath = wrapped.array().first().toString();
            }
        }
    }
    Q_EMIT configChanged();
}

bool CoreBridge::patchConfig(const QVariantMap &patchMap) {
    if (m_engine == nullptr) {
        return false;
    }
    const QByteArray json = cabi::toCompactJson(variantMapToPatchJsonObject(patchMap));
    const auto res = cabi::takeJsonResult(
        forgecue_engine_patch_config_json(m_engine, json.constData())
    );
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    if (res.document().isObject()) {
        applyConfigObject(res.document().object(), true);
    }
    Q_EMIT configChanged();
    requeryNotifications();
    return true;
}

void CoreBridge::patchConfigAsync(const QVariantMap &patchMap) {
    if (m_engine == nullptr) {
        return;
    }
    const QByteArray json = cabi::toCompactJson(variantMapToPatchJsonObject(patchMap));
    forgecue_engine_patch_config_json_async(
        m_engine,
        json.constData(),
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &data, const QByteArray &err) {
            if (!ok) {
                const auto parsed = cabi::ParsedError::fromJsonBytes(err);
                Q_EMIT toastRequested(parsed.message, QStringLiteral("error"));
                // Reload authoritative config so controls snap back cleanly on validation rejection
                loadConfigSync();
                Q_EMIT configPatchCompleted(false, parsed.message);
                return;
            }
            const auto doc = QJsonDocument::fromJson(data);
            if (doc.isObject()) {
                applyConfigObject(doc.object(), true);
            }
            Q_EMIT configChanged();
            requeryNotifications();
            Q_EMIT configPatchCompleted(true, {});
        })
    );
}

void CoreBridge::patchConfigFieldAsync(const QString &section, const QString &field, const QVariant &value) {
    if (section.isEmpty() || field.isEmpty()) {
        return;
    }
    QVariantMap inner;
    inner.insert(field, value);
    QVariantMap patch;
    patch.insert(section, inner);
    patchConfigAsync(patch);
}

bool CoreBridge::updateConfig(const QVariantMap &configMap) {
    // Route through RFC 7396 merge patch so unknown forward-compatible keys on disk are preserved.
    return patchConfig(configMap);
}

bool CoreBridge::reloadConfig() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reload_config(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    return true;
}

QVariantMap CoreBridge::checkConfigStrict() const {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("valid"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_config_check(m_engine));
    if (res.ok && res.document().isObject()) {
        return res.document().object().toVariantMap();
    }
    out.insert(QStringLiteral("valid"), false);
    out.insert(QStringLiteral("error"), res.error.message);
    return out;
}

QVariantMap CoreBridge::validateSearchToken(const QString &rawToken) const {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const QByteArray token = rawToken.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_validate_search_token(m_engine, token.constData())
    );
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok) {
        const auto wrapped = QJsonDocument::fromJson(QByteArrayLiteral("[") + res.data + QByteArrayLiteral("]"));
        const QString canonical = wrapped.isArray() && !wrapped.array().isEmpty()
            ? wrapped.array().first().toString()
            : rawToken.trimmed();
        out.insert(QStringLiteral("canonical"), canonical);
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
    }
    return out;
}

QVariantMap CoreBridge::validateShortcut(const QString &rawShortcut) const {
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

QVariantMap CoreBridge::importGitifyConfig(const QString &filePath) {
    QVariantMap out;
    if (m_engine == nullptr) {
        out.insert(QStringLiteral("ok"), false);
        out.insert(QStringLiteral("error"), trStr("errEngineNotInitialized", "Engine not initialized"));
        return out;
    }
    const QByteArray path = filePath.toUtf8();
    const auto res = cabi::takeJsonResult(
        forgecue_engine_import_gitify_config(m_engine, path.constData())
    );
    out.insert(QStringLiteral("ok"), res.ok);
    if (res.ok) {
        QStringList warnings;
        const auto arr = res.document().array();
        for (const auto &v : arr) {
            warnings.append(v.toString());
        }
        out.insert(QStringLiteral("warnings"), warnings);
        loadConfigSync();
        refreshSnapshotSync();
        Q_EMIT toastRequested(trStr("toastImportedGitify", "Imported Gitify configuration"), QStringLiteral("info"));
    } else {
        out.insert(QStringLiteral("error"), res.error.message);
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
    }
    return out;
}

bool CoreBridge::resetSettings() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reset_settings(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    Q_EMIT toastRequested(trStr("toastSettingsReset", "Settings reset to defaults"), QStringLiteral("info"));
    return true;
}

bool CoreBridge::resetConfigFile() {
    if (m_engine == nullptr) {
        return false;
    }
    const auto res = cabi::takeJsonResult(forgecue_engine_reset_config_file(m_engine));
    if (!res.ok) {
        Q_EMIT toastRequested(res.error.message, QStringLiteral("error"));
        return false;
    }
    loadConfigSync();
    refreshSnapshotSync();
    Q_EMIT toastRequested(trStr("toastConfigFileReset", "Configuration file reset"), QStringLiteral("info"));
    return true;
}

void CoreBridge::fullReset() {
    if (m_engine == nullptr) {
        return;
    }
    forgecue_engine_full_reset(
        m_engine,
        &CoreBridge::asyncCallbackTrampoline,
        makeAsyncContext([this](bool ok, const QByteArray &, const QByteArray &err) {
            if (ok) {
                clearFilters();
                loadConfigSync();
                refreshSnapshotSync();
                Q_EMIT toastRequested(trStr("toastFullResetDone", "ForgeCue reset completed"), QStringLiteral("info"));
            } else {
                Q_EMIT toastRequested(cabi::ParsedError::fromJsonBytes(err).message, QStringLiteral("error"));
            }
        })
    );
}

} // namespace forgecue

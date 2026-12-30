#pragma once

#include <forgecue_cabi.h>

#include <KLocalizedString>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <memory>
#include <optional>
#include <utility>

namespace forgecue::cabi {

struct StringDeleter {
    void operator()(char *ptr) const noexcept {
        if (ptr != nullptr) {
            forgecue_string_free(ptr);
        }
    }
};

using OwnedCString = std::unique_ptr<char, StringDeleter>;

struct CancelTokenDeleter {
    void operator()(ForgeCueCancelToken *tok) const noexcept {
        if (tok != nullptr) {
            forgecue_cancel_token_free(tok);
        }
    }
};

using OwnedCancelToken = std::unique_ptr<ForgeCueCancelToken, CancelTokenDeleter>;

struct DeviceFlowSessionDeleter {
    void operator()(ForgeCueDeviceFlowSession *session) const noexcept {
        if (session != nullptr) {
            forgecue_device_flow_session_free(session);
        }
    }
};

using OwnedDeviceFlowSession = std::unique_ptr<ForgeCueDeviceFlowSession, DeviceFlowSessionDeleter>;

struct ParsedError {
    QString code;
    QString kind;
    QString message;
    int httpStatus = 0;
    quint64 retryAfterSecs = 0;
    bool ssoRequired = false;

    static ParsedError fromJsonBytes(const QByteArray &raw) {
        ParsedError out;
        if (raw.isEmpty()) {
            out.kind = QStringLiteral("UNKNOWN");
            out.message = ki18nd("forgecue-kde", "Unknown error").ignoreMarkup().toString();
            return out;
        }
        QJsonParseError parseErr{};
        const auto doc = QJsonDocument::fromJson(raw, &parseErr);
        if (parseErr.error != QJsonParseError::NoError || !doc.isObject()) {
            out.message = QString::fromUtf8(raw);
            return out;
        }
        return fromJsonObject(doc.object(), raw);
    }

    static ParsedError fromJsonObject(const QJsonObject &obj, const QByteArray &fallbackRaw = {}) {
        ParsedError out;
        out.code = obj.value(QStringLiteral("code")).toString();
        out.kind = obj.value(QStringLiteral("kind")).toString();
        out.message = obj.value(QStringLiteral("message")).toString();
        if (out.message.isEmpty() && !fallbackRaw.isEmpty()) {
            out.message = QString::fromUtf8(fallbackRaw);
        }
        out.httpStatus = obj.value(QStringLiteral("httpStatus")).toInt(0);
        out.retryAfterSecs = static_cast<quint64>(obj.value(QStringLiteral("retryAfterSecs")).toInteger(0));
        out.ssoRequired = obj.value(QStringLiteral("ssoRequired")).toBool(false);
        return out;
    }

    QString effectiveKind() const {
        if (ssoRequired) {
            return QStringLiteral("sso_required");
        }
        if (!kind.isEmpty()) {
            return kind;
        }
        return code;
    }
};

struct JsonCallResult {
    bool ok = false;
    QByteArray data;
    ParsedError error;

    QJsonDocument document() const {
        return QJsonDocument::fromJson(data);
    }
};

inline JsonCallResult takeJsonResult(ForgeCueJsonResult raw) {
    JsonCallResult out;
    out.ok = (raw.ok != 0);
    if (out.ok && raw.data != nullptr) {
        out.data = QByteArray(raw.data);
    } else if (!out.ok && raw.error != nullptr) {
        out.error = ParsedError::fromJsonBytes(QByteArray(raw.error));
    }
    forgecue_json_result_free(raw);
    return out;
}

inline QString parseJsonStringValue(const QByteArray &raw) {
    if (raw.isEmpty()) {
        return {};
    }
    // Qt's QJsonDocument only parses top-level arrays/objects, so wrap scalar JSON strings.
    const QByteArray wrapped = QByteArrayLiteral("[") + raw + QByteArrayLiteral("]");
    const QJsonDocument doc = QJsonDocument::fromJson(wrapped);
    if (doc.isArray() && !doc.array().isEmpty() && doc.array().first().isString()) {
        return doc.array().first().toString();
    }
    return {};
}

inline QByteArray toCompactJson(const QJsonObject &obj) {
    return QJsonDocument(obj).toJson(QJsonDocument::Compact);
}

inline QByteArray toCompactJson(const QJsonArray &arr) {
    return QJsonDocument(arr).toJson(QJsonDocument::Compact);
}

} // namespace forgecue::cabi

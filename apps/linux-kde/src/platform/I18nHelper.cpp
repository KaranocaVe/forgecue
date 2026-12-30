#include "I18nHelper.h"

#include "core/CabiHelpers.h"

#include <KLocalizedString>

#include <QCoreApplication>
#include <QDate>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLocale>
#include <QStandardPaths>

#include <clocale>

namespace forgecue {

namespace {

constexpr const char *kDomain = "forgecue-kde";

// GNU glibc dcgettext() short-circuits and ignores LANGUAGE whenever LC_MESSAGES
// is "C", "POSIX", or "C.*" (e.g., C.UTF-8 on minimal containers or C-locale desktops).
// Ensure LC_MESSAGES uses a real non-C UTF-8 locale so KF6::I18n KLocalizedString::setLanguages()
// loads compiled .mo catalogs reliably.
void ensureNonCMessageLocale() {
    const char *cur = std::setlocale(LC_MESSAGES, nullptr);
    const QByteArray curLoc = cur != nullptr ? QByteArray(cur) : QByteArray();
    if (!curLoc.isEmpty()
        && curLoc != "C"
        && curLoc != "POSIX"
        && !curLoc.startsWith("C.")) {
        return;
    }
    static constexpr const char *kCandidates[] = {
        "en_US.UTF-8",
        "en_US.utf8",
        "en_GB.UTF-8",
        "en_GB.utf8",
    };
    for (const char *cand : kCandidates) {
        if (std::setlocale(LC_MESSAGES, cand) != nullptr) {
            return;
        }
    }
}

QString humanizeSlug(const QString &slug) {
    QString clean = slug.trimmed();
    if (clean.isEmpty()) {
        return {};
    }
    clean.replace(QLatin1Char('_'), QLatin1Char(' '));
    clean[0] = clean[0].toUpper();
    return clean;
}

} // namespace

I18nHelper::I18nHelper(QObject *parent)
    : QObject(parent)
    , m_supportedLanguages(loadSupportedLanguages()) {
    registerDomainLocaleDirs();
    m_language = resolveLanguage(QString(), systemLocaleTags());
    applyKLocalizedLanguages();
    updateKirigamiTranslator();
    rebuildStrings();
}

I18nHelper::~I18nHelper() {
    if (m_kirigamiTranslator && QCoreApplication::instance() != nullptr) {
        QCoreApplication::removeTranslator(m_kirigamiTranslator.get());
    }
}

void I18nHelper::registerDomainLocaleDirs() {
    const QByteArray domain = QByteArrayLiteral("forgecue-kde");
    auto hasCompiledCatalog = [](const QString &baseDir) {
        if (baseDir.isEmpty() || !QDir(baseDir).exists()) {
            return false;
        }
        return QFileInfo::exists(baseDir + QStringLiteral("/zh_CN/LC_MESSAGES/forgecue-kde.mo"))
            || QFileInfo::exists(baseDir + QStringLiteral("/de/LC_MESSAGES/forgecue-kde.mo"));
    };

    bool registered = false;
    if (QCoreApplication::instance() != nullptr) {
        const QString appLocaleDir = QDir::cleanPath(
            QCoreApplication::applicationDirPath() + QStringLiteral("/../share/locale")
        );
        if (hasCompiledCatalog(appLocaleDir)) {
            KLocalizedString::addDomainLocaleDir(domain, appLocaleDir);
            registered = true;
        }
    }

#ifdef FORGECUE_KDE_BUILD_LOCALEDIR
    if (!registered) {
        const QString buildLocaleDir = QString::fromUtf8(FORGECUE_KDE_BUILD_LOCALEDIR);
        if (QDir(buildLocaleDir).exists()) {
            KLocalizedString::addDomainLocaleDir(domain, buildLocaleDir);
            registered = true;
        }
    }
#endif

    if (!registered && QCoreApplication::instance() != nullptr) {
        const QString appLocaleDir = QDir::cleanPath(
            QCoreApplication::applicationDirPath() + QStringLiteral("/../share/locale")
        );
        if (QDir(appLocaleDir).exists()) {
            KLocalizedString::addDomainLocaleDir(domain, appLocaleDir);
        }
    }
}

QVariantList I18nHelper::loadSupportedLanguages() {
    static const QVariantList kCached = []() {
        QVariantList list;
        const auto res = cabi::takeJsonResult(forgecue_supported_languages());
        if (res.ok && !res.data.isEmpty()) {
            const QJsonDocument doc = res.document();
            if (doc.isArray()) {
                const QJsonArray arr = doc.array();
                list.reserve(arr.size());
                for (const QJsonValue &val : arr) {
                    if (!val.isObject()) {
                        continue;
                    }
                    const QJsonObject obj = val.toObject();
                    QVariantMap entry;
                    entry.insert(QStringLiteral("code"), obj.value(QStringLiteral("code")).toString());
                    entry.insert(QStringLiteral("nativeName"), obj.value(QStringLiteral("nativeName")).toString());
                    entry.insert(QStringLiteral("englishName"), obj.value(QStringLiteral("englishName")).toString());
                    entry.insert(QStringLiteral("posixLocale"), obj.value(QStringLiteral("posixLocale")).toString());
                    entry.insert(QStringLiteral("windowsTag"), obj.value(QStringLiteral("windowsTag")).toString());
                    entry.insert(QStringLiteral("isRtl"), obj.value(QStringLiteral("isRtl")).toBool(false));
                    list.append(entry);
                }
            }
        }
        if (list.isEmpty()) {
            list.append(QVariantMap{
                {QStringLiteral("code"), QStringLiteral("en")},
                {QStringLiteral("nativeName"), QStringLiteral("English")},
                {QStringLiteral("englishName"), QStringLiteral("English")},
                {QStringLiteral("posixLocale"), QStringLiteral("en")},
                {QStringLiteral("windowsTag"), QStringLiteral("en-US")},
                {QStringLiteral("isRtl"), false},
            });
        }
        return list;
    }();
    return kCached;
}

QStringList I18nHelper::localeListForCode(const QString &canonicalCode) {
    if (canonicalCode.isEmpty() || canonicalCode == QStringLiteral("en")) {
        return {QStringLiteral("en")};
    }
    const QVariantList langs = loadSupportedLanguages();
    for (const QVariant &v : langs) {
        const QVariantMap map = v.toMap();
        if (map.value(QStringLiteral("code")).toString() == canonicalCode) {
            const QString posix = map.value(QStringLiteral("posixLocale")).toString();
            if (!posix.isEmpty() && posix != QStringLiteral("en")) {
                return {posix, QStringLiteral("en")};
            }
            break;
        }
    }
    return {QStringLiteral("en")};
}

QString I18nHelper::resolveLanguage(const QString &preference, const QStringList &systemLocales) {
    QJsonArray localesArr;
    for (const QString &tag : systemLocales) {
        localesArr.append(tag);
    }
    const QByteArray localesJson = cabi::toCompactJson(localesArr);
    const QString trimmed = preference.trimmed();
    const QByteArray prefUtf8 = trimmed.toUtf8();
    const char *prefPtr = trimmed.isEmpty() ? nullptr : prefUtf8.constData();

    const auto res = cabi::takeJsonResult(
        forgecue_resolve_language(prefPtr, localesJson.constData())
    );
    if (res.ok && !res.data.isEmpty()) {
        const QString code = cabi::parseJsonStringValue(res.data);
        if (!code.isEmpty()) {
            return code;
        }
    }
    return QStringLiteral("en");
}

QStringList I18nHelper::systemLocaleTags() {
    const QLocale sys = QLocale::system();
    QStringList tags = sys.uiLanguages();
    const QString bcp = sys.bcp47Name();
    if (!bcp.isEmpty() && !tags.contains(bcp)) {
        tags.append(bcp);
    }
    const QString name = sys.name();
    if (!name.isEmpty() && !tags.contains(name)) {
        tags.append(name);
    }
    return tags;
}

void I18nHelper::applyKLocalizedLanguages() {
    ensureNonCMessageLocale();
    KLocalizedString::setLanguages(localeListForCode(m_language));
}

void I18nHelper::updateKirigamiTranslator() {
    auto *app = QCoreApplication::instance();
    if (app == nullptr) {
        return;
    }

    if (m_kirigamiTranslator) {
        QCoreApplication::removeTranslator(m_kirigamiTranslator.get());
        m_kirigamiTranslator.reset();
    }

    const QStringList langs = localeListForCode(m_language);
    if (langs.isEmpty() || langs.first() == QStringLiteral("en")) {
        return;
    }

    const QString primary = langs.first();
    QStringList localeCandidates{primary};
    const int underscore = primary.indexOf(QLatin1Char('_'));
    if (underscore > 0) {
        localeCandidates.append(primary.left(underscore));
    }

    for (const QString &loc : localeCandidates) {
        const QString relPath = QStringLiteral("locale/%1/LC_MESSAGES/libkirigami6_qt.qm").arg(loc);
        const QString qmPath = QStandardPaths::locate(QStandardPaths::GenericDataLocation, relPath);
        if (!qmPath.isEmpty()) {
            auto translator = std::make_unique<QTranslator>();
            if (translator->load(qmPath)) {
                QCoreApplication::installTranslator(translator.get());
                m_kirigamiTranslator = std::move(translator);
                return;
            }
        }
    }
}

void I18nHelper::setLanguage(const QString &lang) {
    const QString resolved = resolveLanguage(lang, systemLocaleTags());

    if (m_language == resolved && !m_strings.isEmpty()) {
        applyKLocalizedLanguages();
        return;
    }
    m_language = resolved;
    applyKLocalizedLanguages();
    updateKirigamiTranslator();
    rebuildStrings();
    Q_EMIT languageChanged();
}

QString I18nHelper::trKey(const QString &key) const {
    return m_strings.value(key, key).toString();
}

QString I18nHelper::trKeyOr(const QString &key, const QString &fallback) const {
    const auto it = m_strings.constFind(key);
    if (it != m_strings.constEnd()) {
        return it.value().toString();
    }
    return fallback;
}

QString I18nHelper::lookupForLanguage(
    const QString &key,
    const QString &lang,
    const char *msgid,
    const char *ctx
) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : resolveLanguage(lang, {});
    if (effectiveLang == m_language && !key.isEmpty()) {
        const auto it = m_strings.constFind(key);
        if (it != m_strings.constEnd()) {
            return it.value().toString();
        }
    }
    const QStringList langs = localeListForCode(effectiveLang);
    if (ctx != nullptr) {
        return ki18ndc(kDomain, ctx, msgid).ignoreMarkup().toString(langs);
    }
    return ki18nd(kDomain, msgid).ignoreMarkup().toString(langs);
}

QString I18nHelper::trPlural(const QString &singular, const QString &plural, int count) const {
    const QByteArray singularUtf8 = singular.toUtf8();
    const QByteArray pluralUtf8 = plural.toUtf8();
    return ki18ndp(kDomain, singularUtf8.constData(), pluralUtf8.constData())
        .ignoreMarkup()
        .subs(count)
        .toString(localeListForCode(m_language));
}

QString I18nHelper::trPluralCtx(
    const QString &context,
    const QString &singular,
    const QString &plural,
    int count
) const {
    const QByteArray ctxUtf8 = context.toUtf8();
    const QByteArray singularUtf8 = singular.toUtf8();
    const QByteArray pluralUtf8 = plural.toUtf8();
    return ki18ndcp(kDomain, ctxUtf8.constData(), singularUtf8.constData(), pluralUtf8.constData())
        .ignoreMarkup()
        .subs(count)
        .toString(localeListForCode(m_language));
}

QString I18nHelper::trPluralRatio(
    const QString &singular,
    const QString &plural,
    int part,
    int total
) const {
    const QByteArray singularUtf8 = singular.toUtf8();
    const QByteArray pluralUtf8 = plural.toUtf8();
    return ki18ndp(kDomain, singularUtf8.constData(), pluralUtf8.constData())
        .ignoreMarkup()
        .subs(QString::number(part))
        .subs(total)
        .toString(localeListForCode(m_language));
}

QString I18nHelper::localizePlatform(const QString &platform, const QString &lang) const {
    if (platform.isEmpty()) {
        return platform;
    }
    const QString effectiveLang = lang.isEmpty() ? m_language : resolveLanguage(lang, {});
    if (effectiveLang == QStringLiteral("en")) {
        return platform;
    }
    const QStringList langs = localeListForCode(effectiveLang);
    auto trPlatform = [&langs](const char *msgid) {
        return ki18nd(kDomain, msgid).ignoreMarkup().toString(langs);
    };

    if (platform == QStringLiteral("Atom / RSS Feed")) {
        return trPlatform("Atom / RSS Feed");
    }
    if (platform == QStringLiteral("Gerrit Code Review")) {
        return trPlatform("Gerrit Code Review");
    }
    QString out = platform;
    if (out.contains(QStringLiteral("Self-Managed"))) {
        out.replace(QStringLiteral("Self-Managed"), trPlatform("Self-Managed"));
    }
    if (out.contains(QStringLiteral("Self-Hosted"))) {
        out.replace(QStringLiteral("Self-Hosted"), trPlatform("Self-Hosted"));
    }
    return out;
}

QString I18nHelper::localizeAuthMethod(const QString &methodSlug, const QString &fallback, const QString &lang) const {
    const QString slug = methodSlug.trimmed().toLower();
    if (!slug.isEmpty()) {
        if (slug == QStringLiteral("oauth")) {
            return lookupForLanguage(QStringLiteral("authMethod_oauth"), lang, "OAuth Device Flow");
        }
        if (slug == QStringLiteral("custom_oauth")) {
            return lookupForLanguage(QStringLiteral("authMethod_custom_oauth"), lang, "Custom OAuth App");
        }
        if (slug == QStringLiteral("gh_cli")) {
            return lookupForLanguage(QStringLiteral("authMethod_gh_cli"), lang, "GitHub CLI");
        }
        if (slug == QStringLiteral("pat")) {
            return lookupForLanguage(QStringLiteral("authMethod_pat"), lang, "Personal Access Token");
        }
        if (slug == QStringLiteral("none") || slug == QStringLiteral("public")) {
            return lookupForLanguage(QStringLiteral("authMethod_public"), lang, "Public (No Auth)");
        }
    }
    return fallback;
}

QString I18nHelper::localizeError(
    const QString &kind,
    const QString &fallbackMessage,
    const QString &lang
) const {
    const QString k = kind.trimmed().toLower();
    if (k == QStringLiteral("bad_credentials")) {
        return lookupForLanguage(
            QStringLiteral("errBadCredentials"), lang,
            "Authentication failed. Check your access token or credentials."
        );
    }
    if (k == QStringLiteral("missing_scopes")) {
        return lookupForLanguage(
            QStringLiteral("errMissingScopes"), lang,
            "Token is missing required permissions or OAuth scopes."
        );
    }
    if (k == QStringLiteral("sso_required")) {
        return lookupForLanguage(
            QStringLiteral("errSsoRequired"), lang,
            "SSO authorization is required for this account."
        );
    }
    if (k == QStringLiteral("ip_allowlist")) {
        return lookupForLanguage(
            QStringLiteral("errIpAllowlist"), lang,
            "Access blocked by organization IP allow-list."
        );
    }
    if (k == QStringLiteral("action_forbidden")) {
        return lookupForLanguage(
            QStringLiteral("errActionForbidden"), lang,
            "This action was rejected by the server."
        );
    }
    if (k == QStringLiteral("rate_limited")) {
        return lookupForLanguage(
            QStringLiteral("errRateLimited"), lang,
            "API rate limit exceeded. Try again later."
        );
    }
    if (k == QStringLiteral("network")) {
        return lookupForLanguage(
            QStringLiteral("errNetwork"), lang,
            "Network error while contacting the server."
        );
    }
    if (k == QStringLiteral("offline")) {
        return lookupForLanguage(
            QStringLiteral("errOffline"), lang,
            "You are offline. Check your internet connection."
        );
    }
    if (k == QStringLiteral("timeout")) {
        return lookupForLanguage(
            QStringLiteral("errTimeout"), lang,
            "The request timed out. Try again later."
        );
    }
    if (k == QStringLiteral("server_error")) {
        return lookupForLanguage(
            QStringLiteral("errServerError"), lang,
            "The remote server returned an error. Try again later."
        );
    }
    if (k == QStringLiteral("not_found")) {
        return lookupForLanguage(
            QStringLiteral("errNotFound"), lang,
            "The requested item or resource was not found."
        );
    }
    if (k == QStringLiteral("validation") || k == QStringLiteral("invalid_input")) {
        return lookupForLanguage(
            QStringLiteral("errValidation"), lang,
            "Invalid input. Check the entered values."
        );
    }
    if (k == QStringLiteral("storage") || k == QStringLiteral("persistence")) {
        return lookupForLanguage(
            QStringLiteral("errStorage"), lang,
            "Failed to read or write local notification storage."
        );
    }
    if (k == QStringLiteral("credential_store") || k == QStringLiteral("credential_store_unavailable")) {
        return lookupForLanguage(
            QStringLiteral("errCredentialStore"), lang,
            "System credential store is unavailable."
        );
    }
    if (k == QStringLiteral("config") || k == QStringLiteral("config_invalid")) {
        return lookupForLanguage(
            QStringLiteral("errConfig"), lang,
            "Configuration file is invalid or could not be loaded."
        );
    }
    if (k == QStringLiteral("config_read_only")) {
        return lookupForLanguage(
            QStringLiteral("configReadOnlyBanner"), lang,
            "Configuration file is in read-only mode."
        );
    }
    if (k == QStringLiteral("cancelled")) {
        return lookupForLanguage(
            QStringLiteral("errCancelled"), lang,
            "Operation was cancelled."
        );
    }
    if (k == QStringLiteral("not_running")) {
        return lookupForLanguage(
            QStringLiteral("errNotRunning"), lang,
            "Background engine is not running."
        );
    }
    if (k == QStringLiteral("unsupported") || k == QStringLiteral("unsupported_capability")) {
        return lookupForLanguage(
            QStringLiteral("errUnsupported"), lang,
            "This action is not supported by this source."
        );
    }
    if (k == QStringLiteral("unknown")) {
        return lookupForLanguage(QStringLiteral("errUnknown"), lang, "Unknown error");
    }
    if (!fallbackMessage.trimmed().isEmpty()) {
        return fallbackMessage.trimmed();
    }
    return lookupForLanguage(QStringLiteral("errUnknown"), lang, "Unknown error");
}

QString I18nHelper::localizeReason(const QString &slug, const QString &lang) const {
    const QString s = slug.trimmed().toLower();
    if (s.isEmpty()) {
        return {};
    }
    if (s == QStringLiteral("agent_session_finished")) {
        return lookupForLanguage(QStringLiteral("reasonAgentSessionFinished"), lang, "Agent session finished");
    }
    if (s == QStringLiteral("alert")) {
        return lookupForLanguage(QStringLiteral("reasonAlert"), lang, "Alert");
    }
    if (s == QStringLiteral("approval_requested")) {
        return lookupForLanguage(QStringLiteral("reasonApprovalRequested"), lang, "Approval requested");
    }
    if (s == QStringLiteral("assign")) {
        return lookupForLanguage(QStringLiteral("reasonAssign"), lang, "Assigned");
    }
    if (s == QStringLiteral("attention_requested")) {
        return lookupForLanguage(QStringLiteral("reasonAttentionRequested"), lang, "Attention requested");
    }
    if (s == QStringLiteral("author")) {
        return lookupForLanguage(QStringLiteral("reasonAuthor"), lang, "Author");
    }
    if (s == QStringLiteral("broadcast")) {
        return lookupForLanguage(QStringLiteral("reasonBroadcast"), lang, "Broadcast");
    }
    if (s == QStringLiteral("ci_activity")) {
        return lookupForLanguage(QStringLiteral("reasonCiActivity"), lang, "CI activity");
    }
    if (s == QStringLiteral("comment")) {
        return lookupForLanguage(QStringLiteral("reasonComment"), lang, "Commented", "notification reason");
    }
    if (s == QStringLiteral("invitation")) {
        return lookupForLanguage(QStringLiteral("reasonInvitation"), lang, "Invitation");
    }
    if (s == QStringLiteral("manual")) {
        return lookupForLanguage(QStringLiteral("reasonManual"), lang, "Manual");
    }
    if (s == QStringLiteral("member_feature_requested")) {
        return lookupForLanguage(QStringLiteral("reasonMemberFeatureRequested"), lang, "Feature requested");
    }
    if (s == QStringLiteral("mention")) {
        return lookupForLanguage(QStringLiteral("reasonMention"), lang, "Mentioned");
    }
    if (s == QStringLiteral("reply")) {
        return lookupForLanguage(QStringLiteral("reasonReply"), lang, "Replied");
    }
    if (s == QStringLiteral("review_requested")) {
        return lookupForLanguage(QStringLiteral("reasonReviewRequested"), lang, "Review requested");
    }
    if (s == QStringLiteral("security_advisory_credit")) {
        return lookupForLanguage(QStringLiteral("reasonSecurityAdvisoryCredit"), lang, "Security advisory credit");
    }
    if (s == QStringLiteral("security_alert")) {
        return lookupForLanguage(QStringLiteral("reasonSecurityAlert"), lang, "Security alert");
    }
    if (s == QStringLiteral("state_change")) {
        return lookupForLanguage(QStringLiteral("reasonStateChange"), lang, "State changed");
    }
    if (s == QStringLiteral("subscribed")) {
        return lookupForLanguage(QStringLiteral("reasonSubscribed"), lang, "Subscribed");
    }
    if (s == QStringLiteral("team_mention")) {
        return lookupForLanguage(QStringLiteral("reasonTeamMention"), lang, "Team mention");
    }
    if (s == QStringLiteral("other")) {
        return lookupForLanguage(QStringLiteral("reasonOther"), lang, "Activity");
    }
    return humanizeSlug(s);
}

QString I18nHelper::localizeState(const QString &slug, const QString &lang) const {
    const QString s = slug.trimmed().toLower();
    if (s.isEmpty()) {
        return {};
    }
    if (s == QStringLiteral("open")) {
        return lookupForLanguage(QStringLiteral("stateOpen"), lang, "Open", "issue or pull request state");
    }
    if (s == QStringLiteral("reopened")) {
        return lookupForLanguage(QStringLiteral("stateReopened"), lang, "Reopened");
    }
    if (s == QStringLiteral("closed")) {
        return lookupForLanguage(QStringLiteral("stateClosed"), lang, "Closed");
    }
    if (s == QStringLiteral("closed_unmerged")) {
        return lookupForLanguage(QStringLiteral("stateClosedUnmerged"), lang, "Closed (unmerged)");
    }
    if (s == QStringLiteral("completed")) {
        return lookupForLanguage(QStringLiteral("stateCompleted"), lang, "Completed");
    }
    if (s == QStringLiteral("duplicate")) {
        return lookupForLanguage(QStringLiteral("stateDuplicate"), lang, "Duplicate");
    }
    if (s == QStringLiteral("not_planned")) {
        return lookupForLanguage(QStringLiteral("stateNotPlanned"), lang, "Not planned");
    }
    if (s == QStringLiteral("resolved")) {
        return lookupForLanguage(QStringLiteral("stateResolved"), lang, "Resolved");
    }
    if (s == QStringLiteral("merged")) {
        return lookupForLanguage(QStringLiteral("stateMerged"), lang, "Merged");
    }
    if (s == QStringLiteral("draft")) {
        return lookupForLanguage(QStringLiteral("stateDraft"), lang, "Draft");
    }
    if (s == QStringLiteral("merge_queue")) {
        return lookupForLanguage(QStringLiteral("stateMergeQueue"), lang, "Merge queue");
    }
    if (s == QStringLiteral("answered")) {
        return lookupForLanguage(QStringLiteral("stateAnswered"), lang, "Answered");
    }
    if (s == QStringLiteral("outdated")) {
        return lookupForLanguage(QStringLiteral("stateOutdated"), lang, "Outdated");
    }
    if (s == QStringLiteral("action_required")) {
        return lookupForLanguage(QStringLiteral("stateActionRequired"), lang, "Action required");
    }
    if (s == QStringLiteral("cancelled")) {
        return lookupForLanguage(QStringLiteral("stateCancelled"), lang, "Cancelled");
    }
    if (s == QStringLiteral("failure")) {
        return lookupForLanguage(QStringLiteral("stateFailure"), lang, "Failed");
    }
    if (s == QStringLiteral("in_progress")) {
        return lookupForLanguage(QStringLiteral("stateInProgress"), lang, "In progress");
    }
    if (s == QStringLiteral("pending")) {
        return lookupForLanguage(QStringLiteral("statePending"), lang, "Pending");
    }
    if (s == QStringLiteral("queued")) {
        return lookupForLanguage(QStringLiteral("stateQueued"), lang, "Queued");
    }
    if (s == QStringLiteral("requested")) {
        return lookupForLanguage(QStringLiteral("stateRequested"), lang, "Requested");
    }
    if (s == QStringLiteral("skipped")) {
        return lookupForLanguage(QStringLiteral("stateSkipped"), lang, "Skipped");
    }
    if (s == QStringLiteral("stale")) {
        return lookupForLanguage(QStringLiteral("stateStale"), lang, "Stale");
    }
    if (s == QStringLiteral("success")) {
        return lookupForLanguage(QStringLiteral("stateSuccess"), lang, "Passed");
    }
    if (s == QStringLiteral("timed_out")) {
        return lookupForLanguage(QStringLiteral("stateTimedOut"), lang, "Timed out");
    }
    if (s == QStringLiteral("waiting")) {
        return lookupForLanguage(QStringLiteral("stateWaiting"), lang, "Waiting");
    }
    return humanizeSlug(s);
}

QString I18nHelper::localizeIssueFieldName(const QString &name, const QString &lang) const {
    const QString trimmed = name.trimmed();
    if (trimmed.isEmpty()) {
        return {};
    }
    const QString key = trimmed.toLower();
    if (key == QStringLiteral("priority")) {
        return lookupForLanguage(QStringLiteral("issueField_priority"), lang, "Priority");
    }
    if (key == QStringLiteral("severity")) {
        return lookupForLanguage(QStringLiteral("issueField_severity"), lang, "Severity");
    }
    if (key == QStringLiteral("level")) {
        return lookupForLanguage(QStringLiteral("issueField_level"), lang, "Level");
    }
    if (key == QStringLiteral("status")) {
        return lookupForLanguage(QStringLiteral("issueField_status"), lang, "Status");
    }
    if (key == QStringLiteral("team")) {
        return lookupForLanguage(QStringLiteral("issueField_team"), lang, "Team");
    }
    if (key == QStringLiteral("assignee")) {
        return lookupForLanguage(QStringLiteral("issueField_assignee"), lang, "Assignee");
    }
    if (key == QStringLiteral("project")) {
        return lookupForLanguage(QStringLiteral("issueField_project"), lang, "Project");
    }
    if (key == QStringLiteral("cycle")) {
        return lookupForLanguage(QStringLiteral("issueField_cycle"), lang, "Cycle");
    }
    if (key == QStringLiteral("estimate")) {
        return lookupForLanguage(QStringLiteral("issueField_estimate"), lang, "Estimate");
    }
    if (key == QStringLiteral("environment")) {
        return lookupForLanguage(QStringLiteral("issueField_environment"), lang, "Environment");
    }
    if (key == QStringLiteral("release")) {
        return lookupForLanguage(QStringLiteral("issueField_release"), lang, "Release");
    }
    if (key == QStringLiteral("culprit")) {
        return lookupForLanguage(QStringLiteral("issueField_culprit"), lang, "Culprit");
    }
    if (key == QStringLiteral("events")) {
        return lookupForLanguage(QStringLiteral("issueField_events"), lang, "Events");
    }
    if (key == QStringLiteral("users")) {
        return lookupForLanguage(QStringLiteral("issueField_users"), lang, "Users");
    }
    if (key == QStringLiteral("summary")) {
        return lookupForLanguage(QStringLiteral("issueField_summary"), lang, "Summary");
    }
    if (key == QStringLiteral("channel")) {
        return lookupForLanguage(QStringLiteral("issueField_channel"), lang, "Channel");
    }
    if (key == QStringLiteral("category")) {
        return lookupForLanguage(QStringLiteral("issueField_category"), lang, "Category");
    }
    if (key == QStringLiteral("message")) {
        return lookupForLanguage(QStringLiteral("issueField_message"), lang, "Message");
    }
    if (key == QStringLiteral("labels")) {
        return lookupForLanguage(QStringLiteral("issueField_labels"), lang, "Labels");
    }
    if (key == QStringLiteral("due_date") || key == QStringLiteral("due date")) {
        return lookupForLanguage(QStringLiteral("issueField_due_date"), lang, "Due date");
    }
    return trimmed;
}

QString I18nHelper::localizeDoneSemantics(const QString &semantics, const QString &lang) const {
    const QString sem = semantics.trimmed().toLower();
    if (sem == QStringLiteral("archive_inbox")) {
        return lookupForLanguage(QStringLiteral("doneSemArchive"), lang, "Archive / Mark as Done");
    }
    if (sem == QStringLiteral("local_dismiss")) {
        return lookupForLanguage(QStringLiteral("doneSemLocalDismiss"), lang, "Local dismiss (non-destructive)");
    }
    if (sem == QStringLiteral("delete_remote")) {
        return lookupForLanguage(QStringLiteral("doneSemDeleteRemote"), lang, "Remote delete (confirmation required)");
    }
    return lookupForLanguage(QStringLiteral("doneSemNone"), lang, "Read-only / browser open");
}

QString I18nHelper::doneActionLabel(
    const QString &semantics,
    bool isDestructiveDone,
    const QString &lang
) const {
    if (isDestructiveDone || semantics == QStringLiteral("delete_remote")) {
        return lookupForLanguage(QStringLiteral("deleteMessage"), lang, "Delete Message")
            + QStringLiteral("…");
    }
    if (semantics == QStringLiteral("local_dismiss")) {
        return lookupForLanguage(QStringLiteral("dismiss"), lang, "Dismiss");
    }
    return lookupForLanguage(QStringLiteral("markDone"), lang, "Mark as Done");
}

QString I18nHelper::localizeGroupTitle(
    const QString &groupBy,
    const QString &groupKey,
    const QString &rawTitle,
    const QString &lang
) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : resolveLanguage(lang, {});
    const QString upperGroupBy = groupBy.trimmed().toUpper();

    if (upperGroupBy == QStringLiteral("SOURCE_CATEGORY")) {
        QString slug;
        if (groupKey.startsWith(QStringLiteral("category:"))) {
            slug = groupKey.mid(9).trimmed().toLower();
        }
        if (!slug.isEmpty()) {
            const auto it = m_strings.constFind(QStringLiteral("sourceCat_") + slug);
            if (it != m_strings.constEnd() && effectiveLang == m_language) {
                return it.value().toString();
            }
            const QStringList langs = localeListForCode(effectiveLang);
            auto trCat = [&langs](const char *msgid) {
                return ki18nd(kDomain, msgid).ignoreMarkup().toString(langs);
            };
            if (slug == QStringLiteral("git_forge")) return trCat("Git Forges");
            if (slug == QStringLiteral("code_review")) return trCat("Code Review");
            if (slug == QStringLiteral("issue_tracker")) return trCat("Issue Trackers");
            if (slug == QStringLiteral("community")) return trCat("Developer Communities");
            if (slug == QStringLiteral("observability")) return trCat("Observability & Alerts");
            if (slug == QStringLiteral("push_relay")) return trCat("Push Relays");
            if (slug == QStringLiteral("feed")) return trCat("Feeds");
        }
        return rawTitle;
    }

    if (upperGroupBy == QStringLiteral("URGENCY")) {
        QString slug;
        if (groupKey.startsWith(QStringLiteral("urgency:"))) {
            slug = groupKey.mid(8).trimmed().toLower();
        } else {
            slug = rawTitle.trimmed().toLower();
        }
        if (!slug.isEmpty()) {
            if (slug == QStringLiteral("urgent")) {
                return lookupForLanguage(QStringLiteral("urgencyGroup_urgent"), effectiveLang, "Urgent");
            }
            if (slug == QStringLiteral("high")) {
                return lookupForLanguage(QStringLiteral("urgencyGroup_high"), effectiveLang, "High");
            }
            if (slug == QStringLiteral("normal")) {
                return lookupForLanguage(QStringLiteral("urgencyGroup_normal"), effectiveLang, "Normal");
            }
            if (slug == QStringLiteral("low")) {
                return lookupForLanguage(QStringLiteral("urgencyGroup_low"), effectiveLang, "Low");
            }
        }
        return rawTitle;
    }

    if (upperGroupBy == QStringLiteral("DATE")) {
        const QString dateStr = groupKey.startsWith(QStringLiteral("date:"))
            ? groupKey.mid(5).trimmed()
            : rawTitle.trimmed();
        const QDate localToday = QDate::currentDate();
        const QByteArray dateUtf8 = dateStr.toUtf8();
        const QByteArray todayUtf8 = localToday.toString(Qt::ISODate).toUtf8();
        const auto res = cabi::takeJsonResult(
            forgecue_classify_date_group(dateUtf8.constData(), todayUtf8.constData())
        );
        if (res.ok && res.document().isObject()) {
            const auto obj = res.document().object();
            const QString bucket = obj.value(QStringLiteral("bucket")).toString();
            const QStringList langs = localeListForCode(effectiveLang);
            if (bucket == QStringLiteral("today")) {
                return ki18nd(kDomain, "Today").ignoreMarkup().toString(langs);
            }
            if (bucket == QStringLiteral("yesterday")) {
                return ki18nd(kDomain, "Yesterday").ignoreMarkup().toString(langs);
            }
            const int month = obj.value(QStringLiteral("month")).toInt(0);
            const int day = obj.value(QStringLiteral("day")).toInt(0);
            if (bucket == QStringLiteral("same_year")) {
                const QDate sameYearDate(localToday.year(), month, day);
                if (sameYearDate.isValid()) {
                    return formatShortMonthDay(sameYearDate, effectiveLang);
                }
            }
            if (bucket == QStringLiteral("other_year")) {
                const int year = obj.value(QStringLiteral("year")).toInt(0);
                const QDate fullDate(year, month, day);
                if (fullDate.isValid()) {
                    return formatFullDate(fullDate, effectiveLang);
                }
            }
        }
        return rawTitle;
    }

    return rawTitle;
}

QString I18nHelper::formatShortMonthDay(const QDate &date, const QString &lang) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : resolveLanguage(lang, {});
    const QStringList langs = localeListForCode(effectiveLang);
    const QString fmt = ki18ndc(
        kDomain,
        "relative timestamp short month and day (Qt QDate format)",
        "MMM d"
    ).ignoreMarkup().toString(langs);
    return QLocale(effectiveLang).toString(date, fmt);
}

QString I18nHelper::formatFullDate(const QDate &date, const QString &lang) const {
    const QString effectiveLang = lang.isEmpty() ? m_language : resolveLanguage(lang, {});
    const QStringList langs = localeListForCode(effectiveLang);
    const QString fmt = ki18ndc(
        kDomain,
        "group header full date format (Qt QDate format)",
        "MMM d, yyyy"
    ).ignoreMarkup().toString(langs);
    return QLocale(effectiveLang).toString(date, fmt);
}

QString I18nHelper::formatRelativeTime(
    qint64 updatedAtEpochMs,
    bool compactStyle,
    qint64 nowEpochMs
) const {
    if (updatedAtEpochMs <= 0) {
        return {};
    }
    const qint64 effectiveNow = nowEpochMs >= 0
        ? nowEpochMs
        : QDateTime::currentMSecsSinceEpoch();
    const qint64 calendarCutoffDays = compactStyle ? 30 : -1;
    const auto res = cabi::takeJsonResult(
        forgecue_classify_relative_time(updatedAtEpochMs, effectiveNow, calendarCutoffDays)
    );
    if (!res.ok || !res.document().isObject()) {
        return {};
    }
    const auto obj = res.document().object();
    const QString bucket = obj.value(QStringLiteral("bucket")).toString();
    const qint64 count = obj.value(QStringLiteral("count")).toInteger(0);

    if (bucket == QStringLiteral("just_now")) {
        return compactStyle
            ? trKeyOr(QStringLiteral("relNow"), QStringLiteral("now"))
            : trKeyOr(QStringLiteral("relJustNow"), QStringLiteral("just now"));
    }
    if (bucket == QStringLiteral("minutes")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortMin"), QStringLiteral("%1m"))
            : trKeyOr(QStringLiteral("relMinutesAgo"), QStringLiteral("%1m ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("hours")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortHour"), QStringLiteral("%1h"))
            : trKeyOr(QStringLiteral("relHoursAgo"), QStringLiteral("%1h ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("days")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortDay"), QStringLiteral("%1d"))
            : trKeyOr(QStringLiteral("relDaysAgo"), QStringLiteral("%1d ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("weeks")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortWeek"), QStringLiteral("%1w"))
            : trKeyOr(QStringLiteral("relWeeksAgo"), QStringLiteral("%1w ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("months")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortMonth"), QStringLiteral("%1mo"))
            : trKeyOr(QStringLiteral("relMonthsAgo"), QStringLiteral("%1mo ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("years")) {
        return (compactStyle
            ? trKeyOr(QStringLiteral("relShortYear"), QStringLiteral("%1y"))
            : trKeyOr(QStringLiteral("relYearsAgo"), QStringLiteral("%1y ago")))
            .arg(count);
    }
    if (bucket == QStringLiteral("calendar_date")) {
        const QDate date(
            obj.value(QStringLiteral("year")).toInt(0),
            obj.value(QStringLiteral("month")).toInt(0),
            obj.value(QStringLiteral("day")).toInt(0)
        );
        if (date.isValid()) {
            return formatShortMonthDay(date);
        }
    }
    return {};
}

void I18nHelper::rebuildStrings() {
    const QStringList langs = localeListForCode(m_language);
    QVariantMap m;

    auto tr = [&](const char *key, const char *msgid) {
        m.insert(
            QString::fromLatin1(key),
            ki18nd(kDomain, msgid).ignoreMarkup().toString(langs)
        );
    };
    auto trCtx = [&](const char *key, const char *ctx, const char *msgid) {
        m.insert(
            QString::fromLatin1(key),
            ki18ndc(kDomain, ctx, msgid).ignoreMarkup().toString(langs)
        );
    };
    auto tr1 = [&](const char *key, const char *msgid) {
        m.insert(
            QString::fromLatin1(key),
            ki18nd(kDomain, msgid)
                .ignoreMarkup()
                .subs(QStringLiteral("%1"))
                .toString(langs)
        );
    };
    auto tr2 = [&](const char *key, const char *msgid) {
        m.insert(
            QString::fromLatin1(key),
            ki18nd(kDomain, msgid)
                .ignoreMarkup()
                .subs(QStringLiteral("%1"))
                .subs(QStringLiteral("%2"))
                .toString(langs)
        );
    };

    // Shell & Sidebar
    tr("appName", "ForgeCue");
    tr("showForgeCue", "Show ForgeCue");
    tr("quit", "Quit");
    tr("smartViews", "Smart Views");
    tr("viewAll", "All Inbox");
    tr("viewAllShort", "All");
    tr("viewUnread", "Unread");
    tr("viewReviews", "Reviews");
    tr("viewMentions", "Mentions");
    tr("viewAlerts", "Alerts & CI");
    tr("viewAlertsShort", "Alerts");
    tr("viewTasks", "Tasks");
    tr("viewFeeds", "Feeds");
    tr("accounts", "Accounts");
    tr("sources", "Repositories & Sources");
    tr("toggleSidebar", "Toggle Sidebar");
    tr("showSidebar", "Show Sidebar");
    tr("addAccountEllipsis", "Add Account…");
    tr("addAccountTooltip", "Connect a new notification source");
    tr("settings", "Settings");
    tr("settingsEllipsis", "Settings…");
    tr("settingsTooltip", "Configure ForgeCue (Ctrl+,)");

    // Toolbar & List
    tr("refresh", "Refresh");
    tr("groupShort", "Group");
    tr("sortBy", "Sort");
    tr("select", "Select");
    tr("selectMultiple", "Select Multiple");
    tr("selectTooltip", "Toggle multi-select batch mode (X)");
    tr("selectItems", "Select items");
    tr("selectedSuffix", "selected");
    tr("selectAllVisible", "Select all visible notifications");
    tr("deselectAllVisible", "Clear selection");
    tr("exitSelection", "Exit selection mode (Esc)");
    tr("selectForBatch", "Select for Batch Action");
    tr("markAllRead", "Mark All Read");
    tr("markAllDone", "Mark All Done");
    tr("searchPlaceholder", "Search notifications");
    tr("clearFilters", "Clear Filters");
    tr("compactDensity", "Compact Density");
    tr("comfortableDensity", "Comfortable Density");
    tr("density", "Inbox Density");
    tr("densityComfortable", "Comfortable");
    tr("densityCompact", "Compact");
    tr("densityDesc", "Switch between comfortable 2-line rows and Dolphin-style alternating compact rows.");
    tr("offlineBanner", "Offline — showing cached notifications.");
    tr("ssoErrorBanner", "SSO authorization required for one or more connected accounts.");
    tr("configReadOnlyBanner", "Configuration file is in read-only mode.");

    // Semantic Status, Reason (all 21), State (all 24 + closed_unmerged) & Reviewer Labels
    tr("urgent", "Urgent");
    tr("highPriority", "High priority");
    tr("reasonAgentSessionFinished", "Agent session finished");
    tr("reasonAlert", "Alert");
    tr("reasonApprovalRequested", "Approval requested");
    tr("reasonAssign", "Assigned");
    tr("reasonAttentionRequested", "Attention requested");
    tr("reasonAuthor", "Author");
    tr("reasonBroadcast", "Broadcast");
    tr("reasonCiActivity", "CI activity");
    trCtx("reasonComment", "notification reason", "Commented");
    tr("reasonInvitation", "Invitation");
    tr("reasonManual", "Manual");
    tr("reasonMemberFeatureRequested", "Feature requested");
    tr("reasonMention", "Mentioned");
    tr("reasonReply", "Replied");
    tr("reasonReviewRequested", "Review requested");
    tr("reasonSecurityAdvisoryCredit", "Security advisory credit");
    tr("reasonSecurityAlert", "Security alert");
    tr("reasonStateChange", "State changed");
    tr("reasonSubscribed", "Subscribed");
    tr("reasonTeamMention", "Team mention");
    tr("reasonOther", "Activity");

    trCtx("stateOpen", "issue or pull request state", "Open");
    tr("stateReopened", "Reopened");
    tr("stateClosed", "Closed");
    tr("stateClosedUnmerged", "Closed (unmerged)");
    tr("stateCompleted", "Completed");
    tr("stateDuplicate", "Duplicate");
    tr("stateNotPlanned", "Not planned");
    tr("stateResolved", "Resolved");
    tr("stateMerged", "Merged");
    tr("stateDraft", "Draft");
    tr("stateMergeQueue", "Merge queue");
    tr("stateAnswered", "Answered");
    tr("stateOutdated", "Outdated");
    tr("stateActionRequired", "Action required");
    tr("stateCancelled", "Cancelled");
    tr("stateFailure", "Failed");
    tr("stateInProgress", "In progress");
    tr("statePending", "Pending");
    tr("stateQueued", "Queued");
    tr("stateRequested", "Requested");
    tr("stateSkipped", "Skipped");
    tr("stateStale", "Stale");
    tr("stateSuccess", "Passed");
    tr("stateTimedOut", "Timed out");
    tr("stateWaiting", "Waiting");

    // Issue Fields
    tr("issueField_priority", "Priority");
    tr("issueField_severity", "Severity");
    tr("issueField_level", "Level");
    tr("issueField_status", "Status");
    tr("issueField_team", "Team");
    tr("issueField_assignee", "Assignee");
    tr("issueField_project", "Project");
    tr("issueField_cycle", "Cycle");
    tr("issueField_estimate", "Estimate");
    tr("issueField_environment", "Environment");
    tr("issueField_release", "Release");
    tr("issueField_culprit", "Culprit");
    tr("issueField_events", "Events");
    tr("issueField_users", "Users");
    tr("issueField_summary", "Summary");
    tr("issueField_channel", "Channel");
    tr("issueField_category", "Category");
    tr("issueField_message", "Message");
    tr("issueField_labels", "Labels");
    tr("issueField_due_date", "Due date");

    // ErrorKind localized strings
    tr("errBadCredentials", "Authentication failed. Check your access token or credentials.");
    tr("errMissingScopes", "Token is missing required permissions or OAuth scopes.");
    tr("errSsoRequired", "SSO authorization is required for this account.");
    tr("errIpAllowlist", "Access blocked by organization IP allow-list.");
    tr("errActionForbidden", "This action was rejected by the server.");
    tr("errRateLimited", "API rate limit exceeded. Try again later.");
    tr("errNetwork", "Network error while contacting the server.");
    tr("errOffline", "You are offline. Check your internet connection.");
    tr("errTimeout", "The request timed out. Try again later.");
    tr("errServerError", "The remote server returned an error. Try again later.");
    tr("errNotFound", "The requested item or resource was not found.");
    tr("errValidation", "Invalid input. Check the entered values.");
    tr("errStorage", "Failed to read or write local notification storage.");
    tr("errCredentialStore", "System credential store is unavailable.");
    tr("errConfig", "Configuration file is invalid or could not be loaded.");
    tr("errCancelled", "Operation was cancelled.");
    tr("errNotRunning", "Background engine is not running.");
    tr("errUnsupported", "This action is not supported by this source.");
    tr("errUnknown", "Unknown error");

    tr("reviewerApproved", "Approved");
    tr("reviewerChangesRequested", "Changes requested");
    trCtx("reviewerCommented", "review state", "Commented");
    tr("reviewerDismissed", "Dismissed");
    tr("reviewerPending", "Pending review");
    tr("serverReadState", "Server-synced read state");
    tr("localWatermarkReadState", "Local watermark read state");
    tr("remoteResolveCap", "Remote resolve");
    tr("confirmedRemoteDelete", "Confirmed remote delete");
    tr("labelsTitle", "Labels & Milestone");
    tr("primaryAccount", "Primary");
    tr("accountError", "Error");
    tr("accountSsoRequired", "SSO Required");

    // Relative time & Tray & Desktop Notifications
    tr("relJustNow", "just now");
    tr1("relMinutesAgo", "%1m ago");
    tr1("relHoursAgo", "%1h ago");
    tr1("relDaysAgo", "%1d ago");
    tr1("relWeeksAgo", "%1w ago");
    tr1("relMonthsAgo", "%1mo ago");
    tr1("relYearsAgo", "%1y ago");
    tr("relNow", "now");
    tr1("relShortMin", "%1m");
    tr1("relShortHour", "%1h");
    tr1("relShortDay", "%1d");
    tr1("relShortWeek", "%1w");
    tr1("relShortMonth", "%1mo");
    tr1("relShortYear", "%1y");
    tr("trayOffline", "Offline");
    tr("trayAllCaughtUp", "All caught up");

    // Toasts & Engine Feedback
    tr("deviceFlowWaiting", "Waiting for browser authorization…");
    tr("toastMarkedRead", "Marked as read");
    tr("toastMarkedDone", "Marked as done");
    tr("toastResolved", "Resolved remotely");
    tr("toastUnsubscribed", "Unsubscribed from thread");
    tr("toastLinkCopied", "Link copied to clipboard");
    tr("toastGroupDone", "Group marked as done");
    tr("toastGroupRead", "Group marked as read");
    tr("toastAllDone", "All eligible items marked as done");
    tr("toastAllRead", "All notifications marked as read");
    tr("toastAccountConnected", "Account connected");
    tr("toastPublicSourceConnected", "Public source connected");
    tr("toastGitHubAuthorized", "GitHub account authorized");
    tr("toastGhCliConnected", "GitHub CLI account connected");
    tr("toastAccountRemoved", "Account removed");
    tr("toastAccountMetadataRefreshed", "Account metadata refreshed");
    tr("toastImportedGitify", "Imported Gitify configuration");
    tr("toastSettingsReset", "Settings reset to defaults");
    tr("toastConfigFileReset", "Configuration file reset");
    tr("toastFullResetDone", "ForgeCue reset completed");
    tr("errEngineNotInitialized", "Engine not initialized");

    // Status Bar & Shortcuts
    tr("statusSynced", "Synced");
    tr1("statusSyncedAt", "Synced %1");
    tr("statusSyncing", "Syncing");
    tr2("statusSyncingFmt", "Syncing %1 / %2 sources…");
    tr("statusOffline", "Offline · Cached view");
    tr1("statusUnreadFmt", "%1 unread");
    tr1("statusUrgentFmt", "%1 urgent");
    tr1("statusFailedFmt", "%1 failed");
    tr("shortcutsHint", "J/K · R · E · O · ?");
    tr("shortcutsTooltip", "View keyboard triage shortcuts (?)");
    tr("keyboardShortcuts", "Keyboard Shortcuts");
    tr("keyboardShortcutsEllipsis", "Keyboard Shortcuts…");
    tr("shortcutsSubtitle", "Triage your entire inbox without leaving the keyboard.");
    tr("shortcutNext", "Next notification");
    tr("shortcutPrev", "Previous notification");
    tr("shortcutMarkRead", "Mark active or selected read");
    tr("shortcutDone", "Mark done / dismiss active item");
    tr("shortcutOpen", "Open in browser (or detail on narrow)");
    tr("shortcutSelect", "Toggle multi-select on active row");
    tr("shortcutSearch", "Focus search field");
    tr("shortcutRefresh", "Refresh all sources");
    tr("shortcutSettings", "Open Settings");
    tr("shortcutHelp", "Show this shortcut reference");
    tr("shortcutEscape", "Exit multi-select / clear search / back");

    // Group & Sort labels
    tr("groupRepository", "Repository / Source");
    tr("groupDate", "Date");
    tr("groupAccount", "Account");
    tr("groupCategory", "Source Category");
    tr("groupUrgency", "Urgency");
    tr("urgencyGroup_urgent", "Urgent");
    tr("urgencyGroup_high", "High");
    tr("urgencyGroup_normal", "Normal");
    tr("urgencyGroup_low", "Low");
    tr("sourceCat_git_forge", "Git Forges");
    tr("sourceCat_code_review", "Code Review");
    tr("sourceCat_issue_tracker", "Issue Trackers");
    tr("sourceCat_community", "Developer Communities");
    tr("sourceCat_observability", "Observability & Alerts");
    tr("sourceCat_push_relay", "Push Relays");
    tr("sourceCat_feed", "Feeds");
    tr("authMethod_oauth", "OAuth Device Flow");
    tr("authMethod_custom_oauth", "Custom OAuth App");
    tr("authMethod_gh_cli", "GitHub CLI");
    tr("authMethod_pat", "Personal Access Token");
    tr("authMethod_none", "Public (No Auth)");
    tr("authMethod_public", "Public (No Auth)");
    tr("sortStabilized", "Stabilized");
    tr("sortNewest", "Newest First");
    tr("sortOldest", "Oldest First");
    tr("sortUrgency", "Urgency First");

    // Actions
    tr("markRead", "Mark Read");
    tr("markDone", "Mark as Done");
    tr("dismiss", "Dismiss");
    tr("dismissGroup", "Dismiss all in group");
    tr("markGroupRead", "Mark all in group read");
    tr("markGroupDone", "Mark all in group as done");
    tr("deleteMessage", "Delete Message");
    tr("resolve", "Resolve");
    tr("unsubscribe", "Unsubscribe");
    trCtx("openInBrowser", "action button", "Open");
    tr("copyLink", "Copy Link");
    tr("retry", "Retry");
    tr("cancel", "Cancel");
    tr("connect", "Connect");
    tr("close", "Close");
    tr("back", "Back");
    tr("save", "Save");
    tr("remove", "Remove");

    // Detail labels
    tr("detailEmptyTitle", "Select a Notification");
    tr("detailEmptyDesc", "Choose an item from the list to inspect CI checks, reviewers, labels, and actions.");
    tr("batchSummaryDesc", "Use the actions below to update all selected notifications at once.");
    tr("inboxEmptyTitle", "All Caught Up");
    tr("inboxEmptyDesc", "No notifications match your current filter.");
    tr("inboxAllClearDesc", "You have no notifications right now.");
    tr("inboxSyncingTitle", "Syncing Notifications…");
    tr("inboxSyncingDesc", "Fetching updates from your connected sources.");
    tr("inboxOfflineTitle", "You Are Offline");
    tr("inboxOfflineDesc", "Reconnect to synchronize notifications from your sources.");
    tr("inboxSyncFailedTitle", "Synchronization Failed");
    tr("inboxSyncFailedDesc", "Unable to fetch notifications from your connected accounts. Check your network or account credentials.");
    tr("noAccountsTitle", "Connect Your First Source");
    tr("noAccountsDesc", "Add GitHub, GitLab, Gitea, Linear, Sentry, Gotify, or RSS feeds to unify your developer inbox.");
    tr("ciChecks", "CI Checks");
    tr2("checksPassedRatioFmt", "%1/%2 passed");
    tr("passed", "passed");
    trCtx("failed", "CI checks status", "failed");
    tr("pending", "pending");
    tr("checksTotal", "checks total");
    tr("reviewers", "Reviewers");
    tr("threads", "threads");
    tr("milestone", "Milestone");
    tr("details", "Source & Synchronization");
    tr("issueFieldsTitle", "Issue Fields & Progress");
    tr("alertDetailsTitle", "Alert Details");
    tr("messageDetailsTitle", "Message Details");
    tr("linkedIssues", "Linked Issues");
    tr("linkedIssuesCount", "linked issues");
    tr("commentsLabel", "comments");
    tr("stackLabel", "Stack");
    tr("botLabel", "Bot");
    tr2("subIssuesProgress", "Sub-issues: %1 of %2 completed");
    tr("repositoryLabel", "Repository");
    tr("sourceLabel", "Source");
    tr("reasonLabel", "Reason");
    tr("readStateLabel", "Read state");
    tr("readStateLocalWatermark", "Local watermark (non-destructive)");
    tr("readStateServer", "Synchronized with server");
    tr("doneSemArchive", "Archive / Mark as Done");
    tr("doneSemLocalDismiss", "Local dismiss (non-destructive)");
    tr("doneSemDeleteRemote", "Remote delete (confirmation required)");
    tr("doneSemNone", "Read-only / browser open");
    tr("availableActions", "Actions");
    tr("localWatermarkHint", "This source does not expose a remote read-state API. Marking items read or dismissing them is tracked safely in ForgeCue's local watermark database without altering remote data.");

    // Destructive confirm
    tr("deleteConfirmTitle", "Delete Remote Message?");
    tr("deleteConfirmBody", "This permanently deletes the message from the Gotify server and cannot be undone.");
    tr("batchDeleteConfirmTitle", "Delete Selected Remote Messages?");
    tr("batchDeleteConfirmBody", "Your selection includes Gotify messages that will be permanently deleted on the server. Other items will be marked done or dismissed normally.");
    tr("removeAccountConfirmTitle", "Remove Connected Account?");
    tr("removeAccountConfirmBody", "This removes the account, its stored credentials, and its cached notifications from ForgeCue.");
    tr("resetSettingsConfirmTitle", "Reset Settings?");
    tr("resetSettingsConfirmBody", "This resets all preferences to their default values while keeping your connected accounts and filters.");
    tr("resetConfigConfirmTitle", "Reset Configuration File?");
    tr("resetConfigConfirmBody", "This rewrites config.json with clean default settings. Enrolled accounts remain intact.");
    tr("fullResetTitle", "Full Reset ForgeCue?");
    tr("fullResetBody", "This clears all accounts, credentials, cached notifications, and settings.");

    // Settings
    tr("settingsGeneral", "General");
    tr("settingsNotifications", "Notifications");
    tr("settingsFilters", "Filters");
    tr("settingsAccounts", "Accounts");
    tr("settingsAdvanced", "Data & Storage");
    tr("aboutForgeCue", "About ForgeCue");
    tr("aboutCategory", "About");
    tr("systemDefault", "System Default");
    tr("minutesShort", "min");
    tr("invalidSearchToken", "Invalid search token");
    tr("appearance", "Appearance & Density");
    tr("theme", "Color Scheme");
    tr("themeSystem", "Follow Plasma");
    tr("themeLight", "Breeze Light");
    tr("themeDark", "Breeze Dark");
    tr("language", "Language");
    tr("languageDesc", "Override the system locale for ForgeCue menus, labels, and tooltips.");
    tr("syncBehavior", "Synchronization");
    tr("fetchInterval", "Poll Interval");
    tr("fetchIntervalDesc", "How often background sync checks connected sources for new activity.");
    tr("detailedNotifications", "Enrich Details (CI, Labels, Reviewers)");
    tr("detailedNotificationsDesc", "Fetch GraphQL check suites, reviewer threads, colored labels, and milestones.");
    tr("participatingOnly", "Participating Only");
    tr("participatingOnlyDesc", "Show only threads where you are directly participating or mentioned.");
    tr("fetchRead", "Include Read Notifications");
    tr("fetchReadDesc", "Keep already-read notifications visible alongside unread items.");
    tr("markDoneOnOpen", "Mark Done on Open");
    tr("markDoneOnOpenDesc", "Automatically complete or dismiss threads after opening them in your browser.");
    tr("delayState", "Delay Notification State Change");
    tr("delayStateDesc", "Hold read and done transitions briefly so rows do not jump immediately while triaging.");
    tr("globalShortcut", "Global keyboard shortcut");
    tr("shortcutAccelerator", "Shortcut accelerator");
    tr("invalidShortcut", "Invalid shortcut accelerator");
    tr("desktopAlerts", "Desktop Notifications & Tray");
    tr("showOsNotifications", "Show Plasma Notifications");
    tr("showOsNotificationsDesc", "Deliver native Plasma desktop alerts via KNotification with Open and Mark Read actions.");
    tr("playSound", "Play Notification Sound");
    tr("playSoundDesc", "Play a subtle Plasma alert tone when new high-priority notifications arrive.");
    tr("showTrayCount", "Show Unread Status in System Tray");
    tr("showTrayCountDesc", "Keep the Plasma StatusNotifierItem active whenever unread items require attention.");
    tr("hideBots", "Hide Bot Notifications");
    tr("hideBotsDesc", "Exclude bot-authored threads while preserving system alerts and push relays.");
    tr("includeTokens", "Include Search Tokens");
    tr("excludeTokens", "Exclude Search Tokens");
    tr("addFilterTokenLabel", "Add filter token");
    tr("addTokenPlaceholder", "e.g. org:kde, source:sentry, urgency:high");
    tr("addToken", "Add");
    tr("includeInBadge", "Include in Unread Badge");
    tr("deliverDesktopNotifications", "Deliver Plasma Desktop Notifications");
    tr("minNotifyUrgency", "Minimum Notification Urgency");
    tr("minNotifyUrgencyDesc", "Only deliver desktop notifications at or above this urgency tier.");
    tr("urgencyAll", "All urgencies");
    tr("urgencyNormal", "Normal and above");
    tr("urgencyHigh", "High and above");
    tr("urgencyUrgent", "Urgent only");
    tr("oauthScopeHealth", "OAuth Scope Health");
    tr("missingScopesPrefix", "Missing scopes:");
    tr("copyCommand", "Copy Command");
    tr("setPrimaryAccount", "Set as Primary Account");
    tr("openWebNotifications", "Open Web Notifications");
    tr("refreshAccountMetadata", "Refresh Account Metadata");
    tr("configFile", "Configuration & Diagnostics");
    tr("updatesSection", "Updates");
    tr("updatePolicy", "Automatic Updates");
    tr("updatePolicyDesc", "Choose how ForgeCue checks for AppImage updates.");
    tr("updatePolicyDefault", "Default");
    tr("updatePolicyAuto", "Automatically");
    tr("updatePolicyNever", "Never");
    tr("showUpdateNotifications", "Show Update Notifications");
    tr("showUpdateNotificationsDesc", "Notify when a new ForgeCue release is available or ready to apply.");
    tr("checkForUpdates", "Check for Updates");
    tr("checkingUpdates", "Checking…");
    tr("downloadAndRestart", "Download & Restart");
    tr("downloadingUpdate", "Downloading…");
    tr("installSourceAppImage", "AppImage (Velopack)");
    tr("installSourceFlatpak", "Flatpak");
    tr("installSourceNix", "Nix");
    tr("installSourceSystem", "System Package");
    tr("installSourcePortable", "Portable Archive");
    tr("updateStatusReady", "Ready to check for AppImage updates via GitHub Releases.");
    tr("updateManagedFlatpak", "Updates are managed by Flatpak.");
    tr("updateManagedNix", "Updates are managed by Nix.");
    tr("updateManagedSystem", "Updates are managed by your distribution package manager.");
    tr("updateManagedPortable", "Download newer releases manually from GitHub Releases.");
    tr("updateStatusChecking", "Checking GitHub Releases for updates…");
    tr("updateStatusUpToDate", "You are running the latest version.");
    tr1("updateStatusAvailableFmt", "Update available: %1");
    tr("updateStatusDownloading", "Downloading update…");
    tr1("updateStatusDownloadingFmt", "Downloading update… %1%");
    tr1("updateStatusReadyApplyFmt", "Update ready to apply: %1");
    tr("updateStatusRestarting", "Restarting to apply update…");
    tr("updateStatusError", "Failed to check for updates.");
    tr("updateDownloadError", "Failed to download update.");
    tr1("updateToastAvailableFmt", "ForgeCue %1 is available — update in Settings → Data & Storage.");
    tr1("updateToastDownloadedFmt", "ForgeCue %1 downloaded — restart in Settings → Data & Storage to apply.");
    tr("configPathLabel", "Config Path");
    tr("inMemorySession", "(in-memory session)");
    tr("checkConfig", "Run Strict Config Check");
    tr("configValidMessage", "Configuration is valid and up to date.");
    tr("configCheckFailed", "Configuration check failed.");
    tr("importGitify", "Import Gitify Config");
    tr("browseAction", "Browse…");
    tr("selectGitifyConfigTitle", "Select Gitify Configuration");
    tr("jsonFilesFilter", "JSON files (*.json)");
    tr("allFilesFilter", "All files (*)");
    tr("importAction", "Import");
    tr("dangerZone", "Reset Options");
    tr("resetSettings", "Reset Settings");
    tr("resetSettingsDesc", "Reset preferences to defaults while keeping accounts and filters.");
    tr("resetConfigFile", "Reset Config File");
    tr("resetConfigFileDesc", "Rewrite config.json with clean default settings.");
    tr("fullReset", "Full Factory Reset");
    tr("fullResetDesc", "Remove all enrolled accounts, tokens, local cache, and settings.");

    // Add Account
    tr("addAccountTitle", "Add Notification Source");
    tr("searchProviders", "Filter 15 sources");
    tr("noMatchingSources", "No matching sources");
    tr("hostname", "Host / URL");
    tr("token", "Access Token");
    tr("username", "Username");
    tr("usernameRequiredPlaceholder", "Required username or email");
    tr("usernameOptionalPlaceholder", "Optional (for Basic Auth / admin API)");
    tr("tokenPlaceholder", "Paste personal access token or API key");
    tr("clientIdPlaceholder", "GitHub OAuth App Client ID");
    tr("authPat", "Access Token");
    tr("authPublic", "Public URL");
    tr("authDeviceFlow", "Device Flow");
    tr("authGhCli", "GitHub CLI");
    tr("clientId", "OAuth Client ID");
    tr("fullScopes", "Request Private Repo Scopes");
    tr("startDeviceFlow", "Start Device Flow");
    tr("discoverGhCli", "Discover gh CLI Accounts");
    tr("ghTokenEnv", "GH_TOKEN environment");
    tr("ghCliActiveSuffix", " (active)");
    tr("ghCliDiscovering", "Scanning gh CLI sessions…");
    tr("ghCliEmptyHint", "No authenticated gh CLI accounts found for this host. Run \"gh auth login\" in your terminal and try again.");
    tr("deviceFlowEnterCode", "Enter this code on GitHub:");
    tr("copyCode", "Copy Code");
    tr("openGitHub", "Open GitHub");
    tr("verifyingCredentials", "Verifying credentials…");

    // Provider descriptions (all 15 canonical ForgeKind slugs)
    tr("providerDesc_github", "Sync pull request reviews, GraphQL CI check suites, mentions, and discussions from GitHub Cloud or Enterprise Server.");
    tr("providerDesc_gitlab", "Monitor merge request reviews, pipeline failures, and issue to-dos from GitLab.com or self-managed instances.");
    tr("providerDesc_gitea", "Receive pull request, review, and issue activity from self-hosted Gitea or Forgejo servers.");
    tr("providerDesc_bitbucket", "Track Bitbucket Cloud pull request reviews, mentions, and build statuses across your workspaces.");
    tr("providerDesc_bitbucket_dc", "Track Bitbucket Data Center pull request inbox reviews with non-destructive local read-state tracking.");
    tr("providerDesc_gitee", "Sync Gitee pull request reviews, issue assignments, and @mentions in your unified desktop inbox.");
    tr("providerDesc_gitcode", "Monitor GitCode merge requests, issue mentions, and repository notifications from your account.");
    tr("providerDesc_huggingface", "Follow Hugging Face Hub model, dataset, and Space pull requests, discussions, and @mentions.");
    tr("providerDesc_gerrit", "Follow Gerrit Code Review attention set changes, patchset updates, and inline review comments.");
    tr("providerDesc_linear", "Track assigned issues, status updates, and team mentions from Linear workspaces.");
    tr("providerDesc_discourse", "Stay up to date with replies, mentions, and group messages across Discourse forums and communities.");
    tr("providerDesc_sentry", "Triage unresolved production exceptions with one-click remote issue resolution.");
    tr("providerDesc_gotify", "Receive real-time self-hosted push alerts with confirmed remote message deletion.");
    tr("providerDesc_ntfy", "Subscribe to public or authenticated ntfy.sh topics for instant operational alerts.");
    tr("providerDesc_feed", "Follow RSS 2.0 and Atom 1.0 release notes, security advisories, and engineering blogs.");
    tr1("providerDescDefault", "Connect this %1 source into your unified ForgeCue inbox.");

    // Provider scope & auth guidance
    tr("scopeGuide_github_device", "Create a GitHub OAuth App with Device Flow enabled and paste its Client ID above.");
    tr("scopeGuide_github_ghcli", "Uses authenticated sessions from the local gh CLI without copying tokens manually.");
    tr("scopeGuide_github", "Requires notifications and read:user scopes (add repo for private repositories and GraphQL enrichment).");
    tr("scopeGuide_gitlab", "Create a Personal Access Token with api (or read_api + read_user) scope to mark to-dos done remotely.");
    tr("scopeGuide_gitea", "Generate a Gitea / Forgejo access token with read:user and write:notification permissions.");
    tr("scopeGuide_bitbucket", "Use your Atlassian account email and a Bitbucket Cloud API token with pullrequest:read and account:read.");
    tr("scopeGuide_bitbucket_dc", "Uses an HTTP Access Token (Bearer) or username + password. Read state is tracked safely via local watermark.");
    tr("scopeGuide_gitee", "Create a Gitee Personal Access Token with user_info, projects, and notifications scopes.");
    tr("scopeGuide_gitcode", "Create a GitCode Personal Access Token with read_user and notification access.");
    tr("scopeGuide_huggingface", "Paste a Hugging Face User Access Token (read scope) to monitor discussions and pull requests.");
    tr("scopeGuide_gerrit", "Provide your Gerrit HTTP username and generated HTTP password from Gerrit Settings → HTTP Credentials.");
    tr("scopeGuide_linear", "Generate a Personal API Key in Linear Settings → Security & Access to sync inbox notifications.");
    tr("scopeGuide_discourse", "Create a User API Key (or Admin API Key with username) with notifications read/write scope.");
    tr("scopeGuide_sentry", "Use an Auth Token with event:read and project:write scopes to enable remote issue resolution.");
    tr("scopeGuide_gotify", "Provide a Gotify Client Token (starts with C…), not an Application Token.");
    tr("scopeGuide_ntfy", "Enter a topic URL such as https://ntfy.sh/my-alerts. Add an Access Token only for protected topics.");
    tr("scopeGuide_feed", "Paste any Atom 1.0 or RSS 2.0 URL. Most feeds work directly with Public URL mode.");
    tr("scopeGuideDefault", "Credentials are stored securely in your system keyring and never written to config.json.");

    m_strings = std::move(m);
}

} // namespace forgecue

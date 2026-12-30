#pragma once

#include <QDate>
#include <QObject>
#include <QString>
#include <QStringList>
#include <QTranslator>
#include <QVariantList>
#include <QVariantMap>

#include <memory>

namespace forgecue {

class I18nHelper : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString language READ language WRITE setLanguage NOTIFY languageChanged)
    Q_PROPERTY(QVariantMap strings READ strings NOTIFY languageChanged)
    Q_PROPERTY(QVariantList supportedLanguages READ supportedLanguages CONSTANT)

public:
    explicit I18nHelper(QObject *parent = nullptr);
    ~I18nHelper() override;

    QString language() const { return m_language; }
    void setLanguage(const QString &lang);

    QVariantMap strings() const { return m_strings; }
    QVariantList supportedLanguages() const { return m_supportedLanguages; }

    Q_INVOKABLE QString trKey(const QString &key) const;
    QString trKeyOr(const QString &key, const QString &fallback) const;
    Q_INVOKABLE QString trPlural(const QString &singular, const QString &plural, int count) const;
    Q_INVOKABLE QString trPluralCtx(
        const QString &context,
        const QString &singular,
        const QString &plural,
        int count
    ) const;
    Q_INVOKABLE QString trPluralRatio(
        const QString &singular,
        const QString &plural,
        int part,
        int total
    ) const;
    Q_INVOKABLE QString localizePlatform(const QString &platform, const QString &lang = {}) const;
    Q_INVOKABLE QString localizeAuthMethod(
        const QString &methodSlug,
        const QString &fallback,
        const QString &lang = {}
    ) const;
    Q_INVOKABLE QString localizeGroupTitle(
        const QString &groupBy,
        const QString &groupKey,
        const QString &rawTitle,
        const QString &lang = {}
    ) const;
    Q_INVOKABLE QString localizeError(
        const QString &kind,
        const QString &fallbackMessage = {},
        const QString &lang = {}
    ) const;
    Q_INVOKABLE QString localizeReason(const QString &slug, const QString &lang = {}) const;
    Q_INVOKABLE QString localizeState(const QString &slug, const QString &lang = {}) const;
    Q_INVOKABLE QString localizeIssueFieldName(const QString &name, const QString &lang = {}) const;
    Q_INVOKABLE QString localizeDoneSemantics(const QString &semantics, const QString &lang = {}) const;
    Q_INVOKABLE QString doneActionLabel(
        const QString &semantics,
        bool isDestructiveDone,
        const QString &lang = {}
    ) const;

    QString formatShortMonthDay(const QDate &date, const QString &lang = {}) const;
    QString formatFullDate(const QDate &date, const QString &lang = {}) const;
    QString formatRelativeTime(
        qint64 updatedAtEpochMs,
        bool compactStyle = true,
        qint64 nowEpochMs = -1
    ) const;

    static QString resolveLanguage(const QString &preference, const QStringList &systemLocales);
    static void registerDomainLocaleDirs();

Q_SIGNALS:
    void languageChanged();

private:
    void applyKLocalizedLanguages();
    void updateKirigamiTranslator();
    void rebuildStrings();
    QString lookupForLanguage(const QString &key, const QString &lang, const char *msgid, const char *ctx = nullptr) const;
    static QVariantList loadSupportedLanguages();
    static QStringList localeListForCode(const QString &canonicalCode);
    static QStringList systemLocaleTags();

    QVariantList m_supportedLanguages;
    QString m_language = QStringLiteral("en");
    QVariantMap m_strings;
    std::unique_ptr<QTranslator> m_kirigamiTranslator;
};

} // namespace forgecue

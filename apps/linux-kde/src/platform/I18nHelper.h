#pragma once

#include <QObject>
#include <QString>
#include <QStringList>
#include <QVariantMap>

#include <optional>

namespace forgecue {

class I18nHelper : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString language READ language WRITE setLanguage NOTIFY languageChanged)
    Q_PROPERTY(QVariantMap strings READ strings NOTIFY languageChanged)

public:
    explicit I18nHelper(QObject *parent = nullptr);

    QString language() const { return m_language; }
    void setLanguage(const QString &lang);

    QVariantMap strings() const { return m_strings; }
    Q_INVOKABLE QString trKey(const QString &key) const;
    QString trKeyOr(const QString &key, const QString &fallback) const;
    Q_INVOKABLE QString localizePlatform(const QString &platform, const QString &lang) const;
    Q_INVOKABLE QString localizeAuthMethod(const QString &methodSlug, const QString &fallback, const QString &lang) const;
    Q_INVOKABLE QString localizeGroupTitle(
        const QString &groupBy,
        const QString &groupKey,
        const QString &rawTitle,
        const QString &lang
    ) const;

    static std::optional<QString> matchLocaleTag(const QString &raw);
    static QString resolveLanguage(const QString &preference, const QStringList &systemLocales);

Q_SIGNALS:
    void languageChanged();

private:
    void rebuildStrings();
    static QStringList systemLocaleTags();

    QString m_language = QStringLiteral("en");
    QVariantMap m_strings;
};

} // namespace forgecue

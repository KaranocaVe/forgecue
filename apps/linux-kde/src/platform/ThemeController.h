#pragma once

#include <QByteArray>
#include <QColor>
#include <QFont>
#include <QIcon>
#include <QObject>
#include <QString>
#include <QVariant>

namespace forgecue {

class ThemeController : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString currentTheme READ currentTheme NOTIFY themeChanged)
    Q_PROPERTY(bool isDark READ isDark NOTIFY themeChanged)
    Q_PROPERTY(int themeRevision READ themeRevision NOTIFY themeChanged)
    Q_PROPERTY(QFont fixedFont READ fixedFont NOTIFY fontsChanged)
    Q_PROPERTY(qreal smallFontPointSize READ smallFontPointSize NOTIFY fontsChanged)

public:
    explicit ThemeController(QObject *parent = nullptr);

    QString currentTheme() const { return m_currentTheme; }
    bool isDark() const { return m_isDark; }
    int themeRevision() const { return m_themeRevision; }
    QFont fixedFont() const;
    qreal smallFontPointSize() const;

    Q_INVOKABLE void applyTheme(const QString &themeName);
    Q_INVOKABLE QVariant providerIcon(const QString &slug, const QColor &color) const;
    static QIcon createTintedSvgIcon(const QByteArray &svgData, const QColor &color);

Q_SIGNALS:
    void themeChanged();
    void fontsChanged();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    void handleSystemThemeChanged();
    void broadcastPaletteChange();
    bool usesBreezeIconTheme() const;

    QString m_currentTheme = QStringLiteral("SYSTEM");
    QString m_initialIconTheme;
    bool m_isDark = false;
    int m_themeRevision = 0;
    bool m_applyingTheme = false;
};

} // namespace forgecue

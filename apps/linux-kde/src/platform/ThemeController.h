#pragma once

#include <QFont>
#include <QObject>
#include <QString>

namespace forgecue {

class ThemeController : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString currentTheme READ currentTheme NOTIFY themeChanged)
    Q_PROPERTY(bool isDark READ isDark NOTIFY themeChanged)
    Q_PROPERTY(int themeRevision READ themeRevision NOTIFY themeChanged)
    Q_PROPERTY(QFont fixedFont READ fixedFont CONSTANT)
    Q_PROPERTY(qreal smallFontPointSize READ smallFontPointSize CONSTANT)

public:
    explicit ThemeController(QObject *parent = nullptr);

    QString currentTheme() const { return m_currentTheme; }
    bool isDark() const { return m_isDark; }
    int themeRevision() const { return m_themeRevision; }
    QFont fixedFont() const;
    qreal smallFontPointSize() const;

    Q_INVOKABLE void applyTheme(const QString &themeName);

Q_SIGNALS:
    void themeChanged();

protected:
    bool eventFilter(QObject *watched, QEvent *event) override;

private:
    void handleSystemThemeChanged();
    void broadcastPaletteChange();

    QString m_currentTheme = QStringLiteral("SYSTEM");
    bool m_isDark = false;
    int m_themeRevision = 0;
    bool m_applyingTheme = false;
};

} // namespace forgecue

#pragma once

#include <QObject>
#include <QString>

namespace forgecue {

class ThemeController : public QObject {
    Q_OBJECT
    Q_PROPERTY(QString currentTheme READ currentTheme NOTIFY themeChanged)
    Q_PROPERTY(bool isDark READ isDark NOTIFY themeChanged)

public:
    explicit ThemeController(QObject *parent = nullptr);

    QString currentTheme() const { return m_currentTheme; }
    bool isDark() const { return m_isDark; }

    Q_INVOKABLE void applyTheme(const QString &themeName);

Q_SIGNALS:
    void themeChanged();

private:
    QString m_currentTheme = QStringLiteral("SYSTEM");
    bool m_isDark = false;
};

} // namespace forgecue

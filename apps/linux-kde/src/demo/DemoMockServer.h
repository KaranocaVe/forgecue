#pragma once

#include <QObject>
#include <QProcess>
#include <QString>

#include <memory>

namespace forgecue {

class DemoMockServer : public QObject {
    Q_OBJECT

public:
    explicit DemoMockServer(QObject *parent = nullptr);
    ~DemoMockServer() override;

    bool start();
    void stop();
    quint16 port() const { return m_port; }
    QString baseUrl() const { return m_baseUrl; }

private:
    static QString resolveServerBinary();

    std::unique_ptr<QProcess> m_process;
    quint16 m_port = 0;
    QString m_baseUrl;
};

} // namespace forgecue

#pragma once

#include <QByteArray>
#include <QObject>
#include <QString>
#include <QTcpServer>

#include <utility>
#include <vector>

namespace forgecue {

class DemoMockServer : public QObject {
    Q_OBJECT

public:
    explicit DemoMockServer(QObject *parent = nullptr);
    ~DemoMockServer() override;

    bool start();
    void stop();
    quint16 port() const;
    QString baseUrl() const;

private Q_SLOTS:
    void onNewConnection();

private:
    struct HttpResponse {
        int statusCode = 200;
        QByteArray reason = "OK";
        QByteArray contentType = "application/json; charset=utf-8";
        std::vector<std::pair<QByteArray, QByteArray>> extraHeaders;
        QByteArray body;
    };

    HttpResponse routeRequest(
        const QByteArray &method,
        const QByteArray &target,
        const QByteArray &body
    ) const;
    QJsonObject buildGitHubGraphQlResponse(const QByteArray &body) const;
    QByteArray isoMinutesAgo(int minutes) const;
    qint64 epochMsMinutesAgo(int minutes) const;

    QTcpServer m_server;
};

} // namespace forgecue

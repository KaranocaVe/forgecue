#include "DemoMockServer.h"

#include <QDateTime>
#include <QHostAddress>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTcpSocket>

namespace forgecue {

DemoMockServer::DemoMockServer(QObject *parent)
    : QObject(parent) {
    connect(&m_server, &QTcpServer::newConnection, this, &DemoMockServer::onNewConnection);
}

DemoMockServer::~DemoMockServer() {
    stop();
}

bool DemoMockServer::start() {
    if (m_server.isListening()) {
        return true;
    }
    return m_server.listen(QHostAddress::LocalHost, 0);
}

void DemoMockServer::stop() {
    if (m_server.isListening()) {
        m_server.close();
    }
}

quint16 DemoMockServer::port() const {
    return m_server.serverPort();
}

QString DemoMockServer::baseUrl() const {
    return QStringLiteral("http://127.0.0.1:%1").arg(m_server.serverPort());
}

QByteArray DemoMockServer::isoMinutesAgo(int minutes) const {
    return QDateTime::currentDateTimeUtc()
        .addSecs(-static_cast<qint64>(minutes) * 60)
        .toString(Qt::ISODate)
        .toUtf8();
}

qint64 DemoMockServer::epochMsMinutesAgo(int minutes) const {
    return QDateTime::currentDateTimeUtc()
        .addSecs(-static_cast<qint64>(minutes) * 60)
        .toMSecsSinceEpoch();
}

void DemoMockServer::onNewConnection() {
    while (m_server.hasPendingConnections()) {
        QTcpSocket *socket = m_server.nextPendingConnection();
        if (socket == nullptr) {
            continue;
        }
        auto *buf = new QByteArray();
        connect(socket, &QTcpSocket::disconnected, socket, [socket, buf]() {
            delete buf;
            socket->deleteLater();
        });
        connect(socket, &QTcpSocket::readyRead, this, [this, socket, buf]() {
            buf->append(socket->readAll());
            const int headerEnd = buf->indexOf("\r\n\r\n");
            if (headerEnd < 0) {
                return;
            }
            const QByteArray head = buf->left(headerEnd);
            const QList<QByteArray> lines = head.split('\n');
            if (lines.isEmpty()) {
                socket->disconnectFromHost();
                return;
            }
            const QList<QByteArray> reqParts = lines.first().trimmed().split(' ');
            if (reqParts.size() < 2) {
                socket->disconnectFromHost();
                return;
            }
            const QByteArray method = reqParts[0];
            const QByteArray target = reqParts[1];

            const HttpResponse resp = routeRequest(method, target);
            QByteArray wire;
            wire.reserve(256 + resp.body.size());
            wire.append("HTTP/1.1 ");
            wire.append(QByteArray::number(resp.statusCode));
            wire.append(' ');
            wire.append(resp.reason);
            wire.append("\r\nContent-Type: ");
            wire.append(resp.contentType);
            wire.append("\r\nContent-Length: ");
            wire.append(QByteArray::number(resp.body.size()));
            wire.append("\r\nConnection: close\r\n");
            for (const auto &hdr : resp.extraHeaders) {
                wire.append(hdr.first);
                wire.append(": ");
                wire.append(hdr.second);
                wire.append("\r\n");
            }
            wire.append("\r\n");
            wire.append(resp.body);

            socket->write(wire);
            socket->flush();
            socket->disconnectFromHost();
        });
    }
}

DemoMockServer::HttpResponse DemoMockServer::routeRequest(
    const QByteArray &method,
    const QByteArray &target
) const {
    const int qIdx = target.indexOf('?');
    const QByteArray path = qIdx >= 0 ? target.left(qIdx) : target;
    const QString origin = baseUrl();

    auto jsonOk = [](const QJsonDocument &doc,
                     std::vector<std::pair<QByteArray, QByteArray>> headers = {}) {
        HttpResponse r;
        r.statusCode = 200;
        r.reason = "OK";
        r.contentType = "application/json; charset=utf-8";
        r.extraHeaders = std::move(headers);
        r.body = doc.toJson(QJsonDocument::Compact);
        return r;
    };

    // ---- 1. GitLab (/api/v4/...) ----
    if (method == "GET" && path == "/api/v4/user") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("id"), 101},
            {QStringLiteral("username"), QStringLiteral("elena")},
            {QStringLiteral("name"), QStringLiteral("Elena Vance")},
        }));
    }
    if (method == "GET" && path == "/api/v4/version") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("version"), QStringLiteral("17.8.2-ee")},
        }));
    }
    if (method == "GET" && path == "/api/v4/personal_access_tokens/self") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("scopes"), QJsonArray{QStringLiteral("api"), QStringLiteral("read_user")}},
        }));
    }
    if (method == "GET" && path == "/api/v4/todos") {
        QJsonArray todos{
            QJsonObject{
                {QStringLiteral("id"), 9101},
                {QStringLiteral("state"), QStringLiteral("pending")},
                {QStringLiteral("action_name"), QStringLiteral("review_requested")},
                {QStringLiteral("target_type"), QStringLiteral("MergeRequest")},
                {QStringLiteral("target_url"), QStringLiteral("https://gitlab.example.com/plasma/kwin-wayland/-/merge_requests/418")},
                {QStringLiteral("body"), QStringLiteral("Coalesces fractional-DPI damage regions across Kirigami 6 surfaces on mixed-scale Wayland outputs. Passes KWin compositor frame-timing benchmarks with 18% lower GPU upload bandwidth.")},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(6))},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("username"), QStringLiteral("marcus")},
                    {QStringLiteral("name"), QStringLiteral("Marcus Chen")},
                }},
                {QStringLiteral("project"), QJsonObject{
                    {QStringLiteral("path"), QStringLiteral("kwin-wayland")},
                    {QStringLiteral("path_with_namespace"), QStringLiteral("plasma/kwin-wayland")},
                }},
                {QStringLiteral("target"), QJsonObject{
                    {QStringLiteral("iid"), 418},
                    {QStringLiteral("title"), QStringLiteral("Coalesce fractional-DPI damage regions on mixed-scale Wayland outputs")},
                    {QStringLiteral("state"), QStringLiteral("opened")},
                    {QStringLiteral("draft"), false},
                    {QStringLiteral("user_notes_count"), 12},
                }},
            },
            QJsonObject{
                {QStringLiteral("id"), 9102},
                {QStringLiteral("state"), QStringLiteral("pending")},
                {QStringLiteral("action_name"), QStringLiteral("mentioned")},
                {QStringLiteral("target_type"), QStringLiteral("Issue")},
                {QStringLiteral("target_url"), QStringLiteral("https://gitlab.example.com/forgecue/forgecue-core/-/issues/209")},
                {QStringLiteral("body"), QStringLiteral("@elena Could you confirm KStatusNotifierItem tooltip updates keep Passive status when all alerts are dismissed locally?")},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(19))},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("username"), QStringLiteral("linnea")},
                    {QStringLiteral("name"), QStringLiteral("Linnea Holm")},
                }},
                {QStringLiteral("project"), QJsonObject{
                    {QStringLiteral("path"), QStringLiteral("forgecue-core")},
                    {QStringLiteral("path_with_namespace"), QStringLiteral("forgecue/forgecue-core")},
                }},
                {QStringLiteral("target"), QJsonObject{
                    {QStringLiteral("iid"), 209},
                    {QStringLiteral("title"), QStringLiteral("Verify StatusNotifierItem Passive state after local watermark dismiss")},
                    {QStringLiteral("state"), QStringLiteral("opened")},
                    {QStringLiteral("user_notes_count"), 7},
                }},
            },
            QJsonObject{
                {QStringLiteral("id"), 9103},
                {QStringLiteral("state"), QStringLiteral("pending")},
                {QStringLiteral("action_name"), QStringLiteral("build_failed")},
                {QStringLiteral("target_type"), QStringLiteral("MergeRequest")},
                {QStringLiteral("target_url"), QStringLiteral("https://gitlab.example.com/forgecue/forgecue-core/-/merge_requests/404")},
                {QStringLiteral("body"), QStringLiteral("Pipeline #88412 failed in qt6-kirigami-tests on Fedora 42 runner (QTest::testConfigRoundtrip passed, CABI smoke timed out under heavy load).")},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(44))},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("username"), QStringLiteral("gitlab-ci[bot]")},
                    {QStringLiteral("name"), QStringLiteral("GitLab CI")},
                }},
                {QStringLiteral("project"), QJsonObject{
                    {QStringLiteral("path"), QStringLiteral("forgecue-core")},
                    {QStringLiteral("path_with_namespace"), QStringLiteral("forgecue/forgecue-core")},
                }},
                {QStringLiteral("target"), QJsonObject{
                    {QStringLiteral("iid"), 404},
                    {QStringLiteral("title"), QStringLiteral("Add C99 ABI zero-leak subscription stress harness")},
                    {QStringLiteral("state"), QStringLiteral("opened")},
                    {QStringLiteral("draft"), true},
                    {QStringLiteral("user_notes_count"), 3},
                }},
            },
        };
        return jsonOk(QJsonDocument(todos));
    }
    if (method == "POST" && path.startsWith("/api/v4/todos/") && path.endsWith("/mark_as_done")) {
        return jsonOk(QJsonDocument(QJsonObject{{QStringLiteral("state"), QStringLiteral("done")}}));
    }

    // ---- 2. Bitbucket Data Center (/bbdc/rest/api/1.0/...) ----
    if (method == "GET" && path == "/bbdc/rest/api/1.0/application-properties") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("version"), QStringLiteral("9.4.1")},
        }));
    }
    if (method == "GET" && path == "/bbdc/rest/api/1.0/users") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("values"), QJsonArray{
                QJsonObject{
                    {QStringLiteral("id"), 401},
                    {QStringLiteral("name"), QStringLiteral("elena")},
                    {QStringLiteral("slug"), QStringLiteral("elena")},
                    {QStringLiteral("displayName"), QStringLiteral("Elena Vance")},
                },
            }},
            {QStringLiteral("isLastPage"), true},
        }));
    }
    if (method == "GET" && path == "/bbdc/rest/api/1.0/inbox/pull-requests") {
        QJsonArray prs{
            QJsonObject{
                {QStringLiteral("id"), 742},
                {QStringLiteral("title"), QStringLiteral("Adopt Breeze palette semantic tokens in Kirigami detail cards")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("createdDate"), epochMsMinutesAgo(180)},
                {QStringLiteral("updatedDate"), epochMsMinutesAgo(3)},
                {QStringLiteral("toRef"), QJsonObject{
                    {QStringLiteral("repository"), QJsonObject{
                        {QStringLiteral("slug"), QStringLiteral("plasma-desktop")},
                        {QStringLiteral("project"), QJsonObject{{QStringLiteral("key"), QStringLiteral("KDE")}}},
                        {QStringLiteral("links"), QJsonObject{
                            {QStringLiteral("self"), QJsonArray{
                                QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/KDE/repos/plasma-desktop")}},
                            }},
                        }},
                    }},
                }},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("user"), QJsonObject{
                        {QStringLiteral("name"), QStringLiteral("david")},
                        {QStringLiteral("slug"), QStringLiteral("david")},
                        {QStringLiteral("displayName"), QStringLiteral("David Edmundson")},
                    }},
                }},
                {QStringLiteral("reviewers"), QJsonArray{
                    QJsonObject{
                        {QStringLiteral("user"), QJsonObject{
                            {QStringLiteral("name"), QStringLiteral("marcus")},
                            {QStringLiteral("slug"), QStringLiteral("marcus")},
                            {QStringLiteral("displayName"), QStringLiteral("Marcus Chen")},
                        }},
                        {QStringLiteral("status"), QStringLiteral("APPROVED")},
                        {QStringLiteral("approved"), true},
                    },
                    QJsonObject{
                        {QStringLiteral("user"), QJsonObject{
                            {QStringLiteral("name"), QStringLiteral("linnea")},
                            {QStringLiteral("slug"), QStringLiteral("linnea")},
                            {QStringLiteral("displayName"), QStringLiteral("Linnea Holm")},
                        }},
                        {QStringLiteral("status"), QStringLiteral("NEEDS_WORK")},
                        {QStringLiteral("approved"), false},
                    },
                    QJsonObject{
                        {QStringLiteral("user"), QJsonObject{
                            {QStringLiteral("name"), QStringLiteral("elena")},
                            {QStringLiteral("slug"), QStringLiteral("elena")},
                            {QStringLiteral("displayName"), QStringLiteral("Elena Vance")},
                        }},
                        {QStringLiteral("status"), QStringLiteral("UNAPPROVED")},
                        {QStringLiteral("approved"), false},
                    },
                }},
                {QStringLiteral("links"), QJsonObject{
                    {QStringLiteral("self"), QJsonArray{
                        QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/KDE/repos/plasma-desktop/pull-requests/742")}},
                    }},
                }},
            },
        };
        return jsonOk(
            QJsonDocument(QJsonObject{
                {QStringLiteral("values"), prs},
                {QStringLiteral("isLastPage"), true},
            }),
            {
                {"X-AUSERNAME", "elena"},
                {"X-AUSERID", "401"},
            }
        );
    }

    // ---- 3. Sentry (/api/0/...) ----
    if (method == "GET" && (path == "/api/0/users/me/" || path == "/api/0/users/me")) {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("id"), QStringLiteral("42")},
            {QStringLiteral("username"), QStringLiteral("elena")},
            {QStringLiteral("name"), QStringLiteral("Elena Vance")},
            {QStringLiteral("email"), QStringLiteral("elena@forgecue.dev")},
        }));
    }
    if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations")) {
        return jsonOk(QJsonDocument(QJsonArray{
            QJsonObject{
                {QStringLiteral("slug"), QStringLiteral("forgecue-prod")},
                {QStringLiteral("links"), QJsonObject{
                    {QStringLiteral("organizationUrl"), QStringLiteral("https://sentry.io/organizations/forgecue-prod/")},
                    {QStringLiteral("regionUrl"), origin},
                }},
            },
        }));
    }
    if (method == "GET" && path.startsWith("/api/0/organizations/forgecue-prod/issues")) {
        return jsonOk(QJsonDocument(QJsonArray{
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("88201")},
                {QStringLiteral("shortId"), QStringLiteral("FORGECUE-981")},
                {QStringLiteral("title"), QStringLiteral("TimeoutError: GraphQL enrichment connection pool exhausted")},
                {QStringLiteral("culprit"), QStringLiteral("forgecue_adapters::github::graphql::enrich_batch")},
                {QStringLiteral("permalink"), QStringLiteral("https://sentry.io/organizations/forgecue-prod/issues/88201/")},
                {QStringLiteral("level"), QStringLiteral("fatal")},
                {QStringLiteral("status"), QStringLiteral("unresolved")},
                {QStringLiteral("count"), QStringLiteral("1,428")},
                {QStringLiteral("userCount"), 312},
                {QStringLiteral("lastSeen"), QString::fromUtf8(isoMinutesAgo(11))},
                {QStringLiteral("project"), QJsonObject{{QStringLiteral("slug"), QStringLiteral("sync-worker")}}},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("88194")},
                {QStringLiteral("shortId"), QStringLiteral("FORGECUE-974")},
                {QStringLiteral("title"), QStringLiteral("SQLite busy lock exceeded 5000ms during burst refresh")},
                {QStringLiteral("culprit"), QStringLiteral("forgecue_core::storage::upsert_notifications")},
                {QStringLiteral("permalink"), QStringLiteral("https://sentry.io/organizations/forgecue-prod/issues/88194/")},
                {QStringLiteral("level"), QStringLiteral("error")},
                {QStringLiteral("status"), QStringLiteral("unresolved")},
                {QStringLiteral("count"), QStringLiteral("89")},
                {QStringLiteral("userCount"), 24},
                {QStringLiteral("lastSeen"), QString::fromUtf8(isoMinutesAgo(62))},
                {QStringLiteral("project"), QJsonObject{{QStringLiteral("slug"), QStringLiteral("desktop-core")}}},
            },
        }));
    }
    if (method == "PUT" && path.startsWith("/api/0/organizations/forgecue-prod/issues/")) {
        return jsonOk(QJsonDocument(QJsonObject{{QStringLiteral("status"), QStringLiteral("resolved")}}));
    }

    // ---- 4. Gotify (/gotify/...) ----
    if (method == "GET" && path == "/gotify/current/user") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("id"), 7},
            {QStringLiteral("name"), QStringLiteral("homelab-ops")},
        }));
    }
    if (method == "GET" && path == "/gotify/version") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("version"), QStringLiteral("2.6.1")},
        }));
    }
    if (method == "GET" && path == "/gotify/application") {
        return jsonOk(QJsonDocument(QJsonArray{
            QJsonObject{{QStringLiteral("id"), 3}, {QStringLiteral("name"), QStringLiteral("CI Build Cluster")}},
            QJsonObject{{QStringLiteral("id"), 5}, {QStringLiteral("name"), QStringLiteral("Release Pipeline")}},
        }));
    }
    if (method == "GET" && path == "/gotify/message") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("messages"), QJsonArray{
                QJsonObject{
                    {QStringLiteral("id"), 501},
                    {QStringLiteral("appid"), 3},
                    {QStringLiteral("title"), QStringLiteral("Fedora 42 Plasma 6 nightly build failed on aarch64")},
                    {QStringLiteral("message"), QStringLiteral("Ninja target forgecue-kde exited non-zero on runner-eu-04 while running QTest suite.")},
                    {QStringLiteral("priority"), 8},
                    {QStringLiteral("date"), QString::fromUtf8(isoMinutesAgo(27))},
                },
                QJsonObject{
                    {QStringLiteral("id"), 502},
                    {QStringLiteral("appid"), 5},
                    {QStringLiteral("title"), QStringLiteral("forgecue-v0.6.0-rc2 packages signed and mirrored")},
                    {QStringLiteral("message"), QStringLiteral("Flatpak, RPM, and AppImage artifacts verified against SHA-256 checksums.")},
                    {QStringLiteral("priority"), 4},
                    {QStringLiteral("date"), QString::fromUtf8(isoMinutesAgo(95))},
                },
            }},
            {QStringLiteral("paging"), QJsonObject{{QStringLiteral("since"), 0}}},
        }));
    }
    if (method == "DELETE" && path.startsWith("/gotify/message/")) {
        return jsonOk(QJsonDocument(QJsonObject{}));
    }

    // ---- 5. Atom 1.0 Feed (/feed.xml) ----
    if (method == "GET" && path == "/feed.xml") {
        HttpResponse r;
        r.statusCode = 200;
        r.reason = "OK";
        r.contentType = "application/atom+xml; charset=utf-8";
        const QString t1 = QString::fromUtf8(isoMinutesAgo(35));
        const QString t2 = QString::fromUtf8(isoMinutesAgo(150));
        const QString xml = QStringLiteral(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            "<feed xmlns=\"http://www.w3.org/2005/Atom\">\n"
            "  <title>KDE Plasma Releases</title>\n"
            "  <id>urn:forgecue:demo:kde-releases</id>\n"
            "  <updated>%1</updated>\n"
            "  <link href=\"https://kde.org/announcements/\" rel=\"alternate\"/>\n"
            "  <entry>\n"
            "    <title>Plasma 6.3.4 Bugfix Release with Kirigami 6.12 Enhancements</title>\n"
            "    <id>urn:forgecue:demo:plasma-6-3-4</id>\n"
            "    <updated>%1</updated>\n"
            "    <author><name>KDE Release Team</name></author>\n"
            "    <link href=\"https://kde.org/announcements/plasma/6/6.3.4/\" rel=\"alternate\"/>\n"
            "    <category term=\"Plasma 6\"/>\n"
            "    <category term=\"Kirigami\"/>\n"
            "    <category term=\"Wayland\"/>\n"
            "    <summary>Includes Breeze high-contrast refinements, smoother QQC2 desktop style transitions, and fractional scaling fixes.</summary>\n"
            "  </entry>\n"
            "  <entry>\n"
            "    <title>Qt 6.8.3 LTS Security &amp; Wayland Compositor Advisory</title>\n"
            "    <id>urn:forgecue:demo:qt-6-8-3</id>\n"
            "    <updated>%2</updated>\n"
            "    <author><name>Qt Project</name></author>\n"
            "    <link href=\"https://www.qt.io/blog/qt-6.8.3-released\" rel=\"alternate\"/>\n"
            "    <category term=\"Qt 6\"/>\n"
            "    <category term=\"Security\"/>\n"
            "    <summary>Addresses clipboard drag-and-drop race conditions and improves software llvmpipe frame pacing.</summary>\n"
            "  </entry>\n"
            "</feed>\n"
        ).arg(t1, t2);
        r.body = xml.toUtf8();
        return r;
    }

    HttpResponse notFound;
    notFound.statusCode = 404;
    notFound.reason = "Not Found";
    notFound.body = R"({"error":"not found"})";
    return notFound;
}

} // namespace forgecue

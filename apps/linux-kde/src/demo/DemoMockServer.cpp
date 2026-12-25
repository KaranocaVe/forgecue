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
        auto *handled = new bool(false);
        connect(socket, &QTcpSocket::disconnected, socket, [socket, buf, handled]() {
            delete buf;
            delete handled;
            socket->deleteLater();
        });
        connect(socket, &QTcpSocket::readyRead, this, [this, socket, buf, handled]() {
            if (*handled) {
                return;
            }
            buf->append(socket->readAll());
            const int headerEnd = buf->indexOf("\r\n\r\n");
            if (headerEnd < 0) {
                return;
            }
            const QByteArray head = buf->left(headerEnd);
            const QList<QByteArray> lines = head.split('\n');
            if (lines.isEmpty()) {
                *handled = true;
                socket->disconnectFromHost();
                return;
            }

            int contentLength = 0;
            for (int i = 1; i < lines.size(); ++i) {
                const QByteArray line = lines[i].trimmed();
                const int colon = line.indexOf(':');
                if (colon > 0) {
                    const QByteArray key = line.left(colon).trimmed().toLower();
                    if (key == "content-length") {
                        contentLength = qMax(0, line.mid(colon + 1).trimmed().toInt());
                    }
                }
            }

            const int bodyStart = headerEnd + 4;
            if (buf->size() < bodyStart + contentLength) {
                return;
            }

            *handled = true;
            const QList<QByteArray> reqParts = lines.first().trimmed().split(' ');
            if (reqParts.size() < 2) {
                socket->disconnectFromHost();
                return;
            }
            const QByteArray method = reqParts[0];
            const QByteArray target = reqParts[1];
            const QByteArray body = contentLength > 0 ? buf->mid(bodyStart, contentLength) : QByteArray();

            const HttpResponse resp = routeRequest(method, target, body);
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

QJsonObject DemoMockServer::buildGitHubGraphQlResponse(const QByteArray &body) const {
    const auto reqObj = QJsonDocument::fromJson(body).object();
    const auto vars = reqObj.value(QStringLiteral("variables")).toObject();

    auto makeActor = [](const QString &login, const QString &name, const QString &type = QStringLiteral("User")) {
        return QJsonObject{
            {QStringLiteral("login"), login},
            {QStringLiteral("name"), name},
            {QStringLiteral("htmlUrl"), QStringLiteral("https://github.com/%1").arg(login)},
            {QStringLiteral("avatarUrl"), QString()},
            {QStringLiteral("type"), type},
        };
    };

    auto makeReactionGroups = [](int thumbsUp, int rocket, int hooray, int eyes = 0) {
        QJsonArray arr;
        if (thumbsUp > 0) {
            arr.append(QJsonObject{
                {QStringLiteral("content"), QStringLiteral("THUMBS_UP")},
                {QStringLiteral("reactors"), QJsonObject{{QStringLiteral("totalCount"), thumbsUp}}},
            });
        }
        if (rocket > 0) {
            arr.append(QJsonObject{
                {QStringLiteral("content"), QStringLiteral("ROCKET")},
                {QStringLiteral("reactors"), QJsonObject{{QStringLiteral("totalCount"), rocket}}},
            });
        }
        if (hooray > 0) {
            arr.append(QJsonObject{
                {QStringLiteral("content"), QStringLiteral("HOORAY")},
                {QStringLiteral("reactors"), QJsonObject{{QStringLiteral("totalCount"), hooray}}},
            });
        }
        if (eyes > 0) {
            arr.append(QJsonObject{
                {QStringLiteral("content"), QStringLiteral("EYES")},
                {QStringLiteral("reactors"), QJsonObject{{QStringLiteral("totalCount"), eyes}}},
            });
        }
        return arr;
    };

    auto makeThread = [&](const QString &authorLogin, const QString &authorName, bool resolved) {
        return QJsonObject{
            {QStringLiteral("isResolved"), resolved},
            {QStringLiteral("comments"), QJsonObject{
                {QStringLiteral("nodes"), QJsonArray{
                    QJsonObject{{QStringLiteral("author"), makeActor(authorLogin, authorName)}},
                }},
            }},
        };
    };

    QJsonObject data;
    for (int idx = 0; idx < 64; ++idx) {
        const QString numKey = QStringLiteral("number%1").arg(idx);
        if (!vars.contains(numKey)) {
            break;
        }
        const int number = vars.value(numKey).toInt();
        const QString alias = QStringLiteral("node%1").arg(idx);

        if (number == 1186) {
            const QJsonArray reactions1186 = makeReactionGroups(9, 5, 3);
            const QJsonObject pr1186{
                {QStringLiteral("__typename"), QStringLiteral("PullRequest")},
                {QStringLiteral("number"), 1186},
                {QStringLiteral("title"), QStringLiteral("Adopt Breeze semantic ColorSet tokens & Dolphin status bar in Kirigami 6 inbox")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1186")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("merged"), false},
                {QStringLiteral("isDraft"), false},
                {QStringLiteral("isInMergeQueue"), false},
                {QStringLiteral("reviewDecision"), QStringLiteral("CHANGES_REQUESTED")},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Plasma 6.6.4")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("elena"), QStringLiteral("Elena Vance"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 12},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("updatedAt"), QString::fromUtf8(isoMinutesAgo(2))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1186#issuecomment-881186")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 17}}},
                            {QStringLiteral("reactionGroups"), reactions1186},
                        },
                    }},
                }},
                {QStringLiteral("reviewRequests"), QJsonObject{
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("requestedReviewer"), QJsonObject{
                                {QStringLiteral("__typename"), QStringLiteral("User")},
                                {QStringLiteral("login"), QStringLiteral("elena")},
                            }},
                        },
                    }},
                }},
                {QStringLiteral("reviews"), QJsonObject{
                    {QStringLiteral("totalCount"), 3},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("APPROVED")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(18))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1186#pullrequestreview-101")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"))},
                        },
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("CHANGES_REQUESTED")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(5))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1186#pullrequestreview-102")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"))},
                        },
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("PENDING")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(12))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1186#pullrequestreview-103")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("david"), QStringLiteral("David Edmundson"))},
                        },
                    }},
                }},
                {QStringLiteral("reviewThreads"), QJsonObject{
                    {QStringLiteral("nodes"), QJsonArray{
                        makeThread(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"), true),
                        makeThread(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"), true),
                        makeThread(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"), true),
                        makeThread(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"), true),
                        makeThread(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"), true),
                        makeThread(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"), false),
                    }},
                }},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 4},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Kirigami 6")}, {QStringLiteral("color"), QStringLiteral("3daee9")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Breeze")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Wayland")}, {QStringLiteral("color"), QStringLiteral("9b59b6")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("UX Polish")}, {QStringLiteral("color"), QStringLiteral("f67400")}},
                    }},
                }},
                {QStringLiteral("closingIssuesReferences"), QJsonObject{
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("number"), 1142}, {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/issues/1142")}},
                        QJsonObject{{QStringLiteral("number"), 1159}, {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/issues/1159")}},
                    }},
                }},
                {QStringLiteral("stackEntry"), QJsonObject{
                    {QStringLiteral("position"), 2},
                    {QStringLiteral("stack"), QJsonObject{{QStringLiteral("size"), 3}}},
                }},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 17}}},
                {QStringLiteral("reactionGroups"), reactions1186},
                {QStringLiteral("statusCheckRollup"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("FAILURE")},
                    {QStringLiteral("contexts"), QJsonObject{
                        {QStringLiteral("checkRunCountsByState"), QJsonArray{
                            QJsonObject{{QStringLiteral("state"), QStringLiteral("SUCCESS")}, {QStringLiteral("count"), 13}},
                            QJsonObject{{QStringLiteral("state"), QStringLiteral("FAILURE")}, {QStringLiteral("count"), 1}},
                        }},
                        {QStringLiteral("statusContextCountsByState"), QJsonArray{
                            QJsonObject{{QStringLiteral("state"), QStringLiteral("SUCCESS")}, {QStringLiteral("count"), 1}},
                        }},
                    }},
                }},
            };
            data.insert(alias, QJsonObject{{QStringLiteral("pullRequest"), pr1186}});
        } else if (number == 1182) {
            const QJsonArray reactions1182 = makeReactionGroups(6, 2, 0);
            const QJsonObject pr1182{
                {QStringLiteral("__typename"), QStringLiteral("PullRequest")},
                {QStringLiteral("number"), 1182},
                {QStringLiteral("title"), QStringLiteral("Align Kirigami PageRow header chrome across adaptive column layouts")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1182")},
                {QStringLiteral("state"), QStringLiteral("MERGED")},
                {QStringLiteral("merged"), true},
                {QStringLiteral("isDraft"), false},
                {QStringLiteral("isInMergeQueue"), false},
                {QStringLiteral("reviewDecision"), QStringLiteral("APPROVED")},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Plasma 6.6.4")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 6},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("updatedAt"), QString::fromUtf8(isoMinutesAgo(52))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1182#issuecomment-881182")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("david"), QStringLiteral("David Edmundson"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 8}}},
                            {QStringLiteral("reactionGroups"), reactions1182},
                        },
                    }},
                }},
                {QStringLiteral("reviewRequests"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reviews"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("APPROVED")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(55))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/pull/1182#pullrequestreview-201")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("david"), QStringLiteral("David Edmundson"))},
                        },
                    }},
                }},
                {QStringLiteral("reviewThreads"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Kirigami 6")}, {QStringLiteral("color"), QStringLiteral("3daee9")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Breeze")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                    }},
                }},
                {QStringLiteral("closingIssuesReferences"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 8}}},
                {QStringLiteral("reactionGroups"), reactions1182},
                {QStringLiteral("statusCheckRollup"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("SUCCESS")},
                    {QStringLiteral("contexts"), QJsonObject{
                        {QStringLiteral("checkRunCountsByState"), QJsonArray{
                            QJsonObject{{QStringLiteral("state"), QStringLiteral("SUCCESS")}, {QStringLiteral("count"), 12}},
                        }},
                        {QStringLiteral("statusContextCountsByState"), QJsonArray{}},
                    }},
                }},
            };
            data.insert(alias, QJsonObject{{QStringLiteral("pullRequest"), pr1182}});
        } else if (number == 1142) {
            const QJsonArray reactions1142 = makeReactionGroups(11, 0, 0, 4);
            const QJsonObject issue1142{
                {QStringLiteral("__typename"), QStringLiteral("Issue")},
                {QStringLiteral("number"), 1142},
                {QStringLiteral("title"), QStringLiteral("Support keyboard-first J/K triage and multi-select batch actions in Plasma 6")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/issues/1142")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("stateReason"), QJsonValue::Null},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Plasma 6.6.4")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 9},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("url"), QStringLiteral("https://github.com/KDE/plasma-desktop/issues/1142#issuecomment-881142")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("david"), QStringLiteral("David Edmundson"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 15}}},
                            {QStringLiteral("reactionGroups"), reactions1142},
                        },
                    }},
                }},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Kirigami 6")}, {QStringLiteral("color"), QStringLiteral("3daee9")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("Accessibility")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                    }},
                }},
                {QStringLiteral("issueType"), QJsonObject{
                    {QStringLiteral("name"), QStringLiteral("Enhancement")},
                    {QStringLiteral("color"), QStringLiteral("BLUE")},
                }},
                {QStringLiteral("status"), QJsonObject{
                    {QStringLiteral("name"), QStringLiteral("In Progress")},
                    {QStringLiteral("category"), QJsonObject{
                        {QStringLiteral("key"), QStringLiteral("started")},
                        {QStringLiteral("state"), QStringLiteral("OPEN")},
                    }},
                }},
                {QStringLiteral("subIssuesSummary"), QJsonObject{
                    {QStringLiteral("total"), 5},
                    {QStringLiteral("completed"), 4},
                    {QStringLiteral("percentCompleted"), 80},
                }},
                {QStringLiteral("issueFieldValues"), QJsonObject{
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("__typename"), QStringLiteral("IssueFieldSingleSelectValue")},
                            {QStringLiteral("name"), QStringLiteral("High")},
                            {QStringLiteral("color"), QStringLiteral("ORANGE")},
                            {QStringLiteral("field"), QJsonObject{{QStringLiteral("name"), QStringLiteral("Priority")}}},
                        },
                        QJsonObject{
                            {QStringLiteral("__typename"), QStringLiteral("IssueFieldTextValue")},
                            {QStringLiteral("textValue"), QStringLiteral("Kirigami 6.25 / Breeze")},
                            {QStringLiteral("field"), QJsonObject{{QStringLiteral("name"), QStringLiteral("Component")}}},
                        },
                    }},
                }},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 15}}},
                {QStringLiteral("reactionGroups"), reactions1142},
            };
            data.insert(alias, QJsonObject{{QStringLiteral("issue"), issue1142}});
        }
    }

    return QJsonObject{{QStringLiteral("data"), data}};
}

DemoMockServer::HttpResponse DemoMockServer::routeRequest(
    const QByteArray &method,
    const QByteArray &target,
    const QByteArray &body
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

    // ---- 0. GitHub REST + GraphQL (via loopback githubApiBaseOverride) ----
    if (method == "GET" && path == "/user") {
        return jsonOk(
            QJsonDocument(QJsonObject{
                {QStringLiteral("id"), 1001},
                {QStringLiteral("login"), QStringLiteral("elena")},
                {QStringLiteral("name"), QStringLiteral("Elena Vance")},
            }),
            {
                {"X-OAuth-Scopes", "notifications, read:user, repo"},
            }
        );
    }
    if (method == "GET" && path == "/notifications") {
        const QJsonObject kdeRepo{
            {QStringLiteral("name"), QStringLiteral("plasma-desktop")},
            {QStringLiteral("full_name"), QStringLiteral("KDE/plasma-desktop")},
            {QStringLiteral("html_url"), QStringLiteral("https://github.com/KDE/plasma-desktop")},
            {QStringLiteral("owner"), QJsonObject{
                {QStringLiteral("login"), QStringLiteral("KDE")},
                {QStringLiteral("type"), QStringLiteral("Organization")},
            }},
        };
        QJsonArray items{
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-1186")},
                {QStringLiteral("unread"), true},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(2))},
                {QStringLiteral("reason"), QStringLiteral("review_requested")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("Adopt Breeze semantic ColorSet tokens & Dolphin status bar in Kirigami 6 inbox")},
                    {QStringLiteral("type"), QStringLiteral("PullRequest")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/KDE/plasma-desktop/pulls/1186").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/KDE/plasma-desktop/issues/comments/881186").arg(origin)},
                }},
                {QStringLiteral("repository"), kdeRepo},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-1142")},
                {QStringLiteral("unread"), true},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(15))},
                {QStringLiteral("reason"), QStringLiteral("mention")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("Support keyboard-first J/K triage and multi-select batch actions in Plasma 6")},
                    {QStringLiteral("type"), QStringLiteral("Issue")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/KDE/plasma-desktop/issues/1142").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/KDE/plasma-desktop/issues/comments/881142").arg(origin)},
                }},
                {QStringLiteral("repository"), kdeRepo},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-1182")},
                {QStringLiteral("unread"), false},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(52))},
                {QStringLiteral("reason"), QStringLiteral("subscribed")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("Align Kirigami PageRow header chrome across adaptive column layouts")},
                    {QStringLiteral("type"), QStringLiteral("PullRequest")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/KDE/plasma-desktop/pulls/1182").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/KDE/plasma-desktop/issues/comments/881182").arg(origin)},
                }},
                {QStringLiteral("repository"), kdeRepo},
            },
        };
        return jsonOk(QJsonDocument(items), {{"X-Poll-Interval", "60"}});
    }
    if (method == "POST" && path == "/graphql") {
        return jsonOk(QJsonDocument(buildGitHubGraphQlResponse(body)));
    }
    if ((method == "PATCH" || method == "DELETE" || method == "PUT")
        && path.startsWith("/notifications/threads/")) {
        HttpResponse r;
        r.statusCode = 205;
        r.reason = "Reset Content";
        r.contentType = "application/json; charset=utf-8";
        return r;
    }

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
                {QStringLiteral("title"), QStringLiteral("Refine Breeze Dark hairline contrast in QQC2 FormCard borders")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("createdDate"), epochMsMinutesAgo(180)},
                {QStringLiteral("updatedDate"), epochMsMinutesAgo(9)},
                {QStringLiteral("toRef"), QJsonObject{
                    {QStringLiteral("repository"), QJsonObject{
                        {QStringLiteral("slug"), QStringLiteral("breeze-theme")},
                        {QStringLiteral("project"), QJsonObject{{QStringLiteral("key"), QStringLiteral("KDE")}}},
                        {QStringLiteral("links"), QJsonObject{
                            {QStringLiteral("self"), QJsonArray{
                                QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/KDE/repos/breeze-theme")}},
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
                        QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/KDE/repos/breeze-theme/pull-requests/742")}},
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
            "    <title>Plasma 6.6.4 Bugfix Release with Kirigami 6.25 Enhancements</title>\n"
            "    <id>urn:forgecue:demo:plasma-6-6-4</id>\n"
            "    <updated>%1</updated>\n"
            "    <author><name>KDE Release Team</name></author>\n"
            "    <link href=\"https://kde.org/announcements/plasma/6/6.6.4/\" rel=\"alternate\"/>\n"
            "    <category term=\"Plasma 6\"/>\n"
            "    <category term=\"Kirigami\"/>\n"
            "    <category term=\"Wayland\"/>\n"
            "    <summary>Includes Breeze high-contrast refinements, smoother QQC2 desktop style transitions, and fractional scaling fixes.</summary>\n"
            "  </entry>\n"
            "  <entry>\n"
            "    <title>Qt 6.10.2 LTS Security &amp; Wayland Compositor Advisory</title>\n"
            "    <id>urn:forgecue:demo:qt-6-10-2</id>\n"
            "    <updated>%2</updated>\n"
            "    <author><name>Qt Project</name></author>\n"
            "    <link href=\"https://www.qt.io/blog/qt-6.10.2-released\" rel=\"alternate\"/>\n"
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

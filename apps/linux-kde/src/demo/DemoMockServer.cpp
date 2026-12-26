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

        if (number == 666) {
            const QJsonArray reactions666 = makeReactionGroups(19, 8, 5);
            const QJsonObject pr666{
                {QStringLiteral("__typename"), QStringLiteral("PullRequest")},
                {QStringLiteral("number"), 666},
                {QStringLiteral("title"), QStringLiteral("chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/pull/666")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("merged"), false},
                {QStringLiteral("isDraft"), false},
                {QStringLiteral("isInMergeQueue"), false},
                {QStringLiteral("reviewDecision"), QStringLiteral("CHANGES_REQUESTED")},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Y2K38 Readiness")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("archaeologist"), QStringLiteral("Linnea Holm"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 12},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("updatedAt"), QString::fromUtf8(isoMinutesAgo(2))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/pull/666#issuecomment-880666")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("archaeologist"), QStringLiteral("Linnea Holm"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 32}}},
                            {QStringLiteral("reactionGroups"), reactions666},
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
                            {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/pull/666#pullrequestreview-101")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"))},
                        },
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("CHANGES_REQUESTED")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(5))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/pull/666#pullrequestreview-102")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("linnea"), QStringLiteral("Linnea Holm"))},
                        },
                        QJsonObject{
                            {QStringLiteral("state"), QStringLiteral("PENDING")},
                            {QStringLiteral("submittedAt"), QString::fromUtf8(isoMinutesAgo(12))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/pull/666#pullrequestreview-103")},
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
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("load-bearing")}, {QStringLiteral("color"), QStringLiteral("3daee9")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("black-magic")}, {QStringLiteral("color"), QStringLiteral("9b59b6")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("do-not-touch")}, {QStringLiteral("color"), QStringLiteral("f67400")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("legacy")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                    }},
                }},
                {QStringLiteral("closingIssuesReferences"), QJsonObject{
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("number"), 1998}, {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/issues/1998")}},
                        QJsonObject{{QStringLiteral("number"), 1999}, {QStringLiteral("url"), QStringLiteral("https://github.com/legacy/cobol-core/issues/1999")}},
                    }},
                }},
                {QStringLiteral("stackEntry"), QJsonObject{
                    {QStringLiteral("position"), 2},
                    {QStringLiteral("stack"), QJsonObject{{QStringLiteral("size"), 3}}},
                }},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 32}}},
                {QStringLiteral("reactionGroups"), reactions666},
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
            data.insert(alias, QJsonObject{{QStringLiteral("pullRequest"), pr666}});
        } else if (number == 2026) {
            const QJsonArray reactions2026 = makeReactionGroups(14, 9, 4);
            const QJsonObject pr2026{
                {QStringLiteral("__typename"), QStringLiteral("PullRequest")},
                {QStringLiteral("number"), 2026},
                {QStringLiteral("title"), QStringLiteral("refactor: replace 40,000 lines of prompt engineering with an if-statement")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/ai-hype/agi-wrapper/pull/2026")},
                {QStringLiteral("state"), QStringLiteral("MERGED")},
                {QStringLiteral("merged"), true},
                {QStringLiteral("isDraft"), false},
                {QStringLiteral("isInMergeQueue"), false},
                {QStringLiteral("reviewDecision"), QStringLiteral("APPROVED")},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Series B Buzzwords")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 6},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("updatedAt"), QString::fromUtf8(isoMinutesAgo(52))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/ai-hype/agi-wrapper/pull/2026#issuecomment-882026")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("marcus"), QStringLiteral("Marcus Chen"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 27}}},
                            {QStringLiteral("reactionGroups"), reactions2026},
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
                            {QStringLiteral("url"), QStringLiteral("https://github.com/ai-hype/agi-wrapper/pull/2026#pullrequestreview-201")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("david"), QStringLiteral("David Edmundson"))},
                        },
                    }},
                }},
                {QStringLiteral("reviewThreads"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("cost-savings")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("vibes-verified")}, {QStringLiteral("color"), QStringLiteral("3daee9")}},
                    }},
                }},
                {QStringLiteral("closingIssuesReferences"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 27}}},
                {QStringLiteral("reactionGroups"), reactions2026},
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
            data.insert(alias, QJsonObject{{QStringLiteral("pullRequest"), pr2026}});
        } else if (number == 1337) {
            const QJsonArray reactions1337 = makeReactionGroups(11, 4, 2);
            const QJsonObject pr1337{
                {QStringLiteral("__typename"), QStringLiteral("PullRequest")},
                {QStringLiteral("number"), 1337},
                {QStringLiteral("title"), QStringLiteral("fix: silence the borrow checker by cloning the entire universe")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/compiler-club/borrow-therapy/pull/1337")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("merged"), false},
                {QStringLiteral("isDraft"), false},
                {QStringLiteral("isInMergeQueue"), false},
                {QStringLiteral("reviewDecision"), QStringLiteral("REVIEW_REQUIRED")},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Zero-Copy Eventually")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("clone-enjoyer"), QStringLiteral("Nadia Lind"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 7},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("updatedAt"), QString::fromUtf8(isoMinutesAgo(38))},
                            {QStringLiteral("url"), QStringLiteral("https://github.com/compiler-club/borrow-therapy/pull/1337#issuecomment-881337")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("clone-enjoyer"), QStringLiteral("Nadia Lind"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 17}}},
                            {QStringLiteral("reactionGroups"), reactions1337},
                        },
                    }},
                }},
                {QStringLiteral("reviewRequests"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reviews"), QJsonObject{{QStringLiteral("totalCount"), 0}, {QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reviewThreads"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("arc-mutex-clone")}, {QStringLiteral("color"), QStringLiteral("9b59b6")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("yolo")}, {QStringLiteral("color"), QStringLiteral("f67400")}},
                    }},
                }},
                {QStringLiteral("closingIssuesReferences"), QJsonObject{{QStringLiteral("nodes"), QJsonArray{}}}},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 17}}},
                {QStringLiteral("reactionGroups"), reactions1337},
                {QStringLiteral("statusCheckRollup"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("SUCCESS")},
                    {QStringLiteral("contexts"), QJsonObject{
                        {QStringLiteral("checkRunCountsByState"), QJsonArray{
                            QJsonObject{{QStringLiteral("state"), QStringLiteral("SUCCESS")}, {QStringLiteral("count"), 9}},
                        }},
                        {QStringLiteral("statusContextCountsByState"), QJsonArray{}},
                    }},
                }},
            };
            data.insert(alias, QJsonObject{{QStringLiteral("pullRequest"), pr1337}});
        } else if (number == 1) {
            const QJsonArray reactions1 = makeReactionGroups(21, 0, 0, 8);
            const QJsonObject issue1{
                {QStringLiteral("__typename"), QStringLiteral("Issue")},
                {QStringLiteral("number"), 1},
                {QStringLiteral("title"), QStringLiteral("Help: stuck inside Vim since 2019, please send rescue")},
                {QStringLiteral("url"), QStringLiteral("https://github.com/dotfiles/vim-escape/issues/1")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("stateReason"), QJsonValue::Null},
                {QStringLiteral("milestone"), QJsonObject{
                    {QStringLiteral("state"), QStringLiteral("OPEN")},
                    {QStringLiteral("title"), QStringLiteral("Exit Code 0")},
                }},
                {QStringLiteral("author"), makeActor(QStringLiteral("trapped-in-normal"), QStringLiteral("Sam Patel"))},
                {QStringLiteral("comments"), QJsonObject{
                    {QStringLiteral("totalCount"), 9},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{
                            {QStringLiteral("url"), QStringLiteral("https://github.com/dotfiles/vim-escape/issues/1#issuecomment-880001")},
                            {QStringLiteral("author"), makeActor(QStringLiteral("trapped-in-normal"), QStringLiteral("Sam Patel"))},
                            {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 29}}},
                            {QStringLiteral("reactionGroups"), reactions1},
                        },
                    }},
                }},
                {QStringLiteral("labels"), QJsonObject{
                    {QStringLiteral("totalCount"), 2},
                    {QStringLiteral("nodes"), QJsonArray{
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("sos")}, {QStringLiteral("color"), QStringLiteral("da4453")}},
                        QJsonObject{{QStringLiteral("name"), QStringLiteral("good-first-issue")}, {QStringLiteral("color"), QStringLiteral("27ae60")}},
                    }},
                }},
                {QStringLiteral("issueType"), QJsonObject{
                    {QStringLiteral("name"), QStringLiteral("Support")},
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
                            {QStringLiteral("textValue"), QStringLiteral(":q!")},
                            {QStringLiteral("field"), QJsonObject{{QStringLiteral("name"), QStringLiteral("Workaround")}}},
                        },
                    }},
                }},
                {QStringLiteral("reactions"), QJsonObject{{QStringLiteral("totalCount"), 29}}},
                {QStringLiteral("reactionGroups"), reactions1},
            };
            data.insert(alias, QJsonObject{{QStringLiteral("issue"), issue1}});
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
        auto makeRepo = [](const QString &owner, const QString &name) {
            const QString full = QStringLiteral("%1/%2").arg(owner, name);
            return QJsonObject{
                {QStringLiteral("name"), name},
                {QStringLiteral("full_name"), full},
                {QStringLiteral("html_url"), QStringLiteral("https://github.com/%1").arg(full)},
                {QStringLiteral("owner"), QJsonObject{
                    {QStringLiteral("login"), owner},
                    {QStringLiteral("type"), QStringLiteral("Organization")},
                }},
            };
        };
        QJsonArray items{
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-666")},
                {QStringLiteral("unread"), true},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(2))},
                {QStringLiteral("reason"), QStringLiteral("review_requested")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("chore: remove load-bearing TODO comment from 1998 (DO NOT MERGE)")},
                    {QStringLiteral("type"), QStringLiteral("PullRequest")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/legacy/cobol-core/pulls/666").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/legacy/cobol-core/issues/comments/880666").arg(origin)},
                }},
                {QStringLiteral("repository"), makeRepo(QStringLiteral("legacy"), QStringLiteral("cobol-core"))},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-1")},
                {QStringLiteral("unread"), true},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(15))},
                {QStringLiteral("reason"), QStringLiteral("mention")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("Help: stuck inside Vim since 2019, please send rescue")},
                    {QStringLiteral("type"), QStringLiteral("Issue")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/dotfiles/vim-escape/issues/1").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/dotfiles/vim-escape/issues/comments/880001").arg(origin)},
                }},
                {QStringLiteral("repository"), makeRepo(QStringLiteral("dotfiles"), QStringLiteral("vim-escape"))},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-1337")},
                {QStringLiteral("unread"), true},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(38))},
                {QStringLiteral("reason"), QStringLiteral("review_requested")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("fix: silence the borrow checker by cloning the entire universe")},
                    {QStringLiteral("type"), QStringLiteral("PullRequest")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/compiler-club/borrow-therapy/pulls/1337").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/compiler-club/borrow-therapy/issues/comments/881337").arg(origin)},
                }},
                {QStringLiteral("repository"), makeRepo(QStringLiteral("compiler-club"), QStringLiteral("borrow-therapy"))},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("gh-2026")},
                {QStringLiteral("unread"), false},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(52))},
                {QStringLiteral("reason"), QStringLiteral("subscribed")},
                {QStringLiteral("subject"), QJsonObject{
                    {QStringLiteral("title"), QStringLiteral("refactor: replace 40,000 lines of prompt engineering with an if-statement")},
                    {QStringLiteral("type"), QStringLiteral("PullRequest")},
                    {QStringLiteral("url"), QStringLiteral("%1/repos/ai-hype/agi-wrapper/pulls/2026").arg(origin)},
                    {QStringLiteral("latest_comment_url"), QStringLiteral("%1/repos/ai-hype/agi-wrapper/issues/comments/882026").arg(origin)},
                }},
                {QStringLiteral("repository"), makeRepo(QStringLiteral("ai-hype"), QStringLiteral("agi-wrapper"))},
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
                {QStringLiteral("target_url"), QStringLiteral("https://gitlab.example.com/friday-ops/prod-deploy/-/merge_requests/404")},
                {QStringLiteral("body"), QStringLiteral("All unit tests pass after I commented out the failing ones. Pizza is on the way.")},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(5))},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("username"), QStringLiteral("marcus")},
                    {QStringLiteral("name"), QStringLiteral("Marcus Chen")},
                }},
                {QStringLiteral("project"), QJsonObject{
                    {QStringLiteral("path"), QStringLiteral("prod-deploy")},
                    {QStringLiteral("path_with_namespace"), QStringLiteral("friday-ops/prod-deploy")},
                }},
                {QStringLiteral("target"), QJsonObject{
                    {QStringLiteral("iid"), 404},
                    {QStringLiteral("title"), QStringLiteral("feat: deploy directly to prod at 17:59 on Friday (what could go wrong)")},
                    {QStringLiteral("state"), QStringLiteral("opened")},
                    {QStringLiteral("draft"), false},
                    {QStringLiteral("user_notes_count"), 12},
                }},
            },
            QJsonObject{
                {QStringLiteral("id"), 9102},
                {QStringLiteral("state"), QStringLiteral("pending")},
                {QStringLiteral("action_name"), QStringLiteral("mentioned")},
                {QStringLiteral("target_type"), QStringLiteral("MergeRequest")},
                {QStringLiteral("target_url"), QStringLiteral("https://gitlab.example.com/infra/glue-scripts/-/merge_requests/179")},
                {QStringLiteral("body"), QStringLiteral("@elena Nobody knows what line 47 does, but if we delete it DNS stops resolving in three time zones.")},
                {QStringLiteral("updated_at"), QString::fromUtf8(isoMinutesAgo(19))},
                {QStringLiteral("author"), QJsonObject{
                    {QStringLiteral("username"), QStringLiteral("linnea")},
                    {QStringLiteral("name"), QStringLiteral("Linnea Holm")},
                }},
                {QStringLiteral("project"), QJsonObject{
                    {QStringLiteral("path"), QStringLiteral("glue-scripts")},
                    {QStringLiteral("path_with_namespace"), QStringLiteral("infra/glue-scripts")},
                }},
                {QStringLiteral("target"), QJsonObject{
                    {QStringLiteral("iid"), 179},
                    {QStringLiteral("title"), QStringLiteral("chore: promote 'temp_fix_v2_FINAL_REAL.sh' to permanent infrastructure")},
                    {QStringLiteral("state"), QStringLiteral("opened")},
                    {QStringLiteral("draft"), false},
                    {QStringLiteral("user_notes_count"), 7},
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
                {QStringLiteral("title"), QStringLiteral("fix: stop Frankfurt microservice from only working on Tuesdays")},
                {QStringLiteral("state"), QStringLiteral("OPEN")},
                {QStringLiteral("createdDate"), epochMsMinutesAgo(180)},
                {QStringLiteral("updatedDate"), epochMsMinutesAgo(24)},
                {QStringLiteral("toRef"), QJsonObject{
                    {QStringLiteral("repository"), QJsonObject{
                        {QStringLiteral("slug"), QStringLiteral("legacy-bus")},
                        {QStringLiteral("project"), QJsonObject{{QStringLiteral("key"), QStringLiteral("FORGE")}}},
                        {QStringLiteral("links"), QJsonObject{
                            {QStringLiteral("self"), QJsonArray{
                                QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/FORGE/repos/legacy-bus")}},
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
                        QJsonObject{{QStringLiteral("href"), QStringLiteral("https://bitbucket.example.com/projects/FORGE/repos/legacy-bus/pull-requests/742")}},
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
            {QStringLiteral("email"), QStringLiteral("elena@prod-ops.dev")},
        }));
    }
    if (method == "GET" && (path == "/api/0/organizations/" || path == "/api/0/organizations")) {
        return jsonOk(QJsonDocument(QJsonArray{
            QJsonObject{
                {QStringLiteral("slug"), QStringLiteral("prod-ops")},
                {QStringLiteral("links"), QJsonObject{
                    {QStringLiteral("organizationUrl"), QStringLiteral("https://sentry.io/organizations/prod-ops/")},
                    {QStringLiteral("regionUrl"), origin},
                }},
            },
        }));
    }
    if (method == "GET" && path.startsWith("/api/0/organizations/prod-ops/issues")) {
        return jsonOk(QJsonDocument(QJsonArray{
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("88999")},
                {QStringLiteral("shortId"), QStringLiteral("AUTH-999")},
                {QStringLiteral("title"), QStringLiteral("DatabasePoolExhausted: someone ran SELECT * FROM users without LIMIT")},
                {QStringLiteral("culprit"), QStringLiteral("auth_gateway::admin::export_quick_csv")},
                {QStringLiteral("permalink"), QStringLiteral("https://sentry.io/organizations/prod-ops/issues/88999/")},
                {QStringLiteral("level"), QStringLiteral("fatal")},
                {QStringLiteral("status"), QStringLiteral("unresolved")},
                {QStringLiteral("count"), QStringLiteral("2,048")},
                {QStringLiteral("userCount"), 404},
                {QStringLiteral("lastSeen"), QString::fromUtf8(isoMinutesAgo(8))},
                {QStringLiteral("project"), QJsonObject{{QStringLiteral("slug"), QStringLiteral("auth-gateway")}}},
            },
            QJsonObject{
                {QStringLiteral("id"), QStringLiteral("88994")},
                {QStringLiteral("shortId"), QStringLiteral("AUTH-974")},
                {QStringLiteral("title"), QStringLiteral("RedisTimeout: cache stampede triggered by marketing newsletter")},
                {QStringLiteral("culprit"), QStringLiteral("auth_gateway::session::hydrate_profile")},
                {QStringLiteral("permalink"), QStringLiteral("https://sentry.io/organizations/prod-ops/issues/88994/")},
                {QStringLiteral("level"), QStringLiteral("error")},
                {QStringLiteral("status"), QStringLiteral("unresolved")},
                {QStringLiteral("count"), QStringLiteral("128")},
                {QStringLiteral("userCount"), 42},
                {QStringLiteral("lastSeen"), QString::fromUtf8(isoMinutesAgo(68))},
                {QStringLiteral("project"), QJsonObject{{QStringLiteral("slug"), QStringLiteral("auth-gateway")}}},
            },
        }));
    }
    if (method == "PUT" && path.startsWith("/api/0/organizations/prod-ops/issues/")) {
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
            QJsonObject{{QStringLiteral("id"), 3}, {QStringLiteral("name"), QStringLiteral("Homelab Rack")}},
        }));
    }
    if (method == "GET" && path == "/gotify/message") {
        return jsonOk(QJsonDocument(QJsonObject{
            {QStringLiteral("messages"), QJsonArray{
                QJsonObject{
                    {QStringLiteral("id"), 501},
                    {QStringLiteral("appid"), 3},
                    {QStringLiteral("title"), QStringLiteral("Cat walked across mechanical keyboard and force-pushed to main")},
                    {QStringLiteral("message"), QStringLiteral("Commit message: 'asdfghjkl;;;;;;;'. Branch protection was temporarily disabled 'for 5 minutes'.")},
                    {QStringLiteral("priority"), 9},
                    {QStringLiteral("date"), QString::fromUtf8(isoMinutesAgo(14))},
                },
                QJsonObject{
                    {QStringLiteral("id"), 502},
                    {QStringLiteral("appid"), 3},
                    {QStringLiteral("title"), QStringLiteral("UPS switched to battery during microwave + kettle concurrency bug")},
                    {QStringLiteral("message"), QStringLiteral("Estimated runtime: 14 minutes. Kitchen circuit breaker remains undefeated.")},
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
        const QString t1 = QString::fromUtf8(isoMinutesAgo(42));
        const QString t2 = QString::fromUtf8(isoMinutesAgo(150));
        const QString xml = QStringLiteral(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
            "<feed xmlns=\"http://www.w3.org/2005/Atom\">\n"
            "  <title>Dev Dispatch</title>\n"
            "  <id>urn:forgecue:demo:dev-dispatch</id>\n"
            "  <updated>%1</updated>\n"
            "  <link href=\"https://devdispatch.example.com/\" rel=\"alternate\"/>\n"
            "  <entry>\n"
            "    <title>SmolGPT-12-Params v0.9 released (beats AGI on vibes benchmark)</title>\n"
            "    <id>urn:forgecue:demo:smolgpt-0-9</id>\n"
            "    <updated>%1</updated>\n"
            "    <author><name>Dev Dispatch</name></author>\n"
            "    <link href=\"https://devdispatch.example.com/posts/smolgpt-0-9\" rel=\"alternate\"/>\n"
            "    <category term=\"AI\"/>\n"
            "    <category term=\"Benchmarks\"/>\n"
            "    <summary>Trained on 3 markdown files and pure optimism. Runs on a smart toaster with 4-bit quantization.</summary>\n"
            "  </entry>\n"
            "  <entry>\n"
            "    <title>RFC 9999: Deprecating timezones in favor of vibes-based UTC</title>\n"
            "    <id>urn:forgecue:demo:rfc-9999</id>\n"
            "    <updated>%2</updated>\n"
            "    <author><name>Dev Dispatch</name></author>\n"
            "    <link href=\"https://devdispatch.example.com/posts/rfc-9999\" rel=\"alternate\"/>\n"
            "    <category term=\"Standards\"/>\n"
            "    <category term=\"Timezones\"/>\n"
            "    <summary>Daylight Saving Time has been marked wontfix following 14,000 duplicate bug reports.</summary>\n"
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

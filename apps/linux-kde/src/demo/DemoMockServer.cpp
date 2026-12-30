#include "DemoMockServer.h"

#include <QCoreApplication>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStandardPaths>

#include <cstdio>

namespace forgecue {

namespace {

bool isExecutableFile(const QString &path) {
    if (path.isEmpty()) {
        return false;
    }
    const QFileInfo fi(path);
    return fi.isFile() && fi.isExecutable();
}

} // namespace

DemoMockServer::DemoMockServer(QObject *parent)
    : QObject(parent) {}

DemoMockServer::~DemoMockServer() {
    stop();
}

QString DemoMockServer::resolveServerBinary() {
    const QString envBin = qEnvironmentVariable("FORGECUE_DEMO_SERVER_BIN").trimmed();
    if (isExecutableFile(envBin)) {
        return envBin;
    }

    if (QCoreApplication::instance() != nullptr) {
        const QString sibling = QDir(QCoreApplication::applicationDirPath())
            .filePath(QStringLiteral("forgecue-demo-server"));
        if (isExecutableFile(sibling)) {
            return sibling;
        }
    }

#ifdef FORGECUE_DEMO_SERVER_DEFAULT_BIN
    const QString buildDefault = QString::fromUtf8(FORGECUE_DEMO_SERVER_DEFAULT_BIN);
    if (isExecutableFile(buildDefault)) {
        return buildDefault;
    }
#endif

    const QString fromPath = QStandardPaths::findExecutable(QStringLiteral("forgecue-demo-server"));
    if (isExecutableFile(fromPath)) {
        return fromPath;
    }
    return {};
}

bool DemoMockServer::start() {
    if (m_process && m_process->state() == QProcess::Running && m_port > 0) {
        return true;
    }
    stop();

    const QString binary = resolveServerBinary();
    if (binary.isEmpty()) {
        std::fprintf(
            stderr,
            "[demo-server] Could not locate 'forgecue-demo-server' (checked FORGECUE_DEMO_SERVER_BIN, "
            "application directory, build CABI lib dir, and PATH).\n"
        );
        return false;
    }

    auto proc = std::make_unique<QProcess>(this);
    proc->setProcessChannelMode(QProcess::SeparateChannels);
    proc->start(
        binary,
        {
            QStringLiteral("--profile"),
            QStringLiteral("kde"),
            QStringLiteral("--port"),
            QStringLiteral("0"),
        }
    );
    if (!proc->waitForStarted(5000)) {
        std::fprintf(
            stderr,
            "[demo-server] Failed to start '%s': %s\n",
            qPrintable(binary),
            qPrintable(proc->errorString())
        );
        return false;
    }

    QByteArray stdoutBuf;
    QElapsedTimer timer;
    timer.start();
    constexpr int kHandshakeTimeoutMs = 5000;

    while (stdoutBuf.indexOf('\n') < 0) {
        const int remaining = kHandshakeTimeoutMs - static_cast<int>(timer.elapsed());
        if (remaining <= 0) {
            break;
        }
        if (proc->bytesAvailable() > 0 || proc->waitForReadyRead(remaining)) {
            stdoutBuf.append(proc->readAllStandardOutput());
        } else if (proc->state() != QProcess::Running) {
            break;
        }
    }

    const int newlineIdx = stdoutBuf.indexOf('\n');
    const QByteArray readyLine = (newlineIdx >= 0 ? stdoutBuf.left(newlineIdx) : stdoutBuf).trimmed();
    const QJsonDocument doc = QJsonDocument::fromJson(readyLine);
    if (!doc.isObject()) {
        const QByteArray errOut = proc->readAllStandardError().trimmed();
        std::fprintf(
            stderr,
            "[demo-server] Invalid or missing ready handshake JSON ('%s'); stderr: %s\n",
            readyLine.constData(),
            errOut.constData()
        );
        m_process = std::move(proc);
        stop();
        return false;
    }

    const QJsonObject obj = doc.object();
    QString baseUrl = obj.value(QStringLiteral("base_url")).toString().trimmed();
    while (baseUrl.endsWith(QLatin1Char('/'))) {
        baseUrl.chop(1);
    }
    const int parsedPort = obj.value(QStringLiteral("port")).toInt(0);
    if (baseUrl.isEmpty() || parsedPort <= 0 || parsedPort > 65535) {
        std::fprintf(
            stderr,
            "[demo-server] Handshake JSON missing valid base_url/port: %s\n",
            readyLine.constData()
        );
        m_process = std::move(proc);
        stop();
        return false;
    }

    m_process = std::move(proc);
    m_port = static_cast<quint16>(parsedPort);
    m_baseUrl = std::move(baseUrl);
    return true;
}

void DemoMockServer::stop() {
    if (m_process) {
        // Closing stdin signals EOF to forgecue-demo-server for clean shutdown with zero orphans.
        m_process->closeWriteChannel();
        if (m_process->state() != QProcess::NotRunning && !m_process->waitForFinished(2000)) {
            m_process->terminate();
            if (!m_process->waitForFinished(1000)) {
                m_process->kill();
                m_process->waitForFinished(1000);
            }
        }
        m_process.reset();
    }
    m_port = 0;
    m_baseUrl.clear();
}

} // namespace forgecue

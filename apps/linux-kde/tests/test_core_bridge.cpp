#include "core/AccountListModel.h"
#include "core/CabiHelpers.h"
#include "core/ContainerListModel.h"
#include "core/CoreBridge.h"
#include "core/NotificationListModel.h"
#include "core/ProviderListModel.h"
#if defined(FORGECUE_ENABLE_DEMO_HARNESS) && FORGECUE_ENABLE_DEMO_HARNESS
#include "demo/DemoMockServer.h"
#endif
#include "platform/I18nHelper.h"
#include "platform/NotificationController.h"
#include "platform/ThemeController.h"
#include "platform/UpdateController.h"

#include <forgecue_cabi.h>

#include <KAboutData>
#include <KLocalizedContext>

#include <QAbstractItemModelTester>
#include <QColor>
#include <QDateTime>
#include <QEvent>
#include <QFile>
#include <QIcon>
#include <QImage>
#include <QPixmap>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QQmlComponent>
#include <QQmlContext>
#include <QQmlEngine>
#include <QQmlError>
#include <QQuickStyle>
#include <QQuickWindow>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QUrl>
#include <QtTest/QtTest>

#include <memory>

using namespace forgecue;

namespace {

class TestAboutProvider : public QObject {
    Q_OBJECT
    Q_PROPERTY(KAboutData aboutData READ aboutData CONSTANT)

public:
    explicit TestAboutProvider(QObject *parent = nullptr)
        : QObject(parent)
        , m_about(
              QStringLiteral("forgecue-kde"),
              QStringLiteral("ForgeCue"),
              QStringLiteral("0.7.0"),
              QStringLiteral("Unified native developer notification hub for KDE Plasma"),
              KAboutLicense::MIT
          ) {}

    KAboutData aboutData() const { return m_about; }

private:
    KAboutData m_about;
};

// Upstream kirigami-addons 1.7.0 (Debian 13 / Qt 6.8.2) self-imports
// `org.kde.kirigamiaddons.components as Components` inside MessageDialog.qml
// and evaluates `property int dialogType: Components.MessageDialog.Success`
// when FormCard.AboutPage instantiates its license dialogs, emitting a spurious
// TypeError before falling back to 0 (Success).
bool isKnownUpstreamKirigamiAddonsWarning(const QQmlError &err) {
    const QString url = err.url().toString();
    return url.endsWith(QStringLiteral("/org/kde/kirigamiaddons/components/MessageDialog.qml"))
        && err.description().contains(QStringLiteral("Cannot read property 'Success' of undefined"));
}

QJsonObject makeTestNotif(
    const QString &accountId,
    const QString &id,
    const QString &title,
    bool unread,
    const QString &repoFullName = QStringLiteral("org/repo")
) {
    const QString compositeKey = accountId + QStringLiteral(":") + id;
    return QJsonObject{
        {QStringLiteral("id"), id},
        {QStringLiteral("compositeKey"), compositeKey},
        {QStringLiteral("accountId"), accountId},
        {QStringLiteral("forge"), QStringLiteral("github")},
        {QStringLiteral("sourceCategory"), QStringLiteral("git_forge")},
        {QStringLiteral("containerKind"), QStringLiteral("repository")},
        {QStringLiteral("urgency"), QStringLiteral("normal")},
        {QStringLiteral("unread"), unread},
        {QStringLiteral("updatedAtIso"), QStringLiteral("2026-12-29T10:00:00Z")},
        {QStringLiteral("updatedAtEpochMs"), 1798538400000LL},
        {QStringLiteral("reason"), QStringLiteral("mention")},
        {QStringLiteral("title"), title},
        {QStringLiteral("subjectType"), QStringLiteral("Issue")},
        {QStringLiteral("repoName"), QStringLiteral("repo")},
        {QStringLiteral("repoFullName"), repoFullName},
        {QStringLiteral("displayContainerName"), repoFullName},
        {QStringLiteral("actorLogin"), QStringLiteral("octocat")},
        {QStringLiteral("displayActorLabel"), QStringLiteral("@octocat")},
    };
}

QJsonArray makeSingleGroup(const QString &key, const QJsonArray &notifs) {
    return QJsonArray{
        QJsonObject{
            {QStringLiteral("key"), key},
            {QStringLiteral("groupBy"), QStringLiteral("REPOSITORY")},
            {QStringLiteral("title"), QStringLiteral("org/repo")},
            {QStringLiteral("accountId"), QStringLiteral("acct-1")},
            {QStringLiteral("notifications"), notifs},
        },
    };
}

} // namespace

class CoreBridgeTest : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void initTestCase() {
        KLocalizedString::setApplicationDomain(QByteArrayLiteral("forgecue-kde"));
    }

    void testEngineLifecycleAndZeroLeaks() {
        const uint64_t before = forgecue_cabi_active_engine_count();
        {
            CoreBridge bridge;
            QCOMPARE(bridge.contractVersion(), QStringLiteral("0.8.0"));
            QVERIFY(bridge.syncStatus() != nullptr);
            QVERIFY(bridge.onboarding() != nullptr);
            QVERIFY(bridge.configController() != nullptr);
            QVERIFY(bridge.actions() != nullptr);

            QJsonObject cfg{
                {QStringLiteral("inMemoryStorage"), true},
                {QStringLiteral("inMemoryCredentials"), true},
                {QStringLiteral("enableBackgroundScheduler"), false},
            };
            QVERIFY2(bridge.initialize(cfg), qPrintable(bridge.lastInitError()));
            QVERIFY(bridge.isInitialized());
            QCOMPARE(forgecue_cabi_active_engine_count(), before + 1);

            QSignalSpy startedSpy(&bridge, &CoreBridge::engineStarted);
            bridge.start();
            QTRY_VERIFY_WITH_TIMEOUT(startedSpy.count() >= 1, 5000);
            QVERIFY(bridge.isRunning());

            QSignalSpy stoppedSpy(&bridge, &CoreBridge::engineStopped);
            bridge.shutdown();
            QTRY_VERIFY_WITH_TIMEOUT(stoppedSpy.count() >= 1, 5000);
            QVERIFY(!bridge.isRunning());
        }
        // Engine handle must be freed cleanly on CoreBridge destruction
        QCOMPARE(forgecue_cabi_active_engine_count(), before);
    }

    void testProviderListModelHasAll15ProvidersAndCapabilities() {
        CoreBridge bridge;
        QJsonObject cfg{
            {QStringLiteral("inMemoryStorage"), true},
            {QStringLiteral("inMemoryCredentials"), true},
            {QStringLiteral("enableBackgroundScheduler"), false},
        };
        QVERIFY(bridge.initialize(cfg));

        auto *providers = bridge.providers();
        QCOMPARE(providers->totalCount(), 15);
        QCOMPARE(providers->rowCount(), 15);
        QVERIFY(!providers->categories().isEmpty());

        const auto gh = providers->findById(QStringLiteral("github"));
        QCOMPARE(gh.value(QStringLiteral("displayName")).toString(), QStringLiteral("GitHub"));
        QCOMPARE(gh.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("archive_inbox"));
        QVERIFY(!gh.value(QStringLiteral("isDestructiveDone")).toBool());
        QVERIFY(gh.value(QStringLiteral("isSafeForAutoDone")).toBool());
        QVERIFY(gh.value(QStringLiteral("supportsDeviceFlow")).toBool());

        const auto gotify = providers->findById(QStringLiteral("gotify"));
        QCOMPARE(gotify.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("delete_remote"));
        QVERIFY(gotify.value(QStringLiteral("isDestructiveDone")).toBool());
        QVERIFY(!gotify.value(QStringLiteral("isSafeForAutoDone")).toBool());

        const auto sentry = providers->findById(QStringLiteral("sentry"));
        QCOMPARE(sentry.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("local_dismiss"));
        QVERIFY(!sentry.value(QStringLiteral("isDestructiveDone")).toBool());
        QVERIFY(sentry.value(QStringLiteral("isSafeForAutoDone")).toBool());
        QVERIFY(sentry.value(QStringLiteral("supportsRemoteResolve")).toBool());

        providers->setCategoryFilter(QStringLiteral("observability"));
        QCOMPARE(providers->rowCount(), 1);
        QCOMPARE(providers->get(0).value(QStringLiteral("id")).toString(), QStringLiteral("sentry"));

        providers->setCategoryFilter({});
        providers->setSearchFilter(QStringLiteral("gotify"));
        QCOMPARE(providers->rowCount(), 1);
        QCOMPARE(providers->get(0).value(QStringLiteral("id")).toString(), QStringLiteral("gotify"));
    }

    void testConfigPatchPreservesUnknownKeysAndValidatesShortcuts() {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());
        const QString cfgPath = tempDir.filePath(QStringLiteral("config.json"));

        // Seed config.json with an unknown forward-compatible key before initialization
        {
            QFile f(cfgPath);
            QVERIFY(f.open(QIODevice::WriteOnly | QIODevice::Truncate));
            f.write(R"({
  "schemaVersion": 1,
  "futureForwardCompatKey": "preserve-me",
  "settings": {
    "fetchIntervalMs": 60000,
    "participating": false
  },
  "ui": {
    "theme": "SYSTEM",
    "groupBy": "REPOSITORY"
  }
})");
        }

        CoreBridge bridge;
        QJsonObject initCfg{
            {QStringLiteral("storageDir"), tempDir.path()},
            {QStringLiteral("configPath"), cfgPath},
            {QStringLiteral("inMemoryStorage"), false},
            {QStringLiteral("inMemoryCredentials"), true},
            {QStringLiteral("enableBackgroundScheduler"), false},
        };
        QVERIFY(bridge.initialize(initCfg));
        QVERIFY(bridge.configValid());

        // Async merge patch updates known fields without blocking UI thread and preserves unknown keys
        QSignalSpy patchSpy(&bridge, &CoreBridge::configPatchCompleted);
        bridge.patchConfigAsync(QVariantMap{
            {QStringLiteral("settings"), QVariantMap{
                {QStringLiteral("fetchIntervalMs"), 180000},
                {QStringLiteral("participating"), true},
            }},
            {QStringLiteral("ui"), QVariantMap{
                {QStringLiteral("theme"), QStringLiteral("DARK")},
                {QStringLiteral("groupBy"), QStringLiteral("URGENCY")},
            }},
        });
        QTRY_VERIFY_WITH_TIMEOUT(patchSpy.count() == 1, 5000);
        QVERIFY(patchSpy.first().first().toBool());
        QCOMPARE(bridge.groupBy(), QStringLiteral("URGENCY"));

        // Verify unknown forward-compatible key survived on disk
        {
            QFile f(cfgPath);
            QVERIFY(f.open(QIODevice::ReadOnly));
            const auto diskObj = QJsonDocument::fromJson(f.readAll()).object();
            QCOMPARE(diskObj.value(QStringLiteral("futureForwardCompatKey")).toString(), QStringLiteral("preserve-me"));
            QCOMPARE(diskObj.value(QStringLiteral("ui")).toObject().value(QStringLiteral("groupBy")).toString(), QStringLiteral("URGENCY"));
        }

        // Toolbar groupBy change persists asynchronously and survives async reloadConfig()
        patchSpy.clear();
        bridge.setGroupBy(QStringLiteral("DATE"));
        QCOMPARE(bridge.groupBy(), QStringLiteral("DATE"));
        QTRY_VERIFY_WITH_TIMEOUT(patchSpy.count() == 1, 5000);
        QVERIFY(patchSpy.first().first().toBool());
        QCOMPARE(
            bridge.config().value(QStringLiteral("ui")).toMap().value(QStringLiteral("groupBy")).toString(),
            QStringLiteral("DATE")
        );
        QSignalSpy reloadSpy(&bridge, &CoreBridge::configReloadCompleted);
        bridge.reloadConfig();
        QTRY_VERIFY_WITH_TIMEOUT(reloadSpy.count() == 1, 5000);
        QVERIFY(reloadSpy.first().first().toBool());
        QCOMPARE(bridge.groupBy(), QStringLiteral("DATE"));

        // Invalid config rejected strictly (fetchIntervalMs = 500ms < 60,000ms)
        QVERIFY(!bridge.patchConfig(QVariantMap{
            {QStringLiteral("settings"), QVariantMap{{QStringLiteral("fetchIntervalMs"), 500}}},
        }));

        // Search token validation & multi-token list parsing via Bridge 0.8.0
        const auto validTok = bridge.validateSearchToken(QStringLiteral("org:kde"));
        QVERIFY(validTok.value(QStringLiteral("ok")).toBool());
        QCOMPARE(validTok.value(QStringLiteral("canonical")).toString(), QStringLiteral("org:kde"));

        const auto invalidTok = bridge.validateSearchToken(QStringLiteral("bogus:value"));
        QVERIFY(!invalidTok.value(QStringLiteral("ok")).toBool());
        QVERIFY(!invalidTok.value(QStringLiteral("error")).toString().isEmpty());

        const auto parsedTokens = bridge.parseFilterTokenList(
            QStringLiteral("ORG:kde, repo:\"my repo\" urgency:high org:kde")
        );
        QVERIFY(parsedTokens.value(QStringLiteral("ok")).toBool());
        QCOMPARE(
            parsedTokens.value(QStringLiteral("tokens")).toStringList(),
            (QStringList{QStringLiteral("org:kde"), QStringLiteral("repo:\"my repo\""), QStringLiteral("urgency:high")})
        );
        const auto badList = bridge.parseFilterTokenList(QStringLiteral("bogus:value"));
        QVERIFY(!badList.value(QStringLiteral("ok")).toBool());

        // Shortcut validation via forgecue_validate_shortcut
        const auto validSc = bridge.validateShortcut(QStringLiteral("alt+commandorcontrol+shift+g"));
        QVERIFY(validSc.value(QStringLiteral("ok")).toBool());
        QCOMPARE(validSc.value(QStringLiteral("canonical")).toString(), QStringLiteral("CommandOrControl+Shift+Alt+G"));
        QVERIFY(validSc.value(QStringLiteral("hasCommandOrControl")).toBool());
        QVERIFY(validSc.value(QStringLiteral("hasShift")).toBool());
        QVERIFY(validSc.value(QStringLiteral("hasAlt")).toBool());
        QCOMPARE(validSc.value(QStringLiteral("key")).toString(), QStringLiteral("G"));

        const auto invalidSc = bridge.validateShortcut(QStringLiteral("Shift+G"));
        QVERIFY(!invalidSc.value(QStringLiteral("ok")).toBool());
        QVERIFY(!invalidSc.value(QStringLiteral("error")).toString().isEmpty());

        // Async resetSettings restores defaults cleanly
        QSignalSpy resetSpy(&bridge, &CoreBridge::configResetCompleted);
        bridge.resetSettings();
        QTRY_VERIFY_WITH_TIMEOUT(resetSpy.count() == 1, 5000);
        QVERIFY(resetSpy.first().first().toBool());
        QCOMPARE(resetSpy.first().at(1).toString(), QStringLiteral("settings"));
        QCOMPARE(bridge.config().value(QStringLiteral("settings")).toMap().value(QStringLiteral("fetchIntervalMs")).toInt(), 60000);
    }

    void testBridge08PresentationHelpersAndBatchDone() {
        CoreBridge bridge;

        // isNetworkHostLabel
        QVERIFY(bridge.isNetworkHostLabel(QStringLiteral("localhost")));
        QVERIFY(bridge.isNetworkHostLabel(QStringLiteral("127.0.0.1:8080")));
        QVERIFY(bridge.isNetworkHostLabel(QStringLiteral("[::1]:3000")));
        QVERIFY(!bridge.isNetworkHostLabel(QStringLiteral("octocat")));
        QVERIFY(!bridge.isNetworkHostLabel(QStringLiteral("kde-dev")));

        // avatarPaletteIndex
        const int idx1 = bridge.avatarPaletteIndex(QStringLiteral("elena"), 8);
        const int idx2 = bridge.avatarPaletteIndex(QStringLiteral("elena"), 8);
        QVERIFY(idx1 >= 0 && idx1 < 8);
        QCOMPARE(idx1, idx2);
        QCOMPARE(bridge.avatarPaletteIndex(QStringLiteral("elena"), 0), 0);

        // wcagAdjustedLabelRgb
        const auto darkBlack = bridge.wcagAdjustedLabelRgb(QStringLiteral("000000"), true);
        QVERIFY(darkBlack.value(QStringLiteral("valid")).toBool());
        QVERIFY(darkBlack.value(QStringLiteral("r")).toInt() > 0);
        const auto lightWhite = bridge.wcagAdjustedLabelRgb(QStringLiteral("#ffffff"), false);
        QVERIFY(lightWhite.value(QStringLiteral("valid")).toBool());
        QVERIFY(lightWhite.value(QStringLiteral("r")).toInt() < 255);
        const auto invalidRgb = bridge.wcagAdjustedLabelRgb(QStringLiteral("not-hex"), true);
        QVERIFY(!invalidRgb.value(QStringLiteral("valid")).toBool());

        // semanticTone
        QCOMPARE(bridge.semanticTone(QStringLiteral("urgency"), QStringLiteral("urgent")), QStringLiteral("critical"));
        QCOMPARE(bridge.semanticTone(QStringLiteral("urgency"), QStringLiteral("high")), QStringLiteral("warning"));
        QCOMPARE(bridge.semanticTone(QStringLiteral("check_status"), QStringLiteral("success")), QStringLiteral("positive"));
        QCOMPARE(bridge.semanticTone(QStringLiteral("check_status"), QStringLiteral("failure")), QStringLiteral("critical"));
        QCOMPARE(
            bridge.semanticTone(QStringLiteral("subject_state"), QStringLiteral("merged"), QStringLiteral("PullRequest")),
            QStringLiteral("merged")
        );

        // classifyBatchDone
        const QVariantMap safeArchiveItem{
            {QStringLiteral("accountId"), QStringLiteral("gh-1")},
            {QStringLiteral("canMarkRead"), true},
            {QStringLiteral("canMarkDone"), true},
            {QStringLiteral("isDestructiveDone"), false},
            {QStringLiteral("isSafeForAutoDone"), true},
            {QStringLiteral("doneSemantics"), QStringLiteral("archive_inbox")},
        };
        const QVariantMap destructiveGotifyItem{
            {QStringLiteral("accountId"), QStringLiteral("gotify-1")},
            {QStringLiteral("canMarkRead"), true},
            {QStringLiteral("canMarkDone"), true},
            {QStringLiteral("isDestructiveDone"), true},
            {QStringLiteral("isSafeForAutoDone"), false},
            {QStringLiteral("doneSemantics"), QStringLiteral("delete_remote")},
        };

        const auto safeSummary = bridge.classifyBatchDone({safeArchiveItem});
        QCOMPARE(safeSummary.value(QStringLiteral("eligibleCount")).toInt(), 1);
        QCOMPARE(safeSummary.value(QStringLiteral("safeCount")).toInt(), 1);
        QCOMPARE(safeSummary.value(QStringLiteral("destructiveCount")).toInt(), 0);
        QCOMPARE(safeSummary.value(QStringLiteral("dominantSemantics")).toString(), QStringLiteral("archive_inbox"));
        QVERIFY(!safeSummary.value(QStringLiteral("requiresConfirmation")).toBool());

        const auto mixedSummary = bridge.classifyBatchDone({safeArchiveItem, destructiveGotifyItem});
        QCOMPARE(mixedSummary.value(QStringLiteral("eligibleCount")).toInt(), 2);
        QCOMPARE(mixedSummary.value(QStringLiteral("destructiveCount")).toInt(), 1);
        QCOMPARE(mixedSummary.value(QStringLiteral("safeCount")).toInt(), 1);
        QCOMPARE(mixedSummary.value(QStringLiteral("distinctDestructiveAccounts")).toInt(), 1);
        QVERIFY(mixedSummary.value(QStringLiteral("isMixedDestructive")).toBool());
        QVERIFY(mixedSummary.value(QStringLiteral("requiresConfirmation")).toBool());
    }

    void testNotificationListModelKeyedIncrementalDiffing() {
        NotificationListModel model;
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);

        QSignalSpy resetSpy(&model, &QAbstractItemModel::modelReset);
        QSignalSpy insertSpy(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removeSpy(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moveSpy(&model, &QAbstractItemModel::rowsMoved);
        QSignalSpy dataChangedSpy(&model, &QAbstractItemModel::dataChanged);

        AccountCapabilityOverlay ov;
        ov.login = QStringLiteral("alice");
        ov.platform = QStringLiteral("GitHub");
        ov.doneSemantics = QStringLiteral("archive_inbox");
        ov.isDestructiveDone = false;
        ov.isSafeForAutoDone = true;
        ov.markAsDone = true;
        const QHash<QString, AccountCapabilityOverlay> overlays{{QStringLiteral("acct-1"), ov}};

        // 1. Initial insert [1, 2, 3] with Bridge 0.8.0 eligibility & tones — zero modelReset!
        QJsonObject firstNotif = makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("1"), QStringLiteral("First"), true);
        firstNotif.insert(QStringLiteral("state"), QStringLiteral("merged"));
        firstNotif.insert(QStringLiteral("stateTone"), QStringLiteral("merged"));
        firstNotif.insert(QStringLiteral("urgency"), QStringLiteral("urgent"));
        firstNotif.insert(QStringLiteral("urgencyTone"), QStringLiteral("critical"));
        firstNotif.insert(QStringLiteral("eligibility"), QJsonObject{
            {QStringLiteral("canMarkRead"), true},
            {QStringLiteral("canMarkDone"), true},
            {QStringLiteral("isDestructiveDone"), false},
            {QStringLiteral("isSafeForAutoDone"), true},
            {QStringLiteral("doneSemantics"), QStringLiteral("archive_inbox")},
            {QStringLiteral("canResolve"), false},
            {QStringLiteral("canUnsubscribe"), true},
        });

        model.replaceFromGroups(
            makeSingleGroup(QStringLiteral("repo:1"), QJsonArray{
                firstNotif,
                makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("2"), QStringLiteral("Second"), true),
                makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("3"), QStringLiteral("Third"), true),
            }),
            overlays
        );
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(insertSpy.count(), 1);
        QCOMPARE(model.rowCount(), 3);
        QCOMPARE(model.data(model.index(0), NotificationListModel::DisplayActorLabelRole).toString(), QStringLiteral("@octocat"));
        QCOMPARE(model.data(model.index(0), NotificationListModel::CanMarkReadRole).toBool(), true);
        QCOMPARE(model.data(model.index(0), NotificationListModel::CanMarkDoneRole).toBool(), true);
        QCOMPARE(model.data(model.index(0), NotificationListModel::CanUnsubscribeRole).toBool(), true);
        QCOMPARE(model.data(model.index(0), NotificationListModel::IsSafeForAutoDoneRole).toBool(), true);
        QCOMPARE(model.data(model.index(0), NotificationListModel::IsDestructiveDoneRole).toBool(), false);
        QCOMPARE(model.data(model.index(0), NotificationListModel::DoneSemanticsRole).toString(), QStringLiteral("archive_inbox"));
        QCOMPARE(model.data(model.index(0), NotificationListModel::StateToneRole).toString(), QStringLiteral("merged"));
        QCOMPARE(model.data(model.index(0), NotificationListModel::UrgencyToneRole).toString(), QStringLiteral("critical"));
        QCOMPARE(model.data(model.index(0), NotificationListModel::IsInFlightRole).toBool(), false);
        const auto eligMap = model.data(model.index(0), NotificationListModel::EligibilityRole).toMap();
        QCOMPARE(eligMap.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("archive_inbox"));
        QVERIFY(eligMap.value(QStringLiteral("canMarkRead")).toBool());

        // In-flight key update emits granular dataChanged for IsInFlightRole only (zero modelReset!)
        dataChangedSpy.clear();
        model.setInFlightKeys({QStringLiteral("acct-1:1")});
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(dataChangedSpy.count(), 1);
        QCOMPARE(model.data(model.index(0), NotificationListModel::IsInFlightRole).toBool(), true);
        QCOMPARE(model.get(0).value(QStringLiteral("isInFlight")).toBool(), true);
        QCOMPARE(model.data(model.index(1), NotificationListModel::IsInFlightRole).toBool(), false);
        model.setInFlightKeys({});
        QCOMPARE(model.data(model.index(0), NotificationListModel::IsInFlightRole).toBool(), false);

        // 2. Reorder + modify + remove + insert: [3 (updated title), 4 (new), 1 (read)] (2 removed)
        insertSpy.clear();
        removeSpy.clear();
        moveSpy.clear();
        dataChangedSpy.clear();

        model.replaceFromGroups(
            makeSingleGroup(QStringLiteral("repo:1"), QJsonArray{
                makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("3"), QStringLiteral("Third Edited"), true),
                makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("4"), QStringLiteral("Fourth"), true),
                makeTestNotif(QStringLiteral("acct-1"), QStringLiteral("1"), QStringLiteral("First"), false),
            }),
            overlays
        );
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(removeSpy.count(), 1);
        QVERIFY(moveSpy.count() >= 1);
        QCOMPARE(insertSpy.count(), 1);
        QVERIFY(dataChangedSpy.count() >= 2);
        QCOMPARE(model.rowCount(), 3);
        QCOMPARE(model.get(0).value(QStringLiteral("id")).toString(), QStringLiteral("3"));
        QCOMPARE(model.get(0).value(QStringLiteral("title")).toString(), QStringLiteral("Third Edited"));
        QCOMPARE(model.get(1).value(QStringLiteral("id")).toString(), QStringLiteral("4"));
        QCOMPARE(model.get(2).value(QStringLiteral("id")).toString(), QStringLiteral("1"));
        QCOMPARE(model.get(2).value(QStringLiteral("unread")).toBool(), false);

        // 3. Clear uses beginRemoveRows, never beginResetModel
        model.clear();
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(model.rowCount(), 0);
    }

    void testAccountListModelKeyedIncrementalDiffingAndDisplayHandle() {
        I18nHelper i18n;
        i18n.setLanguage(QStringLiteral("en"));

        AccountListModel model;
        model.setI18nHelper(&i18n);
        QAbstractItemModelTester tester(&model, QAbstractItemModelTester::FailureReportingMode::QtTest);

        QSignalSpy resetSpy(&model, &QAbstractItemModel::modelReset);
        QSignalSpy insertSpy(&model, &QAbstractItemModel::rowsInserted);
        QSignalSpy removeSpy(&model, &QAbstractItemModel::rowsRemoved);
        QSignalSpy moveSpy(&model, &QAbstractItemModel::rowsMoved);
        QSignalSpy dataChangedSpy(&model, &QAbstractItemModel::dataChanged);

        auto makeAccountJson = [](const QString &id, const QString &login, const QString &handle, bool primary) {
            return QJsonObject{
                {QStringLiteral("id"), id},
                {QStringLiteral("forge"), QStringLiteral("github")},
                {QStringLiteral("method"), QStringLiteral("Personal Access Token")},
                {QStringLiteral("methodCompact"), QStringLiteral("PAT")},
                {QStringLiteral("methodSlug"), QStringLiteral("pat")},
                {QStringLiteral("platform"), QStringLiteral("GitHub")},
                {QStringLiteral("hostname"), QStringLiteral("github.com")},
                {QStringLiteral("userId"), id},
                {QStringLiteral("login"), login},
                {QStringLiteral("displayHandle"), handle},
                {QStringLiteral("isPrimary"), primary},
                {QStringLiteral("includeInBadge"), true},
                {QStringLiteral("notifyOs"), true},
                {QStringLiteral("capabilities"), QJsonObject{
                    {QStringLiteral("doneSemantics"), QStringLiteral("archive_inbox")},
                    {QStringLiteral("isDestructiveDone"), false},
                    {QStringLiteral("isSafeForAutoDone"), true},
                    {QStringLiteral("markAsDone"), true},
                    {QStringLiteral("readStateOwnership"), QStringLiteral("server")},
                }},
            };
        };

        // 1. Initial insert [a1, a2]
        model.replaceFromSnapshot(QJsonObject{
            {QStringLiteral("accounts"), QJsonArray{
                makeAccountJson(QStringLiteral("a1"), QStringLiteral("alice"), QStringLiteral("@alice"), true),
                makeAccountJson(QStringLiteral("a2"), QStringLiteral("bob"), QStringLiteral("@bob"), false),
            }},
            {QStringLiteral("perAccountUnread"), QJsonArray{
                QJsonObject{{QStringLiteral("key"), QStringLiteral("a1")}, {QStringLiteral("count"), 3}},
                QJsonObject{{QStringLiteral("key"), QStringLiteral("a2")}, {QStringLiteral("count"), 1}},
            }},
            {QStringLiteral("accountNotifications"), QJsonArray{
                QJsonObject{
                    {QStringLiteral("accountId"), QStringLiteral("a2")},
                    {QStringLiteral("notifications"), QJsonArray{}},
                    {QStringLiteral("error"), QJsonObject{
                        {QStringLiteral("kind"), QStringLiteral("BAD_CREDENTIALS")},
                        {QStringLiteral("message"), QStringLiteral("raw english 401")},
                    }},
                },
            }},
        });
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(insertSpy.count(), 1);
        QCOMPARE(model.rowCount(), 2);
        QCOMPARE(model.data(model.index(0), AccountListModel::DisplayHandleRole).toString(), QStringLiteral("@alice"));
        QCOMPARE(model.data(model.index(0), AccountListModel::UnreadCountRole).toInt(), 3);
        QCOMPARE(
            model.data(model.index(1), AccountListModel::ErrorMessageRole).toString(),
            i18n.localizeError(QStringLiteral("bad_credentials"))
        );

        // Switching language relocalizes per-account errors without resetting model
        i18n.setLanguage(QStringLiteral("zh-Hans"));
        model.relocalizeErrors();
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(
            model.data(model.index(1), AccountListModel::ErrorMessageRole).toString(),
            i18n.localizeError(QStringLiteral("bad_credentials"))
        );

        // 2. In-place update + reorder + insert + remove: [a2 (unread=5), a3 (new)] (a1 removed)
        insertSpy.clear();
        removeSpy.clear();
        moveSpy.clear();
        dataChangedSpy.clear();
        model.replaceFromSnapshot(QJsonObject{
            {QStringLiteral("accounts"), QJsonArray{
                makeAccountJson(QStringLiteral("a2"), QStringLiteral("bob"), QStringLiteral("@bob-work"), true),
                makeAccountJson(QStringLiteral("a3"), QStringLiteral("carol"), QStringLiteral("@carol"), false),
            }},
            {QStringLiteral("perAccountUnread"), QJsonArray{
                QJsonObject{{QStringLiteral("key"), QStringLiteral("a2")}, {QStringLiteral("count"), 5}},
                QJsonObject{{QStringLiteral("key"), QStringLiteral("a3")}, {QStringLiteral("count"), 2}},
            }},
        });
        QCOMPARE(resetSpy.count(), 0);
        QCOMPARE(removeSpy.count(), 1);
        QCOMPARE(insertSpy.count(), 1);
        QVERIFY(dataChangedSpy.count() >= 1);
        QCOMPARE(model.rowCount(), 2);
        QCOMPARE(model.data(model.index(0), AccountListModel::IdRole).toString(), QStringLiteral("a2"));
        QCOMPARE(model.data(model.index(0), AccountListModel::DisplayHandleRole).toString(), QStringLiteral("@bob-work"));
        QCOMPARE(model.data(model.index(0), AccountListModel::UnreadCountRole).toInt(), 5);
        QCOMPARE(model.data(model.index(1), AccountListModel::DisplayHandleRole).toString(), QStringLiteral("@carol"));
    }

    void testDeliveryPlannerDelegatesToCoreBurstThreshold() {
        // <= 3 items deliver individually
        QVariantList small{
            QVariantMap{{QStringLiteral("accountId"), QStringLiteral("a1")}, {QStringLiteral("id"), QStringLiteral("1")}},
            QVariantMap{{QStringLiteral("accountId"), QStringLiteral("a1")}, {QStringLiteral("id"), QStringLiteral("2")}},
            QVariantMap{{QStringLiteral("accountId"), QStringLiteral("a1")}, {QStringLiteral("id"), QStringLiteral("3")}},
        };
        const auto smallPlan = NotificationController::planDelivery(small, {}, {});
        QCOMPARE(smallPlan.individualKeys.size(), 3);
        QVERIFY(!smallPlan.hasSummary);
        QVERIFY(smallPlan.nextActiveBatchKeys.isEmpty());

        // > 3 items coalesce into summary batch via Core BurstNotificationPlanner
        QVariantList burst = small;
        burst.append(QVariantMap{{QStringLiteral("accountId"), QStringLiteral("a1")}, {QStringLiteral("id"), QStringLiteral("4")}});
        const auto burstPlan = NotificationController::planDelivery(burst, {}, {});
        QVERIFY(burstPlan.individualKeys.isEmpty());
        QVERIFY(burstPlan.hasSummary);
        QCOMPARE(burstPlan.summary.count, 4);
        QCOMPARE(burstPlan.summary.notificationId, QStringLiteral("forgecue-batch"));
        QCOMPARE(burstPlan.nextActiveBatchKeys.size(), 4);

        // Clearing partial batch keeps batch alive; clearing final keys withdraws batch ID
        const auto partial = NotificationController::planDelivery(
            {},
            burstPlan.nextActiveBatchKeys,
            {QStringLiteral("a1:1"), QStringLiteral("a1:2")}
        );
        QVERIFY(!partial.withdrawIds.contains(QStringLiteral("forgecue-batch")));
        QCOMPARE(partial.nextActiveBatchKeys.size(), 2);

        const auto finalClear = NotificationController::planDelivery(
            {},
            partial.nextActiveBatchKeys,
            {QStringLiteral("a1:3"), QStringLiteral("a1:4")},
            true
        );
        QVERIFY(finalClear.withdrawIds.contains(QStringLiteral("forgecue-batch")));
        QVERIFY(finalClear.nextActiveBatchKeys.isEmpty());

        // P0-6: When unread drops to 0 (hasRemainingUnread == false), withdraw stale batch summary
        // even if removedKeys didn't list every previously batched key!
        const auto zeroUnreadClear = NotificationController::planDelivery(
            {},
            burstPlan.nextActiveBatchKeys,
            {},
            false
        );
        QVERIFY(zeroUnreadClear.withdrawIds.contains(QStringLiteral("forgecue-batch")));
        QVERIFY(zeroUnreadClear.nextActiveBatchKeys.isEmpty());
    }

    void testSettingsWindowInstantiatesWithZeroQmlWarnings() {
        QQuickStyle::setStyle(QStringLiteral("org.kde.desktop"));

        I18nHelper i18n;
        CoreBridge bridge;
        bridge.setI18nHelper(&i18n);
        QJsonObject cfg{
            {QStringLiteral("inMemoryStorage"), true},
            {QStringLiteral("inMemoryCredentials"), true},
            {QStringLiteral("enableBackgroundScheduler"), false},
        };
        QVERIFY(bridge.initialize(cfg));

        ThemeController theme;
        UpdateController updater(&i18n);
        TestAboutProvider about;

        QQmlEngine engine;
        engine.rootContext()->setContextObject(new KLocalizedContext(&engine));
        engine.rootContext()->setContextProperty(QStringLiteral("Core"), &bridge);
        engine.rootContext()->setContextProperty(QStringLiteral("ThemeCtrl"), &theme);
        engine.rootContext()->setContextProperty(QStringLiteral("I18n"), &i18n);
        engine.rootContext()->setContextProperty(QStringLiteral("AppAbout"), &about);
        engine.rootContext()->setContextProperty(QStringLiteral("Updater"), &updater);
        engine.rootContext()->setContextProperty(QStringLiteral("demoHarnessEnabled"), false);
        engine.rootContext()->setContextProperty(QStringLiteral("DemoMode"), false);
        engine.rootContext()->setContextProperty(QStringLiteral("TrayActive"), false);

        QStringList qmlWarnings;
        QObject::connect(&engine, &QQmlEngine::warnings, &engine, [&qmlWarnings](const QList<QQmlError> &errs) {
            for (const auto &e : errs) {
                if (isKnownUpstreamKirigamiAddonsWarning(e)) {
                    continue;
                }
                qmlWarnings.append(e.toString());
            }
        });

        const QString qmlDir = QStringLiteral(FORGECUE_KDE_QML_DIR);
        QQmlComponent settingsComp(&engine, QUrl::fromLocalFile(qmlDir + QStringLiteral("/SettingsDialog.qml")));
        QVERIFY2(!settingsComp.isError(), qPrintable(settingsComp.errorString()));

        std::unique_ptr<QObject> settingsObj(settingsComp.create());
        QVERIFY2(settingsObj != nullptr, qPrintable(settingsComp.errorString()));
        auto *settingsWin = qobject_cast<QQuickWindow *>(settingsObj.get());
        QVERIFY(settingsWin != nullptr);

        // Switch through all 6 public settings pages and verify zero QML errors/warnings
        const QStringList modules = {
            QStringLiteral("general"),
            QStringLiteral("notifications"),
            QStringLiteral("filters"),
            QStringLiteral("accounts"),
            QStringLiteral("advanced"),
            QStringLiteral("about"),
        };
        for (const QString &mod : modules) {
            QVERIFY(QMetaObject::invokeMethod(settingsWin, "selectModule", Q_ARG(QVariant, mod)));
            QCoreApplication::processEvents();
            QCOMPARE(settingsWin->property("currentModuleId").toString(), mod);
        }

        // Also instantiate NotificationDetailPage cleanly
        QQmlComponent detailComp(&engine, QUrl::fromLocalFile(qmlDir + QStringLiteral("/NotificationDetailPage.qml")));
        QVERIFY2(!detailComp.isError(), qPrintable(detailComp.errorString()));
        std::unique_ptr<QObject> detailObj(detailComp.create());
        QVERIFY2(detailObj != nullptr, qPrintable(detailComp.errorString()));
        QCoreApplication::processEvents();

        QVERIFY2(qmlWarnings.isEmpty(), qPrintable(qmlWarnings.join(QStringLiteral("\n"))));
    }

#if defined(FORGECUE_ENABLE_DEMO_HARNESS) && FORGECUE_ENABLE_DEMO_HARNESS
    void testEndToEndMockServerModelsAndErrorHandling() {
        DemoMockServer server;
        QVERIFY(server.start());

        CoreBridge bridge;
        QJsonObject initCfg{
            {QStringLiteral("inMemoryStorage"), true},
            {QStringLiteral("inMemoryCredentials"), true},
            {QStringLiteral("enableBackgroundScheduler"), false},
            {QStringLiteral("githubApiBaseOverride"), QStringLiteral("%1/").arg(server.baseUrl())},
        };
        QVERIFY2(bridge.initialize(initCfg), qPrintable(bridge.lastInitError()));

        QSignalSpy startedSpy(&bridge, &CoreBridge::engineStarted);
        bridge.start();
        QTRY_VERIFY_WITH_TIMEOUT(startedSpy.count() >= 1, 5000);

        // Strict error handling: invalid empty token must emit accountOperationError
        QSignalSpy errSpy(&bridge, &CoreBridge::accountOperationError);
        bridge.addAccountPat(QStringLiteral("gitlab"), server.baseUrl(), QStringLiteral(""));
        QTRY_VERIFY_WITH_TIMEOUT(errSpy.count() >= 1, 5000);

        // Enroll real GitHub, GitLab, Sentry, Gotify, and public Feed accounts against local mock server
        QSignalSpy addedSpy(&bridge, &CoreBridge::accountAdded);
        bridge.addAccountPat(
            QStringLiteral("github"),
            QStringLiteral("github.com"),
            QStringLiteral("ghp_test_forgecue_kde_plasma6_token_9876543210")
        );
        QTRY_VERIFY_WITH_TIMEOUT(addedSpy.count() == 1, 5000);

        bridge.addAccountPat(QStringLiteral("gitlab"), server.baseUrl(), QStringLiteral("glpat-test-token-123456"));
        QTRY_VERIFY_WITH_TIMEOUT(addedSpy.count() == 2, 5000);

        bridge.addAccountPat(QStringLiteral("sentry"), server.baseUrl(), QStringLiteral("sntrys-test-token-123456"));
        QTRY_VERIFY_WITH_TIMEOUT(addedSpy.count() == 3, 5000);

        bridge.addAccountPat(QStringLiteral("gotify"), server.baseUrl() + QStringLiteral("/gotify"), QStringLiteral("C_test_gotify_token"));
        QTRY_VERIFY_WITH_TIMEOUT(addedSpy.count() == 4, 5000);

        bridge.addAccountPublic(QStringLiteral("feed"), server.baseUrl() + QStringLiteral("/feed.xml"));
        QTRY_VERIFY_WITH_TIMEOUT(addedSpy.count() == 5, 5000);

        QCOMPARE(bridge.accounts()->rowCount(), 5);

        // Real sync populates NotificationListModel with GitHub GraphQL enrichment + group roles + capabilities
        QSignalSpy syncSpy(&bridge, &CoreBridge::syncCompleted);
        bridge.refresh(true);
        QTRY_VERIFY_WITH_TIMEOUT(syncSpy.count() >= 1, 10000);
        QVERIFY(syncSpy.first().first().toBool());

        // With default showRead == false and delayNotificationState == false, unreadOnly filters out read items
        // and facetCountsFiltered(1) matches sidebar unread counts while facetCountsFiltered(-1) counts all!
        const int unreadOnlyVisible = bridge.notifications()->rowCount();
        QVERIFY(unreadOnlyVisible >= 10);
        QVERIFY(bridge.containers()->rowCount() >= 5);
        QVERIFY(bridge.unreadCount() >= 9);
        const auto unreadFacets = bridge.facetCountsFiltered(1);
        const auto allFacets = bridge.facetCountsFiltered(-1);
        QCOMPARE(bridge.categoryCounts().value(QStringLiteral("all")).toInt(), unreadFacets.value(QStringLiteral("all")).toInt());
        QVERIFY(allFacets.value(QStringLiteral("all")).toInt() >= unreadFacets.value(QStringLiteral("all")).toInt());

        // Verify AccountListModel populated displayHandle from Bridge 0.8.0
        QVERIFY(!bridge.accounts()->get(0).value(QStringLiteral("displayHandle")).toString().isEmpty());

        // Toggling showRead == true reveals already-read items AND updates sidebar facets to all items
        bridge.setShowRead(true);
        QVERIFY(bridge.notifications()->rowCount() >= unreadOnlyVisible);
        QCOMPARE(bridge.categoryCounts().value(QStringLiteral("all")).toInt(), allFacets.value(QStringLiteral("all")).toInt());
        bridge.setShowRead(false);
        QCOMPARE(bridge.notifications()->rowCount(), unreadOnlyVisible);
        QCOMPARE(bridge.categoryCounts().value(QStringLiteral("all")).toInt(), unreadFacets.value(QStringLiteral("all")).toInt());

        // Verify GitHub PR #666 real-engine GraphQL enrichment and joined capabilities
        bool sawRichGitHubPr = false;
        bool sawSentryResolve = false;
        bool sawGotifyDelete = false;
        QString gotifyGroupKey;
        QString gotifyAccountId;
        QString gotifyRepoName;
        QVariantMap singleInFlightItem;
        QVariantList batchItems;
        for (int i = 0; i < bridge.notifications()->rowCount(); ++i) {
            const auto row = bridge.notifications()->get(i);
            const QString groupKey = row.value(QStringLiteral("groupKey")).toString();
            QVERIFY(!row.value(QStringLiteral("groupTitle")).toString().isEmpty());
            QVERIFY(!groupKey.isEmpty());
            const auto grp = bridge.notifications()->groupInfoForKey(groupKey);
            QVERIFY(!grp.isEmpty());
            QCOMPARE(grp.value(QStringLiteral("key")).toString(), groupKey);

            const QString forge = row.value(QStringLiteral("forge")).toString();
            if (forge == QStringLiteral("github")
                && row.value(QStringLiteral("identifier")).toString() == QStringLiteral("#666")) {
                QVERIFY(row.value(QStringLiteral("enriched")).toBool());
                QCOMPARE(row.value(QStringLiteral("checksPassed")).toInt(), 14);
                QCOMPARE(row.value(QStringLiteral("checksFailed")).toInt(), 1);
                QCOMPARE(row.value(QStringLiteral("checksTotal")).toInt(), 15);
                QCOMPARE(row.value(QStringLiteral("reviewers")).toList().size(), 3);
                QCOMPARE(row.value(QStringLiteral("labels")).toList().size(), 4);
                QCOMPARE(row.value(QStringLiteral("milestoneTitle")).toString(), QStringLiteral("Y2K38 Readiness"));
                const auto reactions = row.value(QStringLiteral("reactions")).toList();
                QCOMPARE(reactions.size(), 3);
                QVERIFY(!reactions.first().toMap().value(QStringLiteral("emoji")).toString().isEmpty());
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("archive_inbox"));
                QVERIFY(!row.value(QStringLiteral("isDestructiveDone")).toBool());
                QVERIFY(row.value(QStringLiteral("isSafeForAutoDone")).toBool());
                QVERIFY(grp.value(QStringLiteral("safeDoneCount")).toInt() > 0);
                QVERIFY(!bridge.notifications()->safeDoneItemsForGroup(groupKey).isEmpty());
                sawRichGitHubPr = true;
            }
            if (forge == QStringLiteral("sentry")) {
                QVERIFY(row.value(QStringLiteral("canResolve")).toBool());
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("local_dismiss"));
                QVERIFY(!row.value(QStringLiteral("isDestructiveDone")).toBool());
                QVERIFY(row.value(QStringLiteral("isSafeForAutoDone")).toBool());
                QVERIFY(grp.value(QStringLiteral("allSafeDoneLocalDismiss")).toBool());
                sawSentryResolve = true;
            }
            if (forge == QStringLiteral("gotify")) {
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("delete_remote"));
                QVERIFY(row.value(QStringLiteral("isDestructiveDone")).toBool());
                QVERIFY(!row.value(QStringLiteral("isSafeForAutoDone")).toBool());
                QCOMPARE(grp.value(QStringLiteral("safeDoneCount")).toInt(), 0);
                QVERIFY(bridge.notifications()->safeDoneItemsForGroup(groupKey).isEmpty());
                gotifyGroupKey = groupKey;
                gotifyAccountId = row.value(QStringLiteral("accountId")).toString();
                gotifyRepoName = row.value(QStringLiteral("repoFullName")).toString();
                sawGotifyDelete = true;
            }
            if (row.value(QStringLiteral("unread")).toBool()) {
                if (singleInFlightItem.isEmpty()) {
                    singleInFlightItem = QVariantMap{
                        {QStringLiteral("accountId"), row.value(QStringLiteral("accountId"))},
                        {QStringLiteral("id"), row.value(QStringLiteral("id"))},
                    };
                } else if (batchItems.size() < 2) {
                    batchItems.append(QVariantMap{
                        {QStringLiteral("accountId"), row.value(QStringLiteral("accountId"))},
                        {QStringLiteral("id"), row.value(QStringLiteral("id"))},
                    });
                }
            }
        }
        QVERIFY(sawRichGitHubPr);
        QVERIFY(sawSentryResolve);
        QVERIFY(sawGotifyDelete);
        QVERIFY(!gotifyGroupKey.isEmpty());

        // Verify compactDensity property toggle
        QVERIFY(!bridge.compactDensity());
        QSignalSpy densitySpy(&bridge, &CoreBridge::compactDensityChanged);
        bridge.setCompactDensity(true);
        QVERIFY(bridge.compactDensity());
        QCOMPARE(densitySpy.count(), 1);
        bridge.setCompactDensity(false);

        // Verify in-flight deduplication prevents duplicate concurrent single-item mutations
        QVERIFY(!singleInFlightItem.isEmpty());
        {
            const QString aid = singleInFlightItem.value(QStringLiteral("accountId")).toString();
            const QString nid = singleInFlightItem.value(QStringLiteral("id")).toString();
            const QString ckey = aid + QStringLiteral(":") + nid;
            QSignalSpy inFlightSpy(&bridge, &CoreBridge::inFlightChanged);
            const int revBefore = bridge.inFlightRevision();
            bridge.markAsRead(aid, nid);
            QVERIFY(bridge.isInFlight(ckey));
            QCOMPARE(bridge.inFlightRevision(), revBefore + 1);
            // Immediate duplicate trigger is silently ignored while in-flight
            bridge.markAsRead(aid, nid);
            QCOMPARE(bridge.inFlightRevision(), revBefore + 1);
            QTRY_VERIFY_WITH_TIMEOUT(!bridge.isInFlight(ckey), 5000);
            QVERIFY(inFlightSpy.count() >= 2);
        }

        // Verify batch markAsRead works across accounts
        QCOMPARE(batchItems.size(), 2);
        const int unreadBefore = bridge.unreadCount();
        QSignalSpy toastSpy(&bridge, &CoreBridge::toastRequested);
        bridge.markBatchAsRead(batchItems);
        QTRY_VERIFY_WITH_TIMEOUT(toastSpy.count() >= 1, 5000);
        QVERIFY(bridge.unreadCount() < unreadBefore);

        // Verify Smart View filtering delegates cleanly to Rust core
        bridge.setActiveCategory(QStringLiteral("alerts"));
        QVERIFY(bridge.notifications()->rowCount() >= 2);
        bridge.setActiveCategory(QStringLiteral("feeds"));
        QVERIFY(bridge.notifications()->rowCount() >= 2);
        bridge.clearFilters();

        // Network & sleep hooks update status reactively
        bridge.notifyNetworkChange(false);
        bridge.refreshSnapshotSync();
        QVERIFY(!bridge.isOnline());
        QCOMPARE(bridge.status(), QStringLiteral("offline"));
        bridge.notifyNetworkChange(true);
        bridge.notifySystemSleep();
        bridge.refreshSnapshotSync();
        QVERIFY(bridge.isPaused());
        bridge.notifySystemWake();
        bridge.refreshSnapshotSync();
        QVERIFY(!bridge.isPaused());

        // Atomic selectContainer scopes both accountId and repository in a single queryChanged
        {
            QSignalSpy querySpy(&bridge, &CoreBridge::queryChanged);
            bridge.selectContainer(gotifyAccountId, gotifyRepoName);
            QCOMPARE(querySpy.count(), 1);
            QCOMPARE(bridge.activeAccountId(), gotifyAccountId);
            QCOMPARE(bridge.activeRepository(), gotifyRepoName);
            QVERIFY(bridge.notifications()->rowCount() >= 1);

            // Removing the owning account clears both activeAccountId and activeRepository
            QSignalSpy removeToastSpy(&bridge, &CoreBridge::toastRequested);
            bridge.removeAccount(gotifyAccountId);
            QTRY_VERIFY_WITH_TIMEOUT(removeToastSpy.count() >= 1, 5000);
            QVERIFY(bridge.activeAccountId().isEmpty());
            QVERIFY(bridge.activeRepository().isEmpty());
        }
    }
#endif

    void testI18nLanguageSwitching() {
        I18nHelper i18n;

        // Core CABI supportedLanguages() exposes all 12 canonical LTR languages
        const QVariantList langs = i18n.supportedLanguages();
        QCOMPARE(langs.size(), 12);
        const QStringList expectedCodes = {
            QStringLiteral("en"),
            QStringLiteral("zh-Hans"),
            QStringLiteral("zh-Hant"),
            QStringLiteral("ja"),
            QStringLiteral("ko"),
            QStringLiteral("de"),
            QStringLiteral("fr"),
            QStringLiteral("es"),
            QStringLiteral("pt-BR"),
            QStringLiteral("ru"),
            QStringLiteral("it"),
            QStringLiteral("pl"),
        };
        QStringList actualCodes;
        for (const QVariant &v : langs) {
            const QVariantMap entry = v.toMap();
            const QString code = entry.value(QStringLiteral("code")).toString();
            actualCodes.append(code);
            QVERIFY(!entry.value(QStringLiteral("nativeName")).toString().isEmpty());
            QVERIFY(!entry.value(QStringLiteral("englishName")).toString().isEmpty());
            QVERIFY(!entry.value(QStringLiteral("posixLocale")).toString().isEmpty());
            if (code == QStringLiteral("zh-Hant")) {
                QCOMPARE(entry.value(QStringLiteral("posixLocale")).toString(), QStringLiteral("zh_TW"));
            } else if (code == QStringLiteral("pt-BR")) {
                QCOMPARE(entry.value(QStringLiteral("posixLocale")).toString(), QStringLiteral("pt_BR"));
            }
        }
        QCOMPARE(actualCodes, expectedCodes);

        // Locale matching delegates to forgecue_resolve_language across all 12 languages
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hans")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh_CN.UTF-8")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-SG")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hans-US")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hant")}), QStringLiteral("zh-Hant"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-TW")}), QStringLiteral("zh-Hant"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh_HK.UTF-8")}), QStringLiteral("zh-Hant"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-MO")}), QStringLiteral("zh-Hant"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("pt-PT")}), QStringLiteral("pt-BR"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("ja-JP")}), QStringLiteral("ja"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("ko_KR.UTF-8")}), QStringLiteral("ko"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("de-AT")}), QStringLiteral("de"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("fr-FR")}), QStringLiteral("fr"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("es-MX")}), QStringLiteral("es"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("ru_RU.UTF-8")}), QStringLiteral("ru"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("it-CH")}), QStringLiteral("it"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("pl-PL")}), QStringLiteral("pl"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("sv-SE")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QStringLiteral("zh-TW"), {QStringLiteral("zh-CN")}), QStringLiteral("zh-Hant"));
        QCOMPARE(I18nHelper::resolveLanguage(QStringLiteral("zh-CN"), {QStringLiteral("en-US")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QStringLiteral("pl-PL"), {QStringLiteral("en-US")}), QStringLiteral("pl"));

        // Verify live KI18n .mo catalog switching across all 12 languages + msgctxt disambiguation
        struct LangExpectation {
            const char *code;
            const char *settings;
            const char *stateOpen;
            const char *openAction;
        };
        const LangExpectation expectations[] = {
            {"en", "Settings", "Open", "Open"},
            {"zh-Hans", "设置", "开启", "打开"},
            {"zh-Hant", "設定", "開啟中", "開啟"},
            {"ja", "設定", "オープン", "開く"},
            {"ko", "설정", "열림", "열기"},
            {"de", "Einstellungen", "Offen", "Öffnen"},
            {"fr", "Paramètres", "Ouvert", "Ouvrir"},
            {"es", "Preferencias", "Abierto", "Abrir"},
            {"pt-BR", "Configurações", "Aberto", "Abrir"},
            {"ru", "Параметры", "Открыто", "Открыть"},
            {"it", "Impostazioni", "Aperto", "Apri"},
            {"pl", "Ustawienia", "Otwarte", "Otwórz"},
        };

        for (const auto &exp : expectations) {
            i18n.setLanguage(QString::fromLatin1(exp.code));
            QCOMPARE(i18n.language(), QString::fromLatin1(exp.code));
            QCOMPARE(i18n.trKey(QStringLiteral("settings")), QString::fromUtf8(exp.settings));
            QCOMPARE(i18n.trKey(QStringLiteral("stateOpen")), QString::fromUtf8(exp.stateOpen));
            QCOMPARE(i18n.trKey(QStringLiteral("openInBrowser")), QString::fromUtf8(exp.openAction));
            // Format templates must preserve %1 / %2 cleanly with zero KI18n missing-argument markers
            const QString syncingFmt = i18n.trKey(QStringLiteral("statusSyncingFmt"));
            QVERIFY(syncingFmt.contains(QStringLiteral("%1")));
            QVERIFY(syncingFmt.contains(QStringLiteral("%2")));
            QVERIFY(!syncingFmt.contains(QStringLiteral("I18N_ARGUMENT_MISSING")));
            const QString dlFmt = i18n.trKey(QStringLiteral("updateStatusDownloadingFmt"));
            QVERIFY(dlFmt.contains(QStringLiteral("%1%")));
            QVERIFY(!dlFmt.contains(QStringLiteral("I18N_ARGUMENT_MISSING")));
        }

        // Verify loopback repository names are NOT stripped in production
        QCOMPARE(
            i18n.localizeGroupTitle(
                QStringLiteral("REPOSITORY"),
                QStringLiteral("repo:localhost/my-repo"),
                QStringLiteral("localhost/my-repo"),
                QStringLiteral("en")
            ),
            QStringLiteral("localhost/my-repo")
        );

        // Verify Simplified Chinese platform, auth method, localized Unknown error, and group title helpers
        i18n.setLanguage(QStringLiteral("zh-Hans"));
        QCOMPARE(cabi::ParsedError::fromJsonBytes(QByteArray()).message, QStringLiteral("未知错误"));
        QCOMPARE(i18n.trKey(QStringLiteral("sourceCat_issue_tracker")), QStringLiteral("问题追踪"));
        QCOMPARE(i18n.localizePlatform(QStringLiteral("GitLab Self-Managed"), QStringLiteral("zh-Hans")),
                 QStringLiteral("GitLab 自托管"));
        QCOMPARE(i18n.localizePlatform(QStringLiteral("Atom / RSS Feed"), QStringLiteral("zh-Hans")),
                 QStringLiteral("Atom / RSS 订阅源"));
        QCOMPARE(i18n.localizeAuthMethod(QStringLiteral("pat"), QStringLiteral("Personal Access Token"), QStringLiteral("zh-Hans")),
                 QStringLiteral("个人访问令牌"));
        QCOMPARE(i18n.localizeGroupTitle(QStringLiteral("URGENCY"), QStringLiteral("urgency:urgent"), QStringLiteral("Urgent"), QStringLiteral("zh-Hans")),
                 QStringLiteral("紧急"));
        QCOMPARE(i18n.localizeGroupTitle(QStringLiteral("SOURCE_CATEGORY"), QStringLiteral("category:push_relay"), QStringLiteral("Push Relays"), QStringLiteral("zh-Hans")),
                 QStringLiteral("推送中继"));

        // Verify German platform localization
        QCOMPARE(i18n.localizePlatform(QStringLiteral("GitLab Self-Managed"), QStringLiteral("de")),
                 QStringLiteral("GitLab Selbstverwaltet"));

        // Verify 3-form Slavic gettext plurals via ki18ndp (Russian & Polish)
        i18n.setLanguage(QStringLiteral("ru"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 1),
                 QStringLiteral("1 непрочитанное уведомление"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 2),
                 QStringLiteral("2 непрочитанных уведомления"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 5),
                 QStringLiteral("5 непрочитанных уведомлений"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 21),
                 QStringLiteral("21 непрочитанное уведомление"));

        i18n.setLanguage(QStringLiteral("pl"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 1),
                 QStringLiteral("1 nieprzeczytane powiadomienie"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 2),
                 QStringLiteral("2 nieprzeczytane powiadomienia"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 5),
                 QStringLiteral("5 nieprzeczytanych powiadomień"));

        // Switching back to English restores untranslated source strings cleanly
        i18n.setLanguage(QStringLiteral("en"));
        QCOMPARE(cabi::ParsedError::fromJsonBytes(QByteArray()).message, QStringLiteral("Unknown error"));
        QCOMPARE(i18n.trKey(QStringLiteral("settings")), QStringLiteral("Settings"));
        QCOMPARE(i18n.trKey(QStringLiteral("stateActionRequired")), QStringLiteral("Action required"));
        QCOMPARE(i18n.trKey(QStringLiteral("stateCancelled")), QStringLiteral("Cancelled"));
        QCOMPARE(i18n.trKey(QStringLiteral("stateTimedOut")), QStringLiteral("Timed out"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 1),
                 QStringLiteral("1 unread notification"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 3),
                 QStringLiteral("3 unread notifications"));
        QCOMPARE(i18n.trPluralRatio(QStringLiteral("%1/%2 thread"), QStringLiteral("%1/%2 threads"), 1, 1),
                 QStringLiteral("1/1 thread"));
        QCOMPARE(i18n.trPluralRatio(QStringLiteral("%1/%2 thread"), QStringLiteral("%1/%2 threads"), 1, 5),
                 QStringLiteral("1/5 threads"));
        QCOMPARE(i18n.trPluralCtx(QStringLiteral("CI checks status"), QStringLiteral("%1 failed"), QStringLiteral("%1 failed"), 2),
                 QStringLiteral("2 failed"));

        // DATE group localization compares against LOCAL calendar date via forgecue_classify_date_group
        const QDate localToday = QDate::currentDate();
        const QString localTodayIso = localToday.toString(Qt::ISODate);
        const QString localYesterdayIso = localToday.addDays(-1).toString(Qt::ISODate);
        QCOMPARE(
            i18n.localizeGroupTitle(
                QStringLiteral("DATE"),
                QStringLiteral("date:") + localTodayIso,
                localTodayIso,
                QStringLiteral("en")
            ),
            QStringLiteral("Today")
        );
        QCOMPARE(
            i18n.localizeGroupTitle(
                QStringLiteral("DATE"),
                QStringLiteral("date:") + localYesterdayIso,
                localYesterdayIso,
                QStringLiteral("en")
            ),
            QStringLiteral("Yesterday")
        );

        // Relative time formatting via forgecue_classify_relative_time (compact & status bar styles)
        const qint64 nowMs = 1798538400000LL;
        QCOMPARE(i18n.formatRelativeTime(nowMs - 10 * 1000LL, true, nowMs), QStringLiteral("now"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 10 * 1000LL, false, nowMs), QStringLiteral("just now"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 5 * 60 * 1000LL, true, nowMs), QStringLiteral("5m"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 5 * 60 * 1000LL, false, nowMs), QStringLiteral("5m ago"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 3 * 3600 * 1000LL, true, nowMs), QStringLiteral("3h"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 3 * 3600 * 1000LL, false, nowMs), QStringLiteral("3h ago"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 2 * 86400 * 1000LL, true, nowMs), QStringLiteral("2d"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 21 * 86400 * 1000LL, true, nowMs), QStringLiteral("3w"));
        QCOMPARE(i18n.formatRelativeTime(nowMs - 21 * 86400 * 1000LL, false, nowMs), QStringLiteral("3w ago"));

        // Verify ALL ErrorKinds, ALL 21 NotificationReasons, ALL 24 SubjectStates (+ closed_unmerged),
        // and known issueFields localize cleanly in English & Simplified Chinese
        const QStringList allErrorKinds = {
            QStringLiteral("bad_credentials"),
            QStringLiteral("missing_scopes"),
            QStringLiteral("sso_required"),
            QStringLiteral("ip_allowlist"),
            QStringLiteral("action_forbidden"),
            QStringLiteral("rate_limited"),
            QStringLiteral("network"),
            QStringLiteral("offline"),
            QStringLiteral("timeout"),
            QStringLiteral("server_error"),
            QStringLiteral("not_found"),
            QStringLiteral("validation"),
            QStringLiteral("storage"),
            QStringLiteral("credential_store"),
            QStringLiteral("config"),
            QStringLiteral("config_read_only"),
            QStringLiteral("cancelled"),
            QStringLiteral("not_running"),
            QStringLiteral("unsupported"),
            QStringLiteral("unknown"),
        };
        for (const QString &kind : allErrorKinds) {
            const QString enText = i18n.localizeError(kind, QStringLiteral("raw fallback"), QStringLiteral("en"));
            const QString zhText = i18n.localizeError(kind, QStringLiteral("raw fallback"), QStringLiteral("zh-Hans"));
            QVERIFY2(!enText.isEmpty() && enText != QStringLiteral("raw fallback"), qPrintable(kind));
            QVERIFY2(!zhText.isEmpty() && zhText != enText, qPrintable(kind));
        }

        const QStringList all21Reasons = {
            QStringLiteral("agent_session_finished"),
            QStringLiteral("alert"),
            QStringLiteral("approval_requested"),
            QStringLiteral("assign"),
            QStringLiteral("attention_requested"),
            QStringLiteral("author"),
            QStringLiteral("broadcast"),
            QStringLiteral("ci_activity"),
            QStringLiteral("comment"),
            QStringLiteral("invitation"),
            QStringLiteral("manual"),
            QStringLiteral("member_feature_requested"),
            QStringLiteral("mention"),
            QStringLiteral("reply"),
            QStringLiteral("review_requested"),
            QStringLiteral("security_advisory_credit"),
            QStringLiteral("security_alert"),
            QStringLiteral("state_change"),
            QStringLiteral("subscribed"),
            QStringLiteral("team_mention"),
            QStringLiteral("other"),
        };
        QCOMPARE(all21Reasons.size(), 21);
        for (const QString &slug : all21Reasons) {
            const QString enVal = i18n.localizeReason(slug, QStringLiteral("en"));
            const QString zhVal = i18n.localizeReason(slug, QStringLiteral("zh-Hans"));
            QVERIFY2(!enVal.isEmpty() && !enVal.contains(QLatin1Char('_')), qPrintable(slug));
            QVERIFY2(!zhVal.isEmpty() && zhVal != enVal, qPrintable(slug));
        }

        const QStringList all25States = {
            QStringLiteral("open"),
            QStringLiteral("reopened"),
            QStringLiteral("closed"),
            QStringLiteral("closed_unmerged"),
            QStringLiteral("completed"),
            QStringLiteral("duplicate"),
            QStringLiteral("not_planned"),
            QStringLiteral("resolved"),
            QStringLiteral("merged"),
            QStringLiteral("draft"),
            QStringLiteral("merge_queue"),
            QStringLiteral("answered"),
            QStringLiteral("outdated"),
            QStringLiteral("action_required"),
            QStringLiteral("cancelled"),
            QStringLiteral("failure"),
            QStringLiteral("in_progress"),
            QStringLiteral("pending"),
            QStringLiteral("queued"),
            QStringLiteral("requested"),
            QStringLiteral("skipped"),
            QStringLiteral("stale"),
            QStringLiteral("success"),
            QStringLiteral("timed_out"),
            QStringLiteral("waiting"),
        };
        QCOMPARE(all25States.size(), 25);
        for (const QString &slug : all25States) {
            const QString enVal = i18n.localizeState(slug, QStringLiteral("en"));
            const QString zhVal = i18n.localizeState(slug, QStringLiteral("zh-Hans"));
            QVERIFY2(!enVal.isEmpty() && !enVal.contains(QLatin1Char('_')), qPrintable(slug));
            QVERIFY2(!zhVal.isEmpty() && zhVal != enVal, qPrintable(slug));
        }

        const QStringList knownFields = {
            QStringLiteral("Priority"),
            QStringLiteral("Severity"),
            QStringLiteral("Level"),
            QStringLiteral("Status"),
            QStringLiteral("Team"),
            QStringLiteral("Assignee"),
            QStringLiteral("Project"),
            QStringLiteral("Cycle"),
            QStringLiteral("Estimate"),
            QStringLiteral("Environment"),
            QStringLiteral("Release"),
            QStringLiteral("Culprit"),
            QStringLiteral("Events"),
            QStringLiteral("Users"),
        };
        for (const QString &field : knownFields) {
            const QString enVal = i18n.localizeIssueFieldName(field, QStringLiteral("en"));
            const QString zhVal = i18n.localizeIssueFieldName(field, QStringLiteral("zh-Hans"));
            QVERIFY2(!enVal.isEmpty(), qPrintable(field));
            QVERIFY2(!zhVal.isEmpty() && zhVal != enVal, qPrintable(field));
        }
        QCOMPARE(
            i18n.localizeIssueFieldName(QStringLiteral("Custom Squad Field"), QStringLiteral("zh-Hans")),
            QStringLiteral("Custom Squad Field")
        );
    }

    void testThemeControllerTintsMonochromeSvgAndEmitsFontsChanged() {
        const QByteArray blackSquareSvg = QByteArrayLiteral(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\" width=\"16\" height=\"16\">"
            "<rect x=\"2\" y=\"2\" width=\"12\" height=\"12\" fill=\"#000000\"/>"
            "</svg>"
        );
        const QColor breezeDarkText(QStringLiteral("#eff0f1"));
        const QIcon tinted = ThemeController::createTintedSvgIcon(blackSquareSvg, breezeDarkText);
        QVERIFY(!tinted.isNull());

        const QImage rendered = tinted.pixmap(QSize(16, 16)).toImage();
        QCOMPARE(rendered.size(), QSize(16, 16));
        const QColor centerPx = rendered.pixelColor(8, 8);
        QCOMPARE(centerPx.red(), breezeDarkText.red());
        QCOMPARE(centerPx.green(), breezeDarkText.green());
        QCOMPARE(centerPx.blue(), breezeDarkText.blue());
        QCOMPARE(centerPx.alpha(), 255);
        QCOMPARE(rendered.pixelColor(0, 0).alpha(), 0);

        // Verify 2x HiDPI ScaledPixmapHook produces exact 32x32 physical pixels with DPR 2.0
        const QPixmap hiDpiPm = tinted.pixmap(QSize(16, 16), 2.0);
        QCOMPARE(hiDpiPm.size(), QSize(32, 32));
        QCOMPARE(hiDpiPm.devicePixelRatio(), 2.0);

        ThemeController theme;
        QSignalSpy fontsSpy(&theme, &ThemeController::fontsChanged);
        QEvent fontEv(QEvent::ApplicationFontChange);
        QCoreApplication::sendEvent(QCoreApplication::instance(), &fontEv);
        QVERIFY(fontsSpy.count() >= 1);
    }
};

QTEST_MAIN(CoreBridgeTest)
#include "test_core_bridge.moc"

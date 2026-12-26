#include "core/AccountListModel.h"
#include "core/ContainerListModel.h"
#include "core/CoreBridge.h"
#include "core/NotificationListModel.h"
#include "core/ProviderListModel.h"
#include "demo/DemoMockServer.h"
#include "platform/I18nHelper.h"

#include <forgecue_cabi.h>

#include <QJsonObject>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QtTest/QtTest>

using namespace forgecue;

class CoreBridgeTest : public QObject {
    Q_OBJECT

private Q_SLOTS:
    void testEngineLifecycleAndZeroLeaks() {
        const uint64_t before = forgecue_cabi_active_engine_count();
        {
            CoreBridge bridge;
            QCOMPARE(bridge.contractVersion(), QStringLiteral("0.6.0"));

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

    void testProviderListModelHasAll15ProvidersAndFiltering() {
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
        QVERIFY(gh.value(QStringLiteral("supportsDeviceFlow")).toBool());

        const auto gotify = providers->findById(QStringLiteral("gotify"));
        QCOMPARE(gotify.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("delete_remote"));

        const auto sentry = providers->findById(QStringLiteral("sentry"));
        QCOMPARE(sentry.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("local_dismiss"));
        QVERIFY(sentry.value(QStringLiteral("supportsRemoteResolve")).toBool());

        providers->setCategoryFilter(QStringLiteral("observability"));
        QCOMPARE(providers->rowCount(), 1);
        QCOMPARE(providers->get(0).value(QStringLiteral("id")).toString(), QStringLiteral("sentry"));

        providers->setCategoryFilter({});
        providers->setSearchFilter(QStringLiteral("gotify"));
        QCOMPARE(providers->rowCount(), 1);
        QCOMPARE(providers->get(0).value(QStringLiteral("id")).toString(), QStringLiteral("gotify"));
    }

    void testConfigRoundtripAndStrictValidation() {
        QTemporaryDir tempDir;
        QVERIFY(tempDir.isValid());

        CoreBridge bridge;
        QJsonObject initCfg{
            {QStringLiteral("storageDir"), tempDir.path()},
            {QStringLiteral("configPath"), tempDir.filePath(QStringLiteral("config.json"))},
            {QStringLiteral("inMemoryStorage"), false},
            {QStringLiteral("inMemoryCredentials"), true},
            {QStringLiteral("enableBackgroundScheduler"), false},
        };
        QVERIFY(bridge.initialize(initCfg));
        QVERIFY(bridge.configValid());

        QVariantMap cfg = bridge.config();
        QVariantMap settings = cfg.value(QStringLiteral("settings")).toMap();
        settings.insert(QStringLiteral("fetchIntervalMs"), 180000);
        settings.insert(QStringLiteral("participating"), true);
        cfg.insert(QStringLiteral("settings"), settings);

        QVariantMap ui = cfg.value(QStringLiteral("ui")).toMap();
        ui.insert(QStringLiteral("theme"), QStringLiteral("DARK"));
        ui.insert(QStringLiteral("groupBy"), QStringLiteral("URGENCY"));
        cfg.insert(QStringLiteral("ui"), ui);

        QVERIFY(bridge.updateConfig(cfg));
        QCOMPARE(bridge.groupBy(), QStringLiteral("URGENCY"));

        // Toolbar groupBy change persists to config and survives reloadConfig()
        bridge.setGroupBy(QStringLiteral("DATE"));
        QCOMPARE(bridge.groupBy(), QStringLiteral("DATE"));
        QCOMPARE(
            bridge.config().value(QStringLiteral("ui")).toMap().value(QStringLiteral("groupBy")).toString(),
            QStringLiteral("DATE")
        );
        QVERIFY(bridge.reloadConfig());
        QCOMPARE(bridge.groupBy(), QStringLiteral("DATE"));

        // Invalid config rejected strictly (fetchIntervalMs = 500ms < 60,000ms)
        QVariantMap badCfg = bridge.config();
        QVariantMap badSettings = badCfg.value(QStringLiteral("settings")).toMap();
        badSettings.insert(QStringLiteral("fetchIntervalMs"), 500);
        badCfg.insert(QStringLiteral("settings"), badSettings);
        QVERIFY(!bridge.updateConfig(badCfg));

        // Search token validation via core
        const auto validTok = bridge.validateSearchToken(QStringLiteral("org:kde"));
        QVERIFY(validTok.value(QStringLiteral("ok")).toBool());
        QCOMPARE(validTok.value(QStringLiteral("canonical")).toString(), QStringLiteral("org:kde"));

        const auto invalidTok = bridge.validateSearchToken(QStringLiteral("bogus:value"));
        QVERIFY(!invalidTok.value(QStringLiteral("ok")).toBool());
        QVERIFY(!invalidTok.value(QStringLiteral("error")).toString().isEmpty());

        // Reset settings restores defaults cleanly
        QVERIFY(bridge.resetSettings());
        QCOMPARE(bridge.config().value(QStringLiteral("settings")).toMap().value(QStringLiteral("fetchIntervalMs")).toInt(), 60000);
    }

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

        QVERIFY(bridge.notifications()->rowCount() >= 10);
        QVERIFY(bridge.containers()->rowCount() >= 5);
        QVERIFY(bridge.unreadCount() >= 9);

        // Verify GitHub PR #666 real-engine GraphQL enrichment and joined capabilities
        bool sawRichGitHubPr = false;
        bool sawSentryResolve = false;
        bool sawGotifyDelete = false;
        QString gotifyGroupKey;
        QString gotifyAccountId;
        QString gotifyRepoName;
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
                QCOMPARE(row.value(QStringLiteral("reactions")).toList().size(), 3);
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("archive_inbox"));
                QVERIFY(grp.value(QStringLiteral("safeDoneCount")).toInt() > 0);
                QVERIFY(!bridge.notifications()->safeDoneItemsForGroup(groupKey).isEmpty());
                sawRichGitHubPr = true;
            }
            if (forge == QStringLiteral("sentry")) {
                QVERIFY(row.value(QStringLiteral("canResolve")).toBool());
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("local_dismiss"));
                QVERIFY(grp.value(QStringLiteral("allSafeDoneLocalDismiss")).toBool());
                sawSentryResolve = true;
            }
            if (forge == QStringLiteral("gotify")) {
                QCOMPARE(row.value(QStringLiteral("doneSemantics")).toString(), QStringLiteral("delete_remote"));
                QCOMPARE(grp.value(QStringLiteral("safeDoneCount")).toInt(), 0);
                QVERIFY(bridge.notifications()->safeDoneItemsForGroup(groupKey).isEmpty());
                gotifyGroupKey = groupKey;
                gotifyAccountId = row.value(QStringLiteral("accountId")).toString();
                gotifyRepoName = row.value(QStringLiteral("repoFullName")).toString();
                sawGotifyDelete = true;
            }
            if (row.value(QStringLiteral("unread")).toBool() && batchItems.size() < 2) {
                batchItems.append(QVariantMap{
                    {QStringLiteral("accountId"), row.value(QStringLiteral("accountId"))},
                    {QStringLiteral("id"), row.value(QStringLiteral("id"))},
                });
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

    void testI18nLanguageSwitching() {
        I18nHelper i18n;
        i18n.setLanguage(QStringLiteral("en"));
        QCOMPARE(i18n.trKey(QStringLiteral("settings")), QStringLiteral("Settings"));

        i18n.setLanguage(QStringLiteral("zh-Hans"));
        QCOMPARE(i18n.trKey(QStringLiteral("settings")), QStringLiteral("设置"));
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

        // Locale matching parity with forgecue::Language::match_locale_tag
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hans")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh_CN.UTF-8")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-SG")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hans-US")}), QStringLiteral("zh-Hans"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-Hant")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-TW")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh_HK")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("zh-MO")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QString(), {QStringLiteral("fr-FR")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QStringLiteral("zh-TW"), {QStringLiteral("zh-CN")}), QStringLiteral("en"));
        QCOMPARE(I18nHelper::resolveLanguage(QStringLiteral("zh-CN"), {QStringLiteral("en-US")}), QStringLiteral("zh-Hans"));
    }
};

QTEST_MAIN(CoreBridgeTest)
#include "test_core_bridge.moc"

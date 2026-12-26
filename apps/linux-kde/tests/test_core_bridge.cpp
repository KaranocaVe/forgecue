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

        // Verify Simplified Chinese platform, auth method, and group title helpers
        i18n.setLanguage(QStringLiteral("zh-Hans"));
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
        QCOMPARE(i18n.trKey(QStringLiteral("settings")), QStringLiteral("Settings"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 1),
                 QStringLiteral("1 unread notification"));
        QCOMPARE(i18n.trPlural(QStringLiteral("%1 unread notification"), QStringLiteral("%1 unread notifications"), 3),
                 QStringLiteral("3 unread notifications"));
    }
};

QTEST_MAIN(CoreBridgeTest)
#include "test_core_bridge.moc"

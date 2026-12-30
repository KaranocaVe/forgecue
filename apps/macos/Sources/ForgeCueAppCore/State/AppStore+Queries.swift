import ForgeCueFFI
import Foundation

// MARK: - Snapshot Indexing, Lazy Popover Gating & Zero-Duplication Core Queries

public extension AppStore {
    /// True when the account's body rows should render in the Menu Bar Popover.
    /// Single-account popovers with hidden account headers must NEVER trap the user in a blank
    /// state even if that account ID was previously persisted in `collapsedAccountIds`.
    func shouldShowPopoverAccountBody(accountId: String, showAccountHeader: Bool) -> Bool {
        !showAccountHeader || !collapsedAccountIds.contains(accountId)
    }

    /// Currently visible (uncollapsed) items in the Menu Bar Popover in exact visual order so
    /// keyboard `↑`/`↓` navigation never targets notifications hidden inside collapsed sections.
    var visiblePopoverItems: [FfiNotification] {
        let groupBy = config.ui.groupBy
        if groupBy == "DATE" {
            return popoverItems
        }
        if ["ACCOUNT", "SOURCE_CATEGORY", "URGENCY"].contains(groupBy) {
            if popoverGroups.isEmpty {
                return popoverItems
            }
            return popoverGroups
                .filter { !collapsedRepoKeys.contains($0.id) }
                .flatMap(\.notifications)
        }
        if popoverAccountSections.isEmpty {
            return popoverItems
        }
        var out: [FfiNotification] = []
        let showAccountHeader = snapshot.accounts.count > 1 || config.ui.showAccountHeader
        for acctSection in popoverAccountSections {
            if !shouldShowPopoverAccountBody(accountId: acctSection.account.id, showAccountHeader: showAccountHeader) {
                continue
            }
            if !acctSection.repoSections.isEmpty {
                for repoSection in acctSection.repoSections {
                    let redundantHeader = showAccountHeader && (
                        repoSection.repoFullName == acctSection.account.login
                            || PresentationMapping.displayContainerName(repoSection.repoFullName)
                            == PresentationMapping.displayAccountHandle(acctSection.account)
                    )
                    if !redundantHeader && collapsedRepoKeys.contains(repoSection.id) {
                        continue
                    }
                    out.append(contentsOf: repoSection.notifications)
                }
            } else {
                out.append(contentsOf: acctSection.notifications)
            }
        }
        return out
    }

    /// Matches the visible inbox's read/unread scope so sidebar Smart View counts always stay
    /// aligned with what the user sees in the inbox list.
    var effectiveFacetUnreadOnly: Bool? {
        (!config.settings.fetchReadNotifications && !config.settings.delayNotificationState) ? true : nil
    }

    func fetchFacetCountsFromCore() -> FacetCountsModel {
        FacetCountsModel(ffi: engine.facetCountsFiltered(unreadOnly: effectiveFacetUnreadOnly))
    }

    func refreshSnapshotFromCore() {
        let wasEmpty = visibleNotifications.isEmpty
        self.snapshot = engine.snapshot()
        self.activeGlobalError = self.snapshot.globalError
        self.facetCounts = self.fetchFacetCountsFromCore()
        self.localAccountFilters = pendingLocalAccountFilters ?? engine.localAccountFilters()
        self.rebuildSnapshotIndexes()
        self.validateRestoredSidebarDestination()
        self.requeryAllSurfaces()
        self.notificationsDelivery.syncBadgeCount(Int(snapshot.badgeCount))

        // On cold launch initial sync population, select the first item without stealing focus.
        if wasEmpty && selectedNotificationKeys.isEmpty && !visibleNotifications.isEmpty {
            restoreOrSelectInitialMainItem()
        }
    }

    /// Query visible notifications via Rust Core (`FfiEngine.queryNotifications` / `queryGroups`),
    /// delegating ALL sidebar destination and Apple Mail category predicates to Rust Core.
    func requeryVisibleNotifications(preserveAdjacentSelection: Bool = true) {
        let previousItems = self.visibleNotifications
        let previousSingleIndex: Int? = {
            guard selectedNotificationKeys.count == 1, let key = selectedNotificationKeys.first else {
                return nil
            }
            return previousItems.firstIndex(where: { $0.compositeKey == key })
        }()

        let trimmed = mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let broadenToAll = !trimmed.isEmpty && mainSearchScope == .allNotifications

        var queryAccountIds = localAccountFilters
        var unreadOnly: Bool? = (!broadenToAll && activeCategory == .unread) ? true : nil
        var repository: String? = nil
        var categorySlug: String? = (!broadenToAll && activeCategory != .all && activeCategory != .unread)
            ? activeCategory.rawValue
            : nil

        if !broadenToAll {
            switch sidebarSelection {
            case .inbox:
                break
            case .unread:
                unreadOnly = true
            case .reviewRequests:
                categorySlug = "reviews"
            case .mentions:
                categorySlug = "mentions"
            case .alerts:
                categorySlug = "alerts"
            case .tasks:
                categorySlug = "tasks"
            case .feeds:
                categorySlug = "feeds"
            case .account(let aid):
                queryAccountIds = [aid]
            case .container(let aid, let fullName):
                queryAccountIds = [aid]
                repository = fullName
            }
        }

        let sortOrder: String = switch config.ui.groupBy {
        case "DATE": "updated_desc"
        case "URGENCY": "urgency_then_updated"
        default: "stabilized"
        }

        let params = FfiQueryParams(
            searchQuery: trimmed.isEmpty ? nil : trimmed,
            accountIds: queryAccountIds,
            unreadOnly: unreadOnly,
            reasons: [],
            forges: [],
            sourceCategories: [],
            urgencies: [],
            repository: repository,
            category: categorySlug,
            groupBy: config.ui.groupBy,
            sortOrder: sortOrder,
            applyAccountFilter: true,
            deduplicateByUrl: false,
            limit: nil
        )

        let hidden = pendingOptimisticHiddenKeys
        if config.ui.groupBy == "DATE" {
            let rawResults = ((try? engine.queryNotifications(params: params)) ?? [])
                .filter { !hidden.contains($0.compositeKey) }
            self.visibleNotifications = applyDemoDecorator(rawResults)
            self.groupedVisibleSections = []
        } else {
            let coreGroups = (try? engine.queryGroups(params: params)) ?? []
            let sections = coreGroups.compactMap { group -> RepoNotificationSection? in
                let filtered = group.notifications.filter { !hidden.contains($0.compositeKey) }
                guard !filtered.isEmpty else { return nil }
                var mutated = group
                mutated.notifications = applyDemoDecorator(filtered)
                mutated.unreadCount = UInt64(mutated.notifications.filter(\.unread).count)
                return RepoNotificationSection(group: mutated)
            }
            self.groupedVisibleSections = sections
            self.visibleNotifications = sections.flatMap(\.notifications)
        }
        let results = self.visibleNotifications
        let validKeys = Set(results.map(\.compositeKey))

        if !selectedNotificationKeys.isEmpty {
            let surviving = selectedNotificationKeys.intersection(validKeys)
            if !surviving.isEmpty {
                if surviving != selectedNotificationKeys {
                    selectedNotificationKeys = surviving
                }
            } else if preserveAdjacentSelection, let oldIdx = previousSingleIndex, !results.isEmpty {
                selectedNotificationKeys = [results[min(oldIdx, results.count - 1)].compositeKey]
            } else {
                selectedNotificationKeys = []
            }
        } else if previousItems.isEmpty, !results.isEmpty {
            restoreOrSelectInitialMainItem()
        }
    }

    /// Re-query and cache notifications for the Menu Bar Window using Rust Core `queryGroups`
    /// across all 5 grouping modes (`REPOSITORY`, `DATE`, `ACCOUNT`, `SOURCE_CATEGORY`, `URGENCY`)
    /// with ZERO per-account notification re-grouping in Swift.
    func requeryPopoverNotifications(preserveAdjacentSelection: Bool = true) {
        popoverQueryCount += 1
        popoverNeedsRequery = false

        let previousItems = self.visiblePopoverItems
        let previousSelectedIndex = popoverSelectedKey.flatMap { key in
            previousItems.firstIndex(where: { $0.compositeKey == key })
        }

        let trimmed = popoverSearchText.trimmingCharacters(in: .whitespacesAndNewlines)
        let groupBy = config.ui.groupBy
        let sortOrder: String = switch groupBy {
        case "DATE": "updated_desc"
        case "URGENCY": "urgency_then_updated"
        default: "stabilized"
        }

        func makeParams(groupBy overrideGroupBy: String) -> FfiQueryParams {
            FfiQueryParams(
                searchQuery: trimmed.isEmpty ? nil : trimmed,
                accountIds: localAccountFilters,
                unreadOnly: popoverScope == .unread ? true : nil,
                reasons: [],
                forges: [],
                sourceCategories: [],
                urgencies: [],
                repository: nil,
                category: popoverScope == .reviews ? "reviews" : nil,
                groupBy: overrideGroupBy,
                sortOrder: sortOrder,
                applyAccountFilter: true,
                deduplicateByUrl: false,
                limit: nil
            )
        }

        let hidden = pendingOptimisticHiddenKeys

        func mapCoreGroups(_ rawGroups: [FfiNotificationGroup]) -> [RepoNotificationSection] {
            rawGroups.compactMap { group -> RepoNotificationSection? in
                let filtered = group.notifications.filter { !hidden.contains($0.compositeKey) }
                guard !filtered.isEmpty else { return nil }
                var mutated = group
                mutated.notifications = applyDemoDecorator(filtered)
                mutated.unreadCount = UInt64(mutated.notifications.filter(\.unread).count)
                return RepoNotificationSection(group: mutated)
            }
        }

        let mappedGroups: [RepoNotificationSection]
        let results: [FfiNotification]
        if groupBy == "DATE" {
            mappedGroups = []
            let rawResults = ((try? engine.queryNotifications(params: makeParams(groupBy: "DATE"))) ?? [])
                .filter { !hidden.contains($0.compositeKey) }
            results = applyDemoDecorator(rawResults)
        } else {
            let coreGroups = (try? engine.queryGroups(params: makeParams(groupBy: groupBy))) ?? []
            mappedGroups = mapCoreGroups(coreGroups)
            results = mappedGroups.flatMap(\.notifications)
        }
        self.popoverItems = results
        self.popoverGroups = mappedGroups

        // Build AccountPopoverSection list directly from Rust Core's `ACCOUNT` groups
        // (zero Swift re-grouping of notifications by `accountId`).
        let coreAccountSections: [RepoNotificationSection]
        if groupBy == "ACCOUNT" {
            coreAccountSections = mappedGroups
        } else if groupBy == "REPOSITORY" {
            let rawAccountGroups = (try? engine.queryGroups(params: makeParams(groupBy: "ACCOUNT"))) ?? []
            coreAccountSections = mapCoreGroups(rawAccountGroups)
        } else {
            coreAccountSections = []
        }

        var repoSectionsByAccount: [String: [RepoNotificationSection]] = [:]
        if groupBy == "REPOSITORY" {
            for section in mappedGroups {
                if let aid = section.accountId {
                    repoSectionsByAccount[aid, default: []].append(section)
                }
            }
        }

        var sections: [AccountPopoverSection] = []
        var includedAccountIds: Set<String> = []
        sections.reserveCapacity(snapshot.accounts.count)

        for acctGroup in coreAccountSections {
            guard let aid = acctGroup.accountId, let account = accountsById[aid] else { continue }
            includedAccountIds.insert(aid)
            sections.append(AccountPopoverSection(
                id: aid,
                account: account,
                error: bucketsByAccountId[aid]?.error,
                notifications: acctGroup.notifications,
                repoSections: repoSectionsByAccount[aid] ?? []
            ))
        }

        // Preserve error-only accounts (0 visible items) so auth/network error cards always surface.
        for account in snapshot.accounts where !includedAccountIds.contains(account.id) {
            guard let bucketErr = bucketsByAccountId[account.id]?.error else { continue }
            sections.append(AccountPopoverSection(
                id: account.id,
                account: account,
                error: bucketErr,
                notifications: [],
                repoSections: []
            ))
        }
        self.popoverAccountSections = sections

        let visibleNow = self.visiblePopoverItems
        if let exp = expandedPopoverNotificationKey,
           !visibleNow.contains(where: { $0.compositeKey == exp })
        {
            expandedPopoverNotificationKey = nil
        }
        if let sel = popoverSelectedKey,
           !visibleNow.contains(where: { $0.compositeKey == sel })
        {
            if preserveAdjacentSelection, let oldIdx = previousSelectedIndex, !visibleNow.isEmpty {
                popoverSelectedKey = visibleNow[min(oldIdx, visibleNow.count - 1)].compositeKey
            } else {
                popoverSelectedKey = nil
            }
        }
    }
}

extension AppStore {
    @inline(__always)
    func applyDemoDecorator(_ notifications: [FfiNotification]) -> [FfiNotification] {
        #if DEBUG || FORGECUE_DEMO_HARNESS
        if let decorate = screenshotDemoNotificationDecorator {
            return notifications.map(decorate)
        }
        #endif
        return notifications
    }

    func validateRestoredSidebarDestination() {
        switch sidebarSelection {
        case .account(let aid) where !snapshot.accounts.isEmpty && accountsById[aid] == nil:
            suppressRequery = true
            sidebarSelection = .inbox
            suppressRequery = false
        case .container(let aid, _) where !snapshot.accounts.isEmpty && accountsById[aid] == nil:
            suppressRequery = true
            sidebarSelection = .inbox
            suppressRequery = false
        default:
            break
        }
    }

    func rebuildSnapshotIndexes() {
        var acctMap: [String: FfiAccount] = [:]
        acctMap.reserveCapacity(snapshot.accounts.count)
        for acct in snapshot.accounts {
            acctMap[acct.id] = acct
        }
        accountsById = acctMap

        var bucketMap: [String: FfiAccountNotifications] = [:]
        bucketMap.reserveCapacity(snapshot.accountNotifications.count)
        for bucket in snapshot.accountNotifications {
            bucketMap[bucket.accountId] = bucket
        }
        bucketsByAccountId = bucketMap
        availableContainers = engine.containerSummaries()

        var failMap: [String: FfiActionFailure] = [:]
        failMap.reserveCapacity(snapshot.actionFailures.count)
        for fail in snapshot.actionFailures {
            failMap["\(fail.accountId):\(fail.notificationId)"] = fail
        }
        actionFailuresByKey = failMap

        var unreadMap: [String: Int] = [:]
        unreadMap.reserveCapacity(snapshot.perAccountUnread.count)
        for entry in snapshot.perAccountUnread {
            unreadMap[entry.key] = Int(entry.count)
        }
        perAccountUnreadById = unreadMap
    }

    func requeryAllSurfaces() {
        requeryVisibleNotifications()
        if isPopoverOpen {
            popoverNeedsRequery = false
            requeryPopoverNotifications()
        } else {
            popoverNeedsRequery = true
        }
    }

    func scheduleDebouncedMainSearch() {
        mainSearchDebounceTask?.cancel()
        if mainSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            requeryVisibleNotifications(preserveAdjacentSelection: false)
            return
        }
        mainSearchDebounceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(110))
            guard !Task.isCancelled, let self else { return }
            self.requeryVisibleNotifications(preserveAdjacentSelection: false)
            let count = self.visibleNotifications.count
            self.postAccessibilityAnnouncement(
                L10n.plural("inbox.subtitle_filtered", count: count, language: self.effectiveLanguage)
            )
        }
    }

    func scheduleDebouncedPopoverSearch() {
        popoverSearchDebounceTask?.cancel()
        guard isPopoverOpen else {
            popoverNeedsRequery = true
            return
        }
        if popoverSearchText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty {
            requeryPopoverNotifications(preserveAdjacentSelection: false)
            return
        }
        popoverSearchDebounceTask = Task { @MainActor [weak self] in
            try? await Task.sleep(for: .milliseconds(110))
            guard !Task.isCancelled, let self else { return }
            self.requeryPopoverNotifications(preserveAdjacentSelection: false)
            let count = self.visiblePopoverItems.count
            self.postAccessibilityAnnouncement(
                L10n.plural("inbox.subtitle_filtered", count: count, language: self.effectiveLanguage)
            )
        }
    }

    func restoreOrSelectInitialMainItem() {
        guard !visibleNotifications.isEmpty else {
            selectedNotificationKeys = []
            return
        }
        if let cached = lastSelectedByDestination[sidebarSelection],
           visibleNotifications.contains(where: { $0.compositeKey == cached })
        {
            selectedNotificationKeys = [cached]
        } else if let first = visibleNotifications.first {
            selectedNotificationKeys = [first.compositeKey]
        }
    }

    func pruneHiddenPopoverSelection() {
        let visibleKeys = Set(visiblePopoverItems.map(\.compositeKey))
        if let sel = popoverSelectedKey, !visibleKeys.contains(sel) {
            popoverSelectedKey = nil
        }
        if let exp = expandedPopoverNotificationKey, !visibleKeys.contains(exp) {
            expandedPopoverNotificationKey = nil
        }
    }
}

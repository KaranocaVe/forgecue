namespace ForgeCue.Core;

/// <summary>
/// Summary of incremental mutations performed by <see cref="InboxDiffEngine"/>.
/// </summary>
public readonly record struct InboxDiffStats(
    int GroupsAdded,
    int GroupsRemoved,
    int GroupsMoved,
    int GroupsUpdated,
    int ItemsAdded,
    int ItemsRemoved,
    int ItemsMoved,
    int ItemsUpdated)
{
    public bool HasStructuralChange =>
        GroupsAdded > 0 || GroupsRemoved > 0 || GroupsMoved > 0 ||
        ItemsAdded > 0 || ItemsRemoved > 0 || ItemsMoved > 0;
}

/// <summary>
/// Pure, XAML-free keyed incremental diff engine for grouped notification collections.
/// Reconciles persistent <see cref="IList{T}"/> / <c>ObservableCollection</c> instances in place
/// so WinUI 3 <c>ListView</c> virtualization, containers, and scroll offsets stay intact.
/// </summary>
public static class InboxDiffEngine
{
    /// <summary>
    /// Reconciles a flat keyed list in place with minimal removals, moves, insertions, and updates.
    /// </summary>
    public static (int Added, int Removed, int Moved, int Updated) ReconcileList<TExisting, TDesired, TKey>(
        IList<TExisting> target,
        IReadOnlyList<TDesired> desired,
        Func<TExisting, TKey> existingKeySelector,
        Func<TDesired, TKey> desiredKeySelector,
        Func<TDesired, TExisting> createItem,
        Func<TExisting, TDesired, bool> updateInPlace,
        IEqualityComparer<TKey>? comparer = null)
        where TKey : notnull
    {
        ArgumentNullException.ThrowIfNull(target);
        ArgumentNullException.ThrowIfNull(desired);
        ArgumentNullException.ThrowIfNull(existingKeySelector);
        ArgumentNullException.ThrowIfNull(desiredKeySelector);
        ArgumentNullException.ThrowIfNull(createItem);
        ArgumentNullException.ThrowIfNull(updateInPlace);

        IEqualityComparer<TKey> eq = comparer ?? EqualityComparer<TKey>.Default;

        // Deduplicate desired items by first occurrence while building the surviving key set.
        var desiredKeys = new HashSet<TKey>(desired.Count, eq);
        var uniqueDesired = new List<(TKey Key, TDesired Value)>(desired.Count);
        for (int i = 0; i < desired.Count; i++)
        {
            TDesired item = desired[i];
            TKey key = desiredKeySelector(item);
            if (desiredKeys.Add(key))
            {
                uniqueDesired.Add((key, item));
            }
        }

        int removed = 0;
        for (int i = target.Count - 1; i >= 0; i--)
        {
            TKey key = existingKeySelector(target[i]);
            if (!desiredKeys.Contains(key))
            {
                target.RemoveAt(i);
                removed++;
            }
        }

        var existingKeys = new HashSet<TKey>(target.Count, eq);
        for (int i = 0; i < target.Count; i++)
        {
            existingKeys.Add(existingKeySelector(target[i]));
        }

        int added = 0;
        int moved = 0;
        int updated = 0;

        for (int desiredIndex = 0; desiredIndex < uniqueDesired.Count; desiredIndex++)
        {
            (TKey key, TDesired desiredItem) = uniqueDesired[desiredIndex];

            if (desiredIndex < target.Count && eq.Equals(existingKeySelector(target[desiredIndex]), key))
            {
                if (updateInPlace(target[desiredIndex], desiredItem))
                {
                    updated++;
                }
                continue;
            }

            if (existingKeys.Contains(key))
            {
                int foundIndex = -1;
                for (int j = desiredIndex + 1; j < target.Count; j++)
                {
                    if (eq.Equals(existingKeySelector(target[j]), key))
                    {
                        foundIndex = j;
                        break;
                    }
                }

                if (foundIndex >= 0)
                {
                    TExisting existing = target[foundIndex];
                    target.RemoveAt(foundIndex);
                    target.Insert(desiredIndex, existing);
                    moved++;
                    if (updateInPlace(existing, desiredItem))
                    {
                        updated++;
                    }
                    continue;
                }
            }

            TExisting created = createItem(desiredItem);
            target.Insert(desiredIndex, created);
            existingKeys.Add(key);
            added++;
        }

        return (added, removed, moved, updated);
    }

    /// <summary>
    /// Reconciles a grouped collection in place, preserving existing group instances when group keys
    /// match and applying minimal inner-list diffs to each surviving group.
    /// </summary>
    public static InboxDiffStats ReconcileGroups<TGroup, TItem, TDesiredGroup, TDesiredItem>(
        IList<TGroup> targetGroups,
        IReadOnlyList<TDesiredGroup> desiredGroups,
        Func<TGroup, string> existingGroupKey,
        Func<TDesiredGroup, string> desiredGroupKey,
        Func<TGroup, IList<TItem>> groupItemsSelector,
        Func<TDesiredGroup, IReadOnlyList<TDesiredItem>> desiredGroupItemsSelector,
        Func<TDesiredGroup, TGroup> createPopulatedGroup,
        Func<TGroup, TDesiredGroup, bool> updateGroupHeader,
        Func<TItem, string> existingItemKey,
        Func<TDesiredItem, string> desiredItemKey,
        Func<TDesiredItem, TItem> createItem,
        Func<TItem, TDesiredItem, bool> updateItemInPlace)
    {
        ArgumentNullException.ThrowIfNull(targetGroups);
        ArgumentNullException.ThrowIfNull(desiredGroups);

        var desiredGroupKeys = new HashSet<string>(desiredGroups.Count, StringComparer.Ordinal);
        var uniqueDesiredGroups = new List<(string Key, TDesiredGroup Group)>(desiredGroups.Count);
        for (int i = 0; i < desiredGroups.Count; i++)
        {
            TDesiredGroup dg = desiredGroups[i];
            string key = desiredGroupKey(dg);
            if (desiredGroupKeys.Add(key))
            {
                uniqueDesiredGroups.Add((key, dg));
            }
        }

        int groupsRemoved = 0;
        int itemsRemoved = 0;
        for (int i = targetGroups.Count - 1; i >= 0; i--)
        {
            string key = existingGroupKey(targetGroups[i]);
            if (!desiredGroupKeys.Contains(key))
            {
                itemsRemoved += groupItemsSelector(targetGroups[i]).Count;
                targetGroups.RemoveAt(i);
                groupsRemoved++;
            }
        }

        var existingKeys = new HashSet<string>(targetGroups.Count, StringComparer.Ordinal);
        for (int i = 0; i < targetGroups.Count; i++)
        {
            existingKeys.Add(existingGroupKey(targetGroups[i]));
        }

        int groupsAdded = 0;
        int groupsMoved = 0;
        int groupsUpdated = 0;
        int itemsAdded = 0;
        int itemsMoved = 0;
        int itemsUpdated = 0;

        for (int groupIndex = 0; groupIndex < uniqueDesiredGroups.Count; groupIndex++)
        {
            (string key, TDesiredGroup desiredGroup) = uniqueDesiredGroups[groupIndex];
            IReadOnlyList<TDesiredItem> desiredItems = desiredGroupItemsSelector(desiredGroup);

            if (groupIndex < targetGroups.Count &&
                string.Equals(existingGroupKey(targetGroups[groupIndex]), key, StringComparison.Ordinal))
            {
                TGroup existing = targetGroups[groupIndex];
                if (updateGroupHeader(existing, desiredGroup))
                {
                    groupsUpdated++;
                }

                (int ia, int ir, int im, int iu) = ReconcileList(
                    groupItemsSelector(existing),
                    desiredItems,
                    existingItemKey,
                    desiredItemKey,
                    createItem,
                    updateItemInPlace,
                    StringComparer.Ordinal);
                itemsAdded += ia;
                itemsRemoved += ir;
                itemsMoved += im;
                itemsUpdated += iu;
                continue;
            }

            if (existingKeys.Contains(key))
            {
                int foundIndex = -1;
                for (int j = groupIndex + 1; j < targetGroups.Count; j++)
                {
                    if (string.Equals(existingGroupKey(targetGroups[j]), key, StringComparison.Ordinal))
                    {
                        foundIndex = j;
                        break;
                    }
                }

                if (foundIndex >= 0)
                {
                    TGroup existing = targetGroups[foundIndex];
                    targetGroups.RemoveAt(foundIndex);
                    targetGroups.Insert(groupIndex, existing);
                    groupsMoved++;

                    if (updateGroupHeader(existing, desiredGroup))
                    {
                        groupsUpdated++;
                    }

                    (int ia, int ir, int im, int iu) = ReconcileList(
                        groupItemsSelector(existing),
                        desiredItems,
                        existingItemKey,
                        desiredItemKey,
                        createItem,
                        updateItemInPlace,
                        StringComparer.Ordinal);
                    itemsAdded += ia;
                    itemsRemoved += ir;
                    itemsMoved += im;
                    itemsUpdated += iu;
                    continue;
                }
            }

            TGroup newGroup = createPopulatedGroup(desiredGroup);
            targetGroups.Insert(groupIndex, newGroup);
            existingKeys.Add(key);
            groupsAdded++;
            itemsAdded += desiredItems.Count;
        }

        return new InboxDiffStats(
            groupsAdded,
            groupsRemoved,
            groupsMoved,
            groupsUpdated,
            itemsAdded,
            itemsRemoved,
            itemsMoved,
            itemsUpdated);
    }
}

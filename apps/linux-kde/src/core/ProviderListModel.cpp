#include "ProviderListModel.h"

#include <QJsonObject>
#include <QSet>

namespace forgecue {

ProviderListModel::ProviderListModel(QObject *parent)
    : QAbstractListModel(parent) {}

int ProviderListModel::rowCount(const QModelIndex &parent) const {
    if (parent.isValid()) {
        return 0;
    }
    return static_cast<int>(m_filtered.size());
}

int ProviderListModel::totalCount() const {
    return static_cast<int>(m_allProviders.size());
}

QVariant ProviderListModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= static_cast<int>(m_filtered.size())) {
        return {};
    }
    const auto &row = m_filtered[static_cast<std::size_t>(index.row())];
    const auto names = roleNames();
    const auto it = names.constFind(role);
    if (it == names.constEnd()) {
        return {};
    }
    return row.value(QString::fromUtf8(it.value()));
}

QHash<int, QByteArray> ProviderListModel::roleNames() const {
    static const QHash<int, QByteArray> kRoles = {
        {IdRole, "id"},
        {DisplayNameRole, "displayName"},
        {CategoryRole, "category"},
        {CategoryDisplayNameRole, "categoryDisplayName"},
        {ReadStateOwnershipRole, "readStateOwnership"},
        {CredentialRequirementRole, "credentialRequirement"},
        {DefaultHostnameRole, "defaultHostname"},
        {HostnamePlaceholderRole, "hostnamePlaceholder"},
        {HostnameEditableRole, "hostnameEditable"},
        {SupportsDeviceFlowRole, "supportsDeviceFlow"},
        {SupportsCliAuthRole, "supportsCliAuth"},
        {SupportsMarkAsDoneRole, "supportsMarkAsDone"},
        {DoneSemanticsRole, "doneSemantics"},
        {IsDestructiveDoneRole, "isDestructiveDone"},
        {IsSafeForAutoDoneRole, "isSafeForAutoDone"},
        {SupportsRemoteResolveRole, "supportsRemoteResolve"},
        {SupportsUnsubscribeRole, "supportsUnsubscribe"},
        {IdentifierPrefixRole, "identifierPrefix"},
    };
    return kRoles;
}

void ProviderListModel::setCategoryFilter(const QString &category) {
    if (m_categoryFilter == category) {
        return;
    }
    m_categoryFilter = category;
    rebuildFiltered();
    Q_EMIT filterChanged();
}

void ProviderListModel::setSearchFilter(const QString &search) {
    if (m_searchFilter == search) {
        return;
    }
    m_searchFilter = search;
    rebuildFiltered();
    Q_EMIT filterChanged();
}

void ProviderListModel::setProviders(const QJsonArray &providersJson) {
    m_allProviders.clear();
    m_categories.clear();
    QSet<QString> seenCategories;

    for (const auto &val : providersJson) {
        if (!val.isObject()) {
            continue;
        }
        const auto obj = val.toObject();
        QVariantMap row;
        const QString cat = obj.value(QStringLiteral("category")).toString();
        const QString catDisplay = obj.value(QStringLiteral("categoryDisplayName")).toString();

        row.insert(QStringLiteral("id"), obj.value(QStringLiteral("id")).toString());
        row.insert(QStringLiteral("displayName"), obj.value(QStringLiteral("displayName")).toString());
        row.insert(QStringLiteral("category"), cat);
        row.insert(QStringLiteral("categoryDisplayName"), catDisplay);
        row.insert(QStringLiteral("readStateOwnership"), obj.value(QStringLiteral("readStateOwnership")).toString());
        row.insert(QStringLiteral("credentialRequirement"), obj.value(QStringLiteral("credentialRequirement")).toString());
        row.insert(QStringLiteral("defaultHostname"), obj.value(QStringLiteral("defaultHostname")).toString());
        row.insert(QStringLiteral("hostnamePlaceholder"), obj.value(QStringLiteral("hostnamePlaceholder")).toString());
        row.insert(QStringLiteral("hostnameEditable"), obj.value(QStringLiteral("hostnameEditable")).toBool(true));
        row.insert(QStringLiteral("supportsDeviceFlow"), obj.value(QStringLiteral("supportsDeviceFlow")).toBool(false));
        row.insert(QStringLiteral("supportsCliAuth"), obj.value(QStringLiteral("supportsCliAuth")).toBool(false));
        row.insert(QStringLiteral("supportsMarkAsDone"), obj.value(QStringLiteral("supportsMarkAsDone")).toBool(false));
        row.insert(QStringLiteral("doneSemantics"), obj.value(QStringLiteral("doneSemantics")).toString());
        row.insert(QStringLiteral("isDestructiveDone"), obj.value(QStringLiteral("isDestructiveDone")).toBool(false));
        row.insert(QStringLiteral("isSafeForAutoDone"), obj.value(QStringLiteral("isSafeForAutoDone")).toBool(false));
        row.insert(QStringLiteral("supportsRemoteResolve"), obj.value(QStringLiteral("supportsRemoteResolve")).toBool(false));
        row.insert(QStringLiteral("supportsUnsubscribe"), obj.value(QStringLiteral("supportsUnsubscribe")).toBool(false));
        row.insert(QStringLiteral("identifierPrefix"), obj.value(QStringLiteral("identifierPrefix")).toString());

        m_allProviders.push_back(std::move(row));

        if (!cat.isEmpty() && !seenCategories.contains(cat)) {
            seenCategories.insert(cat);
            QVariantMap c;
            c.insert(QStringLiteral("id"), cat);
            c.insert(QStringLiteral("label"), catDisplay);
            m_categories.append(c);
        }
    }

    rebuildFiltered();
    Q_EMIT categoriesChanged();
}

void ProviderListModel::rebuildFiltered() {
    const QString needle = m_searchFilter.trimmed().toLower();
    std::vector<QVariantMap> next;
    next.reserve(m_allProviders.size());

    for (const auto &row : m_allProviders) {
        if (!m_categoryFilter.isEmpty() && row.value(QStringLiteral("category")).toString() != m_categoryFilter) {
            continue;
        }
        if (!needle.isEmpty()) {
            const QString id = row.value(QStringLiteral("id")).toString().toLower();
            const QString name = row.value(QStringLiteral("displayName")).toString().toLower();
            const QString cat = row.value(QStringLiteral("categoryDisplayName")).toString().toLower();
            if (!id.contains(needle) && !name.contains(needle) && !cat.contains(needle)) {
                continue;
            }
        }
        next.push_back(row);
    }

    beginResetModel();
    m_filtered = std::move(next);
    endResetModel();
    Q_EMIT countChanged();
}

QVariantMap ProviderListModel::get(int index) const {
    if (index < 0 || index >= static_cast<int>(m_filtered.size())) {
        return {};
    }
    return m_filtered[static_cast<std::size_t>(index)];
}

QVariantMap ProviderListModel::findById(const QString &id) const {
    for (const auto &row : m_allProviders) {
        if (row.value(QStringLiteral("id")).toString() == id) {
            return row;
        }
    }
    return {};
}

} // namespace forgecue

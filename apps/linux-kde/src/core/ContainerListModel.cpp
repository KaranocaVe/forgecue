#include "ContainerListModel.h"

#include <QJsonObject>

namespace forgecue {

ContainerListModel::ContainerListModel(QObject *parent)
    : QAbstractListModel(parent) {}

int ContainerListModel::rowCount(const QModelIndex &parent) const {
    if (parent.isValid()) {
        return 0;
    }
    return static_cast<int>(m_containers.size());
}

QVariant ContainerListModel::data(const QModelIndex &index, int role) const {
    if (!index.isValid() || index.row() < 0 || index.row() >= static_cast<int>(m_containers.size())) {
        return {};
    }
    const auto &row = m_containers[static_cast<std::size_t>(index.row())];
    const auto names = roleNames();
    const auto it = names.constFind(role);
    if (it == names.constEnd()) {
        return {};
    }
    return row.value(QString::fromUtf8(it.value()));
}

QHash<int, QByteArray> ContainerListModel::roleNames() const {
    static const QHash<int, QByteArray> kRoles = {
        {AccountIdRole, "accountId"},
        {ForgeRole, "forge"},
        {ContainerKindRole, "containerKind"},
        {FullNameRole, "fullName"},
        {DisplayNameRole, "displayName"},
        {HtmlUrlRole, "htmlUrl"},
        {TotalCountRole, "totalCount"},
        {UnreadCountRole, "unreadCount"},
    };
    return kRoles;
}

void ContainerListModel::replaceFromArray(const QJsonArray &containersJson) {
    std::vector<QVariantMap> next;
    next.reserve(static_cast<std::size_t>(containersJson.size()));
    for (const auto &val : containersJson) {
        if (!val.isObject()) {
            continue;
        }
        const auto obj = val.toObject();
        QVariantMap row;
        row.insert(QStringLiteral("accountId"), obj.value(QStringLiteral("accountId")).toString());
        row.insert(QStringLiteral("forge"), obj.value(QStringLiteral("forge")).toString());
        row.insert(QStringLiteral("containerKind"), obj.value(QStringLiteral("containerKind")).toString());
        row.insert(QStringLiteral("fullName"), obj.value(QStringLiteral("fullName")).toString());
        row.insert(QStringLiteral("displayName"), obj.value(QStringLiteral("displayName")).toString());
        row.insert(QStringLiteral("htmlUrl"), obj.value(QStringLiteral("htmlUrl")).toString());
        row.insert(QStringLiteral("totalCount"), obj.value(QStringLiteral("totalCount")).toInt(0));
        row.insert(QStringLiteral("unreadCount"), obj.value(QStringLiteral("unreadCount")).toInt(0));
        next.push_back(std::move(row));
    }

    beginResetModel();
    m_containers = std::move(next);
    endResetModel();
    Q_EMIT countChanged();
}

QVariantMap ContainerListModel::get(int index) const {
    if (index < 0 || index >= static_cast<int>(m_containers.size())) {
        return {};
    }
    return m_containers[static_cast<std::size_t>(index)];
}

} // namespace forgecue

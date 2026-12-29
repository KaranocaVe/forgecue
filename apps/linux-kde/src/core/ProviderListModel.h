#pragma once

#include <QAbstractListModel>
#include <QJsonArray>
#include <QString>
#include <QVariantList>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class ProviderListModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)
    Q_PROPERTY(int totalCount READ totalCount NOTIFY countChanged)
    Q_PROPERTY(QString categoryFilter READ categoryFilter WRITE setCategoryFilter NOTIFY filterChanged)
    Q_PROPERTY(QString searchFilter READ searchFilter WRITE setSearchFilter NOTIFY filterChanged)
    Q_PROPERTY(QVariantList categories READ categories NOTIFY categoriesChanged)

public:
    enum Roles {
        IdRole = Qt::UserRole + 1,
        DisplayNameRole,
        CategoryRole,
        CategoryDisplayNameRole,
        ReadStateOwnershipRole,
        CredentialRequirementRole,
        DefaultHostnameRole,
        HostnamePlaceholderRole,
        HostnameEditableRole,
        SupportsDeviceFlowRole,
        SupportsCliAuthRole,
        SupportsMarkAsDoneRole,
        DoneSemanticsRole,
        IsDestructiveDoneRole,
        IsSafeForAutoDoneRole,
        SupportsRemoteResolveRole,
        SupportsUnsubscribeRole,
        IdentifierPrefixRole,
    };
    Q_ENUM(Roles)

    explicit ProviderListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    int totalCount() const;
    QString categoryFilter() const { return m_categoryFilter; }
    void setCategoryFilter(const QString &category);

    QString searchFilter() const { return m_searchFilter; }
    void setSearchFilter(const QString &search);

    QVariantList categories() const { return m_categories; }

    void setProviders(const QJsonArray &providersJson);

    Q_INVOKABLE QVariantMap get(int index) const;
    Q_INVOKABLE QVariantMap findById(const QString &id) const;

Q_SIGNALS:
    void countChanged();
    void filterChanged();
    void categoriesChanged();

private:
    void rebuildFiltered();

    std::vector<QVariantMap> m_allProviders;
    std::vector<QVariantMap> m_filtered;
    QVariantList m_categories;
    QString m_categoryFilter;
    QString m_searchFilter;
};

} // namespace forgecue

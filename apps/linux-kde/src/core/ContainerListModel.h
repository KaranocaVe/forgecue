#pragma once

#include <QAbstractListModel>
#include <QJsonArray>
#include <QString>
#include <QVariantMap>

#include <vector>

namespace forgecue {

class ContainerListModel : public QAbstractListModel {
    Q_OBJECT
    Q_PROPERTY(int count READ rowCount NOTIFY countChanged)

public:
    enum Roles {
        AccountIdRole = Qt::UserRole + 1,
        ForgeRole,
        ContainerKindRole,
        FullNameRole,
        DisplayNameRole,
        HtmlUrlRole,
        TotalCountRole,
        UnreadCountRole,
    };
    Q_ENUM(Roles)

    explicit ContainerListModel(QObject *parent = nullptr);

    int rowCount(const QModelIndex &parent = QModelIndex()) const override;
    QVariant data(const QModelIndex &index, int role = Qt::DisplayRole) const override;
    QHash<int, QByteArray> roleNames() const override;

    void replaceFromArray(const QJsonArray &containersJson);
    Q_INVOKABLE QVariantMap get(int index) const;

Q_SIGNALS:
    void countChanged();

private:
    std::vector<QVariantMap> m_containers;
};

} // namespace forgecue

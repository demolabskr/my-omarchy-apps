#pragma once

#include "core.hpp"
#include <QNetworkAccessManager>
#include <QObject>
#include <QVariantList>
#include <array>

class MarketFeed final : public QObject {
    Q_OBJECT
public:
    explicit MarketFeed(bool offline, QObject *parent = nullptr);
    void refresh(bool charts = false);
    QString price(bool won) const;
    QString priceSource(bool won) const;
    QString chartSource(bool won) const;
    QVariantList chart(bool won) const;
    bool loading() const;

signals:
    void changed();

private:
    void request(int feed, bool fallback = false);
    QNetworkAccessManager m_network;
    interval::Market m_market;
    std::array<bool, 4> m_pending{};
    bool m_offline;
};

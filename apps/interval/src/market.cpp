#include "market.h"
#include <QDateTime>
#include <QLocale>
#include <QPointF>
#include <QNetworkReply>
#include <QNetworkRequest>

using namespace interval;

MarketFeed::MarketFeed(bool offline, QObject *parent) : QObject(parent), m_offline(offline) {}

bool MarketFeed::loading() const {
    return std::any_of(m_pending.begin(), m_pending.end(), [](bool pending) { return pending; });
}

void MarketFeed::refresh(bool charts) {
    if (m_offline) return;
    const auto now = QDateTime::currentMSecsSinceEpoch();
    for (int i = 0; i < 4; ++i) {
        if (m_pending[i]) continue;
        const auto &series = i % 2 ? m_market.wonChart : m_market.dollarChart;
        if (i >= 2 && !charts && now - series.fetchedAt < 600000) continue;
        m_pending[i] = true;
        request(i);
    }
    emit changed();
}

void MarketFeed::request(int feed, bool fallback) {
    const bool won = feed % 2;
    const bool historical = feed >= 2;
    const auto provider = won ? (fallback ? Provider::Upbit : Provider::Bithumb)
                              : (fallback ? Provider::Okx : Provider::Binance);
    const auto path = historical ? chartPath(provider) : quotePath(provider);
    QNetworkRequest request(QUrl(QStringLiteral("https://") + QString::fromStdWString(host(provider) + path)));
    request.setTransferTimeout(6500);
    request.setAttribute(QNetworkRequest::RedirectPolicyAttribute, QNetworkRequest::ManualRedirectPolicy);
    request.setRawHeader("Accept", "application/json");
    auto *reply = m_network.get(request);
    connect(reply, &QNetworkReply::downloadProgress, reply, [reply](qint64 size, qint64) {
        if (size > 2 * 1024 * 1024) reply->abort();
    });
    connect(reply, &QNetworkReply::finished, this, [this, reply, fallback, feed, won, historical, provider] {
        const auto body = reply->readAll();
        const bool valid = reply->error() == QNetworkReply::NoError
            && reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt() == 200
            && body.size() <= 2 * 1024 * 1024;
        reply->deleteLater();
        auto &quote = won ? m_market.won : m_market.dollar;
        auto &series = won ? m_market.wonChart : m_market.dollarChart;
        bool success = false;
        if (valid) {
            try {
                const auto now = QDateTime::currentMSecsSinceEpoch();
                if (historical) series = parseSeries(provider, body.toStdString(), now);
                else quote = parseQuote(provider, body.toStdString(), now);
                success = true;
            } catch (const std::exception &) {
                // Invalid data is handled like a transport error.
            }
        }
        if (!success && !fallback) {
            this->request(feed, true);
            return;
        }
        if (!success) {
            if (historical) series.fresh = false;
            else quote.fresh = false;
        }
        m_pending[feed] = false;
        emit changed();
    });
}

QString MarketFeed::price(bool won) const {
    const auto value = (won ? m_market.won : m_market.dollar).price;
    return value > 0 ? QLocale().toString(value, 'f', won ? 0 : 2) : QStringLiteral("—");
}

QString MarketFeed::priceSource(bool won) const {
    const auto &quote = won ? m_market.won : m_market.dollar;
    if (quote.price <= 0) return m_pending[won ? 1 : 0] ? tr("Connecting…")
                              : (m_offline ? tr("Offline mode") : tr("Price unavailable"));
    return QString::fromStdWString(quote.source)
        + (quote.fresh ? QString() : tr(" · last received"));
}

QString MarketFeed::chartSource(bool won) const {
    const auto &series = won ? m_market.wonChart : m_market.dollarChart;
    if (series.points.size() < 2) return m_pending[won ? 3 : 2] ? tr("Loading chart…")
                                    : (m_offline ? tr("Offline mode") : tr("Chart unavailable"));
    const auto change = series.change();
    return QString::fromStdWString(series.source) + QStringLiteral(" · ")
        + (change >= 0 ? QStringLiteral("+") : QString()) + QLocale().toString(change, 'f', 2)
        + QStringLiteral("%") + (series.fresh ? QString() : tr(" · last received"));
}

QVariantList MarketFeed::chart(bool won) const {
    const auto &points = (won ? m_market.wonChart : m_market.dollarChart).points;
    if (points.size() < 2) return {};
    const auto bounds = std::minmax_element(points.begin(), points.end(),
        [](const Point &a, const Point &b) { return a.price < b.price; });
    const double low = bounds.first->price;
    const double range = std::max(bounds.second->price - low, 0.01);
    const double timeSpan = static_cast<double>(points.back().time - points.front().time);
    QVariantList result;
    result.reserve(points.size());
    for (const auto &point : points) {
        result.push_back(QPointF((point.time - points.front().time) / timeSpan, (point.price - low) / range));
    }
    return result;
}

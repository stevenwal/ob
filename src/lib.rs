use std::collections::{BTreeMap, VecDeque};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Side {
    Buy,
    Sell,
}

#[derive(Debug, Clone)]
pub struct Order {
    id: u64,
    price: u64,
    quantity: u64,
}

#[derive(Debug, Clone)]
pub struct Trade {
    pub price: u64,
    pub quantity: u64,
    pub taker_id: u64,
    pub maker_id: u64,
}

#[derive(Debug, Clone)]
struct Level {
    orders: VecDeque<Order>, // Orders at this price level, ordered by time (oldest first)
    total_quantity: u64,
}

impl Level {
    fn new() -> Self {
        Self {
            orders: VecDeque::new(),
            total_quantity: 0,
        }
    }
}

pub struct OrderBook {
    // Bids: BTreeMap for price-ordered access (highest price first)
    // Since BTreeMap is sorted in ascending order, we use negative prices for buy side to get highest price first
    bids: BTreeMap<i64, Level>,

    // Asks: BTreeMap for price-ordered access (lowest price first)
    asks: BTreeMap<i64, Level>,
}

impl OrderBook {
    pub fn new() -> Self {
        Self {
            bids: BTreeMap::new(),
            asks: BTreeMap::new(),
        }
    }

    pub fn place_order(&mut self, side: Side, price: u64, quantity: u64, id: u64) -> Vec<Trade> {
        let mut trades = Vec::new();
        let mut remaining_quantity = quantity;

        let mut incoming_order = Order {
            id,
            price,
            quantity,
        };

        let (store_side, match_side, store_price, match_price) = match side {
            Side::Buy => (
                &mut self.bids,
                &mut self.asks,
                -(price as i64), // Store price is negative for buy orders
                price as i64,    // Match price is positive for buy orders
            ),
            Side::Sell => (
                &mut self.asks,
                &mut self.bids,
                price as i64,    // Store price is positive for sell orders
                -(price as i64), // Match price is negative for sell orders
            ),
        };

        // Try to match the order with the opposite side
        while remaining_quantity > 0 && !match_side.is_empty() {
            let level: &mut Level;
            if let Some(mut entry) = match_side.first_entry() {
                let level_price = *entry.key();

                // Buy orders comparison in in positive => If resting ask has higher price than the incoming buy order, no match
                // Sell orders comparison in in negative => If resting bid has lower price (less negative) than the incoming sell order, no match
                if level_price > match_price {
                    break;
                }

                level = entry.get_mut();

                while remaining_quantity > 0 {
                    // Pop the top order from the level
                    let Some(mut top) = level.orders.pop_front() else {
                        break;
                    };

                    let fill = remaining_quantity.min(top.quantity);
                    top.quantity -= fill;
                    remaining_quantity -= fill;

                    trades.push(Trade {
                        price: top.price,
                        quantity: fill,
                        maker_id: top.id,
                        taker_id: incoming_order.id,
                    });

                    level.total_quantity -= fill;

                    // If the maker order is not fully filled, put it back at the front of the level
                    if top.quantity > 0 {
                        level.orders.push_front(top);
                        break;
                    }
                }

                // Remove the level if it's empty
                if level.orders.is_empty() {
                    match_side.remove(&level_price);
                }
            }
        }

        // If the order is not fully filled, add it to the book
        if remaining_quantity > 0 {
            incoming_order.quantity = remaining_quantity;

            store_side
                .entry(store_price)
                .or_insert_with(Level::new)
                .orders
                .push_back(incoming_order.clone());

            store_side.get_mut(&store_price).unwrap().total_quantity += remaining_quantity;
        }

        trades
    }

    // Aka best buy price
    pub fn best_bid(&self) -> Option<(u64, u64)> {
        self.bids
            .first_key_value()
            .map(|(price, level)| (-*price as u64, level.total_quantity))
    }

    // Aka best sell price
    pub fn best_ask(&self) -> Option<(u64, u64)> {
        self.asks
            .first_key_value()
            .map(|(price, level)| (*price as u64, level.total_quantity))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_basic_order_placement() {
        let mut book = OrderBook::new();

        // Place a buy order
        let trades = book.place_order(Side::Buy, 100, 10, 1);
        assert_eq!(trades.len(), 0);

        // Check best buy
        assert_eq!(book.best_bid(), Some((100, 10)));
        assert_eq!(book.best_ask(), None);
    }

    #[test]
    fn test_matching_orders() {
        let mut book = OrderBook::new();

        // Place a buy order
        book.place_order(Side::Buy, 100, 10, 1);

        // Place a matching sell order
        let trades = book.place_order(Side::Sell, 100, 5, 2);

        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].price, 100);
        assert_eq!(trades[0].quantity, 5);
        assert_eq!(trades[0].maker_id, 1);
        assert_eq!(trades[0].taker_id, 2);

        // Check remaining buy order
        assert_eq!(book.best_bid(), Some((100, 5)));
        assert_eq!(book.best_ask(), None);
    }

    #[test]
    fn test_price_time_priority() {
        let mut book = OrderBook::new();

        // Place multiple buy orders at same price
        book.place_order(Side::Buy, 100, 5, 1);
        book.place_order(Side::Buy, 100, 3, 2);

        // Place sell order that should match oldest first
        let trades = book.place_order(Side::Sell, 100, 6, 3);

        assert_eq!(trades.len(), 2);
        assert_eq!(trades[0].maker_id, 1); // First order (oldest)
        assert_eq!(trades[0].quantity, 5);
        assert_eq!(trades[1].maker_id, 2); // Second order
        assert_eq!(trades[1].quantity, 1);
    }

    #[test]
    fn test_best_price_selection() {
        let mut book = OrderBook::new();

        // Place buy orders at different prices
        book.place_order(Side::Buy, 90, 10, 1);
        book.place_order(Side::Buy, 100, 5, 2);
        book.place_order(Side::Buy, 95, 8, 3);

        // Best buy should be highest price
        assert_eq!(book.best_bid(), Some((100, 5)));

        // Place sell orders at different prices
        book.place_order(Side::Sell, 110, 10, 4);
        book.place_order(Side::Sell, 105, 5, 5);
        book.place_order(Side::Sell, 115, 8, 6);

        // Best sell should be lowest price
        assert_eq!(book.best_ask(), Some((105, 5)));
    }

    #[test]
    fn test_partial_fill() {
        // Test that orders can be partially filled and remaining quantity stays in book
        let mut book = OrderBook::new();
        book.place_order(Side::Buy, 100, 10, 1);
        let trades = book.place_order(Side::Sell, 100, 3, 2);

        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].quantity, 3);
        assert_eq!(book.best_bid(), Some((100, 7))); // 10 - 3 = 7 remaining
    }

    #[test]
    fn test_no_match() {
        // Test that orders don't match when prices don't cross
        let mut book = OrderBook::new();
        book.place_order(Side::Buy, 100, 10, 1);
        let trades = book.place_order(Side::Sell, 110, 5, 2);

        assert_eq!(trades.len(), 0); // No trades should occur
        assert_eq!(book.best_ask(), Some((110, 5))); // Sell order stays in book
    }

    #[test]
    fn test_crossing_orders() {
        // Test that buy order at higher price matches sell order at lower price
        let mut book = OrderBook::new();
        book.place_order(Side::Sell, 100, 10, 1);
        let trades = book.place_order(Side::Buy, 105, 5, 2);

        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].price, 100); // Should match at maker's price (sell order)
        assert_eq!(book.best_ask(), Some((100, 5))); // 10 - 5 = 5 remaining
    }

    #[test]
    fn test_multiple_levels_buy() {
        // Test matching across multiple price levels in correct priority order
        let mut book = OrderBook::new();

        book.place_order(Side::Sell, 110, 5, 1);
        book.place_order(Side::Sell, 105, 3, 2);

        assert_eq!(book.best_ask(), Some((105, 3)));

        let trades = book.place_order(Side::Buy, 110, 6, 3);

        assert_eq!(trades.len(), 2);
        assert_eq!(trades[0].price, 105); // Best ask first (price priority)
        assert_eq!(trades[1].price, 110); // Then next level
    }

    #[test]
    fn test_multiple_levels_sell() {
        // Test matching across multiple price levels in correct priority order
        let mut book = OrderBook::new();
        book.place_order(Side::Buy, 110, 5, 1);
        book.place_order(Side::Buy, 105, 3, 2);
        let trades = book.place_order(Side::Sell, 105, 6, 3);

        assert_eq!(trades.len(), 2);
        assert_eq!(trades[0].price, 110); // Best bid first (price priority)
        assert_eq!(trades[1].price, 105); // Then next level
    }
}

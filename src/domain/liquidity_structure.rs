use serde::Serialize;

use crate::domain::technical_analysis::Candle;

/// Full price-action structure derived from confirmed OHLCV pivots.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiquidityStructure {
    pub methodology: String,
    pub atr: Option<f64>,
    pub swing_structure: SwingStructure,
    pub liquidity_pools: Vec<LiquidityPool>,
    pub equal_highs: Vec<EqualLevel>,
    pub equal_lows: Vec<EqualLevel>,
    pub supply_demand_zones: Vec<SupplyDemandZone>,
    pub support_zones: Vec<PriceZone>,
    pub resistance_zones: Vec<PriceZone>,
}

/// Confirmed swing points and their structural classification.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwingStructure {
    pub confirmation_bars: usize,
    pub points: Vec<SwingPoint>,
    pub sequence: Vec<String>,
    pub trend: String,
    pub bos: Option<StructureEvent>,
    pub choch: Option<StructureEvent>,
}

/// One confirmed pivot.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SwingPoint {
    pub timestamp: String,
    pub index: usize,
    pub kind: String,
    pub price: f64,
    pub classification: Option<String>,
}

/// A confirmed break of a previously established swing level.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StructureEvent {
    pub direction: String,
    pub level: f64,
    pub timestamp: String,
    pub confirmation: String,
}

/// Buy-side or sell-side resting liquidity near a confirmed swing.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LiquidityPool {
    pub side: String,
    pub price: f64,
    pub zone: PriceBounds,
    pub timestamp: String,
    pub swept: bool,
    pub sweep_timestamp: Option<String>,
}

/// Cluster of equal highs or lows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EqualLevel {
    pub price: f64,
    pub zone: PriceBounds,
    pub touches: usize,
    pub timestamps: Vec<String>,
    pub tolerance: f64,
}

/// Supply or demand area identified before a displacement move.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SupplyDemandZone {
    pub kind: String,
    pub zone: PriceBounds,
    pub origin_timestamp: String,
    pub displacement_at: String,
    pub displacement_atr: f64,
    pub status: String,
    pub touches: usize,
}

/// A support or resistance band.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PriceZone {
    pub zone: PriceBounds,
    pub midpoint: f64,
    pub touches: usize,
    pub strength: f64,
    pub last_touch: Option<String>,
}

/// Inclusive lower and upper price bounds.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct PriceBounds {
    pub low: f64,
    pub high: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum PivotKind {
    High,
    Low,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Pivot {
    index: usize,
    price: f64,
    kind: PivotKind,
}

/// Analyzes liquidity and market structure without using unconfirmed future pivots.
pub fn analyze_liquidity_structure(candles: &[Candle], lookback: usize) -> LiquidityStructure {
    let lookback = lookback.max(1);
    let atr = average_true_range(candles, 14);
    let tolerance = atr
        .map(|value| value * 0.2)
        .unwrap_or_else(|| candles.last().map_or(0.0, |c| c.close.abs() * 0.001));
    let pivots = confirmed_pivots(candles, lookback);
    let latest_price = candles.last().map_or(0.0, |c| c.close);

    let swing_structure = build_swing_structure(candles, &pivots, lookback);
    let liquidity_pools = build_liquidity_pools(candles, &pivots, tolerance);
    let equal_highs = build_equal_levels(candles, &pivots, PivotKind::High, tolerance);
    let equal_lows = build_equal_levels(candles, &pivots, PivotKind::Low, tolerance);
    let supply_demand_zones = build_supply_demand_zones(candles, atr);
    let (support_zones, resistance_zones) =
        build_support_resistance(candles, &pivots, tolerance, latest_price);

    LiquidityStructure {
        methodology: "Confirmed pivots use symmetric left/right lookback; equal levels use 0.2 ATR tolerance; displacement zones require a subsequent move of at least 1.5 ATR.".to_string(),
        atr,
        swing_structure,
        liquidity_pools,
        equal_highs,
        equal_lows,
        supply_demand_zones,
        support_zones,
        resistance_zones,
    }
}

fn average_true_range(candles: &[Candle], period: usize) -> Option<f64> {
    if candles.len() < 2 {
        return None;
    }
    let start = candles.len().saturating_sub(period + 1);
    let mut ranges = Vec::new();
    for pair in candles[start..].windows(2) {
        let previous_close = pair[0].close;
        let candle = &pair[1];
        let range = (candle.high - candle.low)
            .max((candle.high - previous_close).abs())
            .max((candle.low - previous_close).abs());
        if range.is_finite() && range > 0.0 {
            ranges.push(range);
        }
    }
    (!ranges.is_empty()).then(|| ranges.iter().sum::<f64>() / ranges.len() as f64)
}

fn confirmed_pivots(candles: &[Candle], lookback: usize) -> Vec<Pivot> {
    if candles.len() < lookback.saturating_mul(2).saturating_add(1) {
        return Vec::new();
    }
    let mut pivots = Vec::new();
    for index in lookback..candles.len() - lookback {
        let candle = &candles[index];
        let left = &candles[index - lookback..index];
        let right = &candles[index + 1..=index + lookback];
        if left.iter().all(|item| candle.high > item.high)
            && right.iter().all(|item| candle.high >= item.high)
        {
            pivots.push(Pivot { index, price: candle.high, kind: PivotKind::High });
        }
        if left.iter().all(|item| candle.low < item.low)
            && right.iter().all(|item| candle.low <= item.low)
        {
            pivots.push(Pivot { index, price: candle.low, kind: PivotKind::Low });
        }
    }
    pivots.sort_by_key(|pivot| pivot.index);
    pivots
}

fn build_swing_structure(candles: &[Candle], pivots: &[Pivot], lookback: usize) -> SwingStructure {
    let mut previous_high: Option<f64> = None;
    let mut previous_low: Option<f64> = None;
    let mut points = Vec::new();
    let mut sequence = Vec::new();

    for pivot in pivots {
        let (kind, classification) = match pivot.kind {
            PivotKind::High => {
                let label = previous_high.map(|previous| {
                    if pivot.price > previous { "HH" } else { "LH" }
                });
                previous_high = Some(pivot.price);
                ("high", label)
            }
            PivotKind::Low => {
                let label = previous_low.map(|previous| {
                    if pivot.price > previous { "HL" } else { "LL" }
                });
                previous_low = Some(pivot.price);
                ("low", label)
            }
        };
        if let Some(label) = classification {
            sequence.push(label.to_string());
        }
        points.push(SwingPoint {
            timestamp: candles[pivot.index].timestamp.clone(),
            index: pivot.index,
            kind: kind.to_string(),
            price: pivot.price,
            classification: classification.map(str::to_string),
        });
    }

    let recent = if sequence.len() > 8 {
        sequence[sequence.len() - 8..].to_vec()
    } else {
        sequence.clone()
    };
    let has_hh = recent.iter().any(|item| item == "HH");
    let has_hl = recent.iter().any(|item| item == "HL");
    let has_lh = recent.iter().any(|item| item == "LH");
    let has_ll = recent.iter().any(|item| item == "LL");
    let trend = if has_hh && has_hl && !has_ll {
        "bullish"
    } else if has_lh && has_ll && !has_hh {
        "bearish"
    } else {
        "range"
    };

    let latest = candles.last();
    let last_high = pivots.iter().rev().find(|pivot| pivot.kind == PivotKind::High);
    let last_low = pivots.iter().rev().find(|pivot| pivot.kind == PivotKind::Low);
    let bos = latest.and_then(|candle| {
        if trend == "bullish" {
            last_high.filter(|pivot| candle.close > pivot.price).map(|pivot| StructureEvent {
                direction: "bullish".to_string(),
                level: pivot.price,
                timestamp: candle.timestamp.clone(),
                confirmation: "close_above_confirmed_swing_high".to_string(),
            })
        } else if trend == "bearish" {
            last_low.filter(|pivot| candle.close < pivot.price).map(|pivot| StructureEvent {
                direction: "bearish".to_string(),
                level: pivot.price,
                timestamp: candle.timestamp.clone(),
                confirmation: "close_below_confirmed_swing_low".to_string(),
            })
        } else {
            None
        }
    });
    let choch = latest.and_then(|candle| {
        if trend == "bullish" {
            last_low.filter(|pivot| candle.close < pivot.price).map(|pivot| StructureEvent {
                direction: "bearish".to_string(),
                level: pivot.price,
                timestamp: candle.timestamp.clone(),
                confirmation: "close_below_last_confirmed_higher_low".to_string(),
            })
        } else if trend == "bearish" {
            last_high.filter(|pivot| candle.close > pivot.price).map(|pivot| StructureEvent {
                direction: "bullish".to_string(),
                level: pivot.price,
                timestamp: candle.timestamp.clone(),
                confirmation: "close_above_last_confirmed_lower_high".to_string(),
            })
        } else {
            None
        }
    });

    SwingStructure {
        confirmation_bars: lookback,
        points,
        sequence: recent,
        trend: trend.to_string(),
        bos,
        choch,
    }
}

fn build_liquidity_pools(candles: &[Candle], pivots: &[Pivot], tolerance: f64) -> Vec<LiquidityPool> {
    let mut pools = Vec::new();
    for pivot in pivots {
        let later = &candles[pivot.index + 1..];
        let sweep = later.iter().find(|candle| match pivot.kind {
            PivotKind::High => candle.high > pivot.price && candle.close < pivot.price,
            PivotKind::Low => candle.low < pivot.price && candle.close > pivot.price,
        });
        pools.push(LiquidityPool {
            side: match pivot.kind { PivotKind::High => "buy_side", PivotKind::Low => "sell_side" }.to_string(),
            price: pivot.price,
            zone: PriceBounds { low: (pivot.price - tolerance).max(0.0), high: pivot.price + tolerance },
            timestamp: candles[pivot.index].timestamp.clone(),
            swept: sweep.is_some(),
            sweep_timestamp: sweep.map(|candle| candle.timestamp.clone()),
        });
    }
    pools.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));
    pools.truncate(20);
    pools
}

fn build_equal_levels(
    candles: &[Candle],
    pivots: &[Pivot],
    kind: PivotKind,
    tolerance: f64,
) -> Vec<EqualLevel> {
    let selected = pivots.iter().filter(|pivot| pivot.kind == kind).collect::<Vec<_>>();
    let mut groups: Vec<Vec<&Pivot>> = Vec::new();
    for pivot in selected {
        if let Some(group) = groups.iter_mut().find(|group| {
            let mean = group.iter().map(|item| item.price).sum::<f64>() / group.len() as f64;
            (pivot.price - mean).abs() <= tolerance
        }) {
            group.push(pivot);
        } else {
            groups.push(vec![pivot]);
        }
    }

    groups.into_iter().filter(|group| group.len() >= 2).map(|group| {
        let observed_low = group.iter().map(|pivot| pivot.price).fold(f64::INFINITY, f64::min);
        let observed_high = group.iter().map(|pivot| pivot.price).fold(f64::NEG_INFINITY, f64::max);
        let price = group.iter().map(|pivot| pivot.price).sum::<f64>() / group.len() as f64;
        let half_width = tolerance.max(price.abs() * 0.0005);
        let timestamps = group.iter().map(|pivot| candles[pivot.index].timestamp.clone()).collect::<Vec<_>>();
        EqualLevel {
            price,
            zone: PriceBounds {
                low: (observed_low - half_width).max(0.0),
                high: observed_high + half_width,
            },
            touches: group.len(),
            timestamps,
            tolerance,
        }
    }).collect()
}

fn build_supply_demand_zones(candles: &[Candle], atr: Option<f64>) -> Vec<SupplyDemandZone> {
    let Some(atr) = atr.filter(|value| *value > 0.0) else { return Vec::new(); };
    if candles.len() < 4 { return Vec::new(); }
    let mut zones = Vec::new();
    for index in 0..candles.len().saturating_sub(3) {
        let base = &candles[index];
        let future = &candles[index + 1..=(index + 3).min(candles.len() - 1)];
        let bullish_displacement = future.iter().enumerate().find(|(_, candle)| candle.close - base.high >= atr * 1.5);
        let bearish_displacement = future.iter().enumerate().find(|(_, candle)| base.low - candle.close >= atr * 1.5);
        let (kind, low, high, displacement_index) = if base.close < base.open {
            if let Some((offset, _)) = bullish_displacement {
                ("demand", base.low, base.open, index + 1 + offset)
            } else { continue; }
        } else if base.close > base.open {
            if let Some((offset, _)) = bearish_displacement {
                ("supply", base.open, base.high, index + 1 + offset)
            } else { continue; }
        } else { continue; };
        let later = &candles[displacement_index + 1..];
        let mut touches = 0;
        let mut invalidated = false;
        for candle in later {
            let intersects = candle.low <= high && candle.high >= low;
            if intersects { touches += 1; }
            if (kind == "demand" && candle.close < low) || (kind == "supply" && candle.close > high) {
                invalidated = true;
            }
        }
        let status = if invalidated { "invalidated" } else if touches == 0 { "fresh" } else if touches == 1 { "tested" } else { "mitigated" };
        zones.push(SupplyDemandZone {
            kind: kind.to_string(),
            zone: PriceBounds { low, high },
            origin_timestamp: base.timestamp.clone(),
            displacement_at: candles[displacement_index].timestamp.clone(),
            displacement_atr: if kind == "demand" {
                (candles[displacement_index].close - base.high) / atr
            } else {
                (base.low - candles[displacement_index].close) / atr
            },
            status: status.to_string(),
            touches,
        });
    }
    zones.sort_by(|a, b| b.displacement_at.cmp(&a.displacement_at));
    zones.truncate(20);
    zones
}

fn build_support_resistance(
    candles: &[Candle],
    pivots: &[Pivot],
    tolerance: f64,
    latest_price: f64,
) -> (Vec<PriceZone>, Vec<PriceZone>) {
    let mut groups: Vec<Vec<&Pivot>> = Vec::new();
    for pivot in pivots {
        if let Some(group) = groups.iter_mut().find(|group| {
            let midpoint = group.iter().map(|item| item.price).sum::<f64>() / group.len() as f64;
            (pivot.price - midpoint).abs() <= tolerance.max(pivot.price.abs() * 0.0005)
        }) {
            group.push(pivot);
        } else {
            groups.push(vec![pivot]);
        }
    }

    let mut supports = Vec::new();
    let mut resistances = Vec::new();
    for group in groups.into_iter().filter(|group| group.len() >= 2) {
        let observed_low = group.iter().map(|pivot| pivot.price).fold(f64::INFINITY, f64::min);
        let observed_high = group.iter().map(|pivot| pivot.price).fold(f64::NEG_INFINITY, f64::max);
        let midpoint = (observed_low + observed_high) / 2.0;
        let half_width = tolerance.max(midpoint.abs() * 0.0005);
        let low = (observed_low - half_width).max(0.0);
        let high = observed_high + half_width;
        let last_touch = group.iter().map(|pivot| candles[pivot.index].timestamp.clone()).max();
        let strength = (group.len() as f64 / 5.0).min(1.0);
        let zone = PriceZone {
            zone: PriceBounds { low, high },
            midpoint,
            touches: group.len(),
            strength,
            last_touch,
        };
        if midpoint <= latest_price { supports.push(zone); } else { resistances.push(zone); }
    }
    supports.sort_by(|a, b| b.midpoint.total_cmp(&a.midpoint));
    resistances.sort_by(|a, b| a.midpoint.total_cmp(&b.midpoint));
    supports.truncate(10);
    resistances.truncate(10);
    (supports, resistances)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candle(index: usize, open: f64, high: f64, low: f64, close: f64) -> Candle {
        Candle {
            timestamp: index.to_string(),
            open,
            high,
            low,
            close,
            volume: 100.0,
            metadata: Default::default(),
        }
    }

    #[test]
    fn confirms_equal_highs_as_a_price_band() {
        let candles = vec![
            candle(0, 10.0, 11.0, 9.0, 10.0),
            candle(1, 10.0, 12.0, 9.5, 11.0),
            candle(2, 10.0, 11.0, 9.0, 10.0),
            candle(3, 10.0, 12.05, 9.5, 11.0),
            candle(4, 10.0, 11.0, 9.0, 10.0),
            candle(5, 10.0, 10.5, 9.0, 10.0),
            candle(6, 10.0, 10.5, 9.0, 10.0),
        ];
        let pivots = confirmed_pivots(&candles, 1);
        let levels = build_equal_levels(&candles, &pivots, PivotKind::High, 0.1);
        assert_eq!(levels.len(), 1);
        assert_eq!(levels[0].touches, 2);
        assert!(levels[0].zone.high > levels[0].zone.low);
    }

    #[test]
    fn marks_a_liquidity_sweep_when_price_wicks_through_and_closes_back() {
        let candles = vec![
            candle(0, 10.0, 11.0, 9.0, 10.0),
            candle(1, 10.0, 12.0, 9.5, 11.0),
            candle(2, 10.0, 11.0, 9.0, 10.0),
            candle(3, 10.0, 12.5, 9.5, 11.0),
            candle(4, 10.0, 11.0, 9.0, 10.0),
            candle(5, 10.0, 10.5, 9.0, 10.0),
            candle(6, 10.0, 10.5, 9.0, 10.0),
        ];
        let pivots = confirmed_pivots(&candles, 1);
        let pools = build_liquidity_pools(&candles, &pivots, 0.1);
        assert!(pools.iter().any(|pool| pool.side == "buy_side" && pool.swept));
    }
}

#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype,
    symbol_short, Address, Env, Symbol, Vec, U256,
};

pub const CANONICAL_DECIMALS: u32 = 8;
const BPS_DENOMINATOR: i128 = 10_000;
const MS_THRESHOLD: u64 = 10_000_000_000;

/// External SEP-40 / Reflector Network Oracle interface.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ReflectorAsset {
    Stellar(Address),
    Other(Symbol),
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ReflectorPriceData {
    pub price: i128,
    pub timestamp: u64,
}

#[contractclient(name = "ReflectorOracleClient")]
pub trait ReflectorOracleInterface {
    fn decimals(env: Env) -> u32;
    fn lastprice(env: Env, asset: ReflectorAsset) -> Option<ReflectorPriceData>;
}

/// External RedStone Price Feed interface (per-asset contract on Stellar).
#[contractclient(name = "RedStoneOracleClient")]
pub trait RedStoneOracleInterface {
    fn decimals(env: Env) -> u64;
    fn read_price_and_timestamp(env: Env) -> (U256, u64);
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum FeedKind {
    Reflector,
    RedStone,
    Push,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeedConfig {
    pub feed_id: Symbol,
    pub kind: FeedKind,
    pub address: Option<Address>,
    pub label: Symbol,
    pub enabled: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PushedPrice {
    pub price: i128,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AssetPolicy {
    pub min_quorum: u32,
    pub max_staleness_secs: u64,
    pub max_deviation_bps: u32,
    pub min_price: i128,
    pub max_price: i128,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SafePrice {
    pub asset: Symbol,
    pub median: i128,
    pub decimals: u32,
    pub active_feeds: u32,
    pub spread_bps: u32,
    pub healthy: bool,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct FeedReading {
    pub feed_id: Symbol,
    pub label: Symbol,
    pub kind: FeedKind,
    pub price: i128,
    pub timestamp: u64,
    pub age_secs: u64,
    pub fresh: bool,
    pub deviation_bps: u32,
    pub ok: bool,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuardStatus {
    pub asset: Symbol,
    pub healthy: bool,
    pub breaker_tripped: bool,
    pub trip_reason: Symbol,
    pub median: i128,
    pub decimals: u32,
    pub spread_bps: u32,
    pub active_feeds: u32,
    pub min_quorum: u32,
    pub max_staleness_secs: u64,
    pub max_deviation_bps: u32,
    pub evaluated_at: u64,
    pub feeds: Vec<FeedReading>,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum GuardError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    AssetNotConfigured = 4,
    InvalidConfig = 5,
    FeedNotFound = 6,
    InsufficientQuorum = 7,
    StalePrice = 8,
    DeviationExceeded = 9,
    PriceOutOfBounds = 10,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceVerified {
    #[topic]
    pub asset: Symbol,
    pub median: i128,
    pub active_feeds: u32,
    pub spread_bps: u32,
    pub timestamp: u64,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CircuitBreakerTripped {
    #[topic]
    pub asset: Symbol,
    pub reason: Symbol,
    pub median: i128,
    pub spread_bps: u32,
    pub active_feeds: u32,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Assets,
    Policy(Symbol),
    Feeds(Symbol),
    PushValue(Symbol, Symbol), // (asset, feed_id)
    LastBreakerTrip(Symbol),
}

#[contract]
pub struct OrbitGuard;

#[contractimpl]
impl OrbitGuard {
    pub fn init(env: Env, admin: Address) -> Result<(), GuardError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(GuardError::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        let assets: Vec<Symbol> = Vec::new(&env);
        env.storage().instance().set(&DataKey::Assets, &assets);
        Ok(())
    }

    pub fn get_admin(env: Env) -> Result<Address, GuardError> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(GuardError::NotInitialized)
    }

    pub fn get_assets(env: Env) -> Vec<Symbol> {
        env.storage()
            .instance()
            .get(&DataKey::Assets)
            .unwrap_or_else(|| Vec::new(&env))
    }

    pub fn configure_asset(
        env: Env,
        asset: Symbol,
        min_quorum: u32,
        max_staleness_secs: u64,
        max_deviation_bps: u32,
        min_price: i128,
        max_price: i128,
    ) -> Result<(), GuardError> {
        let admin = Self::get_admin(env.clone())?;
        admin.require_auth();

        if min_quorum == 0
            || max_staleness_secs == 0
            || max_deviation_bps == 0
            || min_price <= 0
            || max_price <= min_price
        {
            return Err(GuardError::InvalidConfig);
        }

        let policy = AssetPolicy {
            min_quorum,
            max_staleness_secs,
            max_deviation_bps,
            min_price,
            max_price,
        };
        env.storage()
            .persistent()
            .set(&DataKey::Policy(asset.clone()), &policy);

        let mut assets = Self::get_assets(env.clone());
        let mut exists = false;
        for a in assets.iter() {
            if a == asset {
                exists = true;
                break;
            }
        }
        if !exists {
            assets.push_back(asset.clone());
            env.storage().instance().set(&DataKey::Assets, &assets);
        }
        Ok(())
    }

    pub fn register_feed(
        env: Env,
        asset: Symbol,
        feed_id: Symbol,
        kind: FeedKind,
        feed_address: Option<Address>,
        label: Symbol,
    ) -> Result<(), GuardError> {
        let admin = Self::get_admin(env.clone())?;
        admin.require_auth();

        if !env
            .storage()
            .persistent()
            .has(&DataKey::Policy(asset.clone()))
        {
            return Err(GuardError::AssetNotConfigured);
        }

        match kind {
            FeedKind::Reflector | FeedKind::RedStone => {
                if feed_address.is_none() {
                    return Err(GuardError::InvalidConfig);
                }
            }
            FeedKind::Push => {}
        }

        let key = DataKey::Feeds(asset);
        let mut feeds: Vec<FeedConfig> = env
            .storage()
            .persistent()
            .get(&key)
            .unwrap_or_else(|| Vec::new(&env));

        let new_cfg = FeedConfig {
            feed_id: feed_id.clone(),
            kind,
            address: feed_address,
            label,
            enabled: true,
        };

        let mut replaced = false;
        let mut updated: Vec<FeedConfig> = Vec::new(&env);
        for f in feeds.iter() {
            if f.feed_id == feed_id {
                updated.push_back(new_cfg.clone());
                replaced = true;
            } else {
                updated.push_back(f);
            }
        }
        if !replaced {
            updated.push_back(new_cfg);
        }
        feeds = updated;
        env.storage().persistent().set(&key, &feeds);
        Ok(())
    }

    pub fn set_feed_enabled(
        env: Env,
        asset: Symbol,
        feed_id: Symbol,
        enabled: bool,
    ) -> Result<(), GuardError> {
        let admin = Self::get_admin(env.clone())?;
        admin.require_auth();

        let key = DataKey::Feeds(asset);
        let feeds: Vec<FeedConfig> = env
            .storage()
            .persistent()
            .get(&key)
            .ok_or(GuardError::FeedNotFound)?;

        let mut found = false;
        let mut updated: Vec<FeedConfig> = Vec::new(&env);
        for mut f in feeds.iter() {
            if f.feed_id == feed_id {
                f.enabled = enabled;
                found = true;
            }
            updated.push_back(f);
        }
        if !found {
            return Err(GuardError::FeedNotFound);
        }
        env.storage().persistent().set(&key, &updated);
        Ok(())
    }

    pub fn push_feed_price(
        env: Env,
        feed_id: Symbol,
        asset: Symbol,
        price: i128,
        timestamp: u64,
    ) -> Result<(), GuardError> {
        let admin = Self::get_admin(env.clone())?;
        admin.require_auth();

        if price <= 0 {
            return Err(GuardError::InvalidConfig);
        }

        let ts_secs = normalize_timestamp(timestamp);
        let val = PushedPrice {
            price,
            timestamp: ts_secs,
        };
        env.storage()
            .persistent()
            .set(&DataKey::PushValue(asset, feed_id), &val);
        Ok(())
    }

    /// Strict price read for DeFi consumers.
    /// Returns Ok(SafePrice) when all guard invariants pass, or Err(GuardError) to atomically block consumers.
    pub fn get_safe_price(env: Env, asset: Symbol) -> Result<SafePrice, GuardError> {
        let (status, err_opt) = Self::evaluate_internal(&env, &asset, None)?;
        if let Some(err) = err_opt {
            return Err(err);
        }

        PriceVerified {
            asset: asset.clone(),
            median: status.median,
            active_feeds: status.active_feeds,
            spread_bps: status.spread_bps,
            timestamp: status.evaluated_at,
        }
        .publish(&env);

        Ok(SafePrice {
            asset,
            median: status.median,
            decimals: CANONICAL_DECIMALS,
            active_feeds: status.active_feeds,
            spread_bps: status.spread_bps,
            healthy: true,
            timestamp: status.evaluated_at,
        })
    }

    /// Evaluates the guard and emits an on-chain event (PriceVerified or CircuitBreakerTripped)
    /// without reverting, so monitoring systems and explorers can observe breaker trips on-chain.
    pub fn check_and_record(env: Env, asset: Symbol) -> Result<GuardStatus, GuardError> {
        let (status, err_opt) = Self::evaluate_internal(&env, &asset, None)?;
        if err_opt.is_some() {
            env.storage()
                .persistent()
                .set(&DataKey::LastBreakerTrip(asset.clone()), &status.evaluated_at);
            CircuitBreakerTripped {
                asset,
                reason: status.trip_reason.clone(),
                median: status.median,
                spread_bps: status.spread_bps,
                active_feeds: status.active_feeds,
                timestamp: status.evaluated_at,
            }
            .publish(&env);
        } else {
            PriceVerified {
                asset,
                median: status.median,
                active_feeds: status.active_feeds,
                spread_bps: status.spread_bps,
                timestamp: status.evaluated_at,
            }
            .publish(&env);
        }
        Ok(status)
    }

    /// Read-only full diagnostic snapshot of every configured feed and circuit-breaker state.
    pub fn get_guard_status(env: Env, asset: Symbol) -> Result<GuardStatus, GuardError> {
        let (status, _) = Self::evaluate_internal(&env, &asset, None)?;
        Ok(status)
    }

    /// Read-only what-if simulation: overrides one feed's price & timestamp while querying all other
    /// live feeds (including live Reflector & RedStone contracts) so anyone can test attacks without admin keys.
    pub fn simulate_with_override(
        env: Env,
        asset: Symbol,
        override_feed_id: Symbol,
        override_price: i128,
        override_ts: u64,
    ) -> Result<GuardStatus, GuardError> {
        let ov = (
            override_feed_id,
            override_price,
            normalize_timestamp(override_ts),
        );
        let (status, _) = Self::evaluate_internal(&env, &asset, Some(ov))?;
        Ok(status)
    }

    fn evaluate_internal(
        env: &Env,
        asset: &Symbol,
        override_feed: Option<(Symbol, i128, u64)>,
    ) -> Result<(GuardStatus, Option<GuardError>), GuardError> {
        let policy: AssetPolicy = env
            .storage()
            .persistent()
            .get(&DataKey::Policy(asset.clone()))
            .ok_or(GuardError::AssetNotConfigured)?;

        let feeds: Vec<FeedConfig> = env
            .storage()
            .persistent()
            .get(&DataKey::Feeds(asset.clone()))
            .unwrap_or_else(|| Vec::new(env));

        let now = env.ledger().timestamp();
        let mut raw_readings: Vec<(FeedConfig, i128, u64, u64, bool)> = Vec::new(env);
        let mut fresh_prices: Vec<i128> = Vec::new(env);
        let mut stale_count: u32 = 0;

        for f in feeds.iter() {
            if !f.enabled {
                continue;
            }
            let fetched = if let Some((ref ov_id, ov_price, ov_ts)) = override_feed {
                if *ov_id == f.feed_id {
                    Some((ov_price, ov_ts))
                } else {
                    read_feed(env, asset, &f)
                }
            } else {
                read_feed(env, asset, &f)
            };

            if let Some((price, ts)) = fetched {
                let age = if now >= ts { now - ts } else { 0 };
                let fresh = price > 0 && age <= policy.max_staleness_secs;
                if fresh {
                    fresh_prices.push_back(price);
                } else if price > 0 {
                    stale_count += 1;
                }
                raw_readings.push_back((f, price, ts, age, fresh));
            } else {
                raw_readings.push_back((f, 0, 0, u64::MAX, false));
            }
        }

        let active_feeds = fresh_prices.len();
        let median = compute_median(env, &fresh_prices);

        let mut max_dev_bps: u32 = 0;
        let mut readings: Vec<FeedReading> = Vec::new(env);

        for (f, price, ts, age, fresh) in raw_readings.iter() {
            let dev_bps = if fresh && median > 0 {
                compute_deviation_bps(price, median)
            } else {
                0
            };
            if fresh && dev_bps > max_dev_bps {
                max_dev_bps = dev_bps;
            }
            let ok = fresh && dev_bps <= policy.max_deviation_bps;
            readings.push_back(FeedReading {
                feed_id: f.feed_id,
                label: f.label,
                kind: f.kind,
                price,
                timestamp: ts,
                age_secs: age,
                fresh,
                deviation_bps: dev_bps,
                ok,
            });
        }

        let (healthy, trip_reason, err_opt) = if active_feeds < policy.min_quorum {
            if stale_count > 0 {
                (false, symbol_short!("STALE"), Some(GuardError::StalePrice))
            } else {
                (
                    false,
                    symbol_short!("QUORUM"),
                    Some(GuardError::InsufficientQuorum),
                )
            }
        } else if median < policy.min_price || median > policy.max_price {
            (
                false,
                symbol_short!("BOUNDS"),
                Some(GuardError::PriceOutOfBounds),
            )
        } else if max_dev_bps > policy.max_deviation_bps {
            (
                false,
                symbol_short!("DEVIATION"),
                Some(GuardError::DeviationExceeded),
            )
        } else {
            (true, symbol_short!("OK"), None)
        };

        let status = GuardStatus {
            asset: asset.clone(),
            healthy,
            breaker_tripped: !healthy,
            trip_reason,
            median,
            decimals: CANONICAL_DECIMALS,
            spread_bps: max_dev_bps,
            active_feeds,
            min_quorum: policy.min_quorum,
            max_staleness_secs: policy.max_staleness_secs,
            max_deviation_bps: policy.max_deviation_bps,
            evaluated_at: now,
            feeds: readings,
        };

        Ok((status, err_opt))
    }
}

fn read_feed(env: &Env, asset: &Symbol, feed: &FeedConfig) -> Option<(i128, u64)> {
    match feed.kind {
        FeedKind::Push => {
            let v: Option<PushedPrice> = env
                .storage()
                .persistent()
                .get(&DataKey::PushValue(asset.clone(), feed.feed_id.clone()));
            v.map(|p| (p.price, p.timestamp))
        }
        FeedKind::Reflector => {
            let addr = feed.address.clone()?;
            let client = ReflectorOracleClient::new(env, &addr);
            let decimals = client.try_decimals().ok()?.ok()?;
            let pd = client
                .try_lastprice(&ReflectorAsset::Other(asset.clone()))
                .ok()?
                .ok()??;
            let norm = rescale_price(pd.price, decimals, CANONICAL_DECIMALS)?;
            Some((norm, normalize_timestamp(pd.timestamp)))
        }
        FeedKind::RedStone => {
            let addr = feed.address.clone()?;
            let client = RedStoneOracleClient::new(env, &addr);
            let decimals_u64 = client.try_decimals().ok()?.ok()?;
            let (raw_u256, ts) = client.try_read_price_and_timestamp().ok()?.ok()?;
            let raw_u128 = raw_u256.to_u128()?;
            let raw_i128 = i128::try_from(raw_u128).ok()?;
            let norm = rescale_price(raw_i128, decimals_u64 as u32, CANONICAL_DECIMALS)?;
            Some((norm, normalize_timestamp(ts)))
        }
    }
}

fn normalize_timestamp(ts: u64) -> u64 {
    if ts > MS_THRESHOLD {
        ts / 1000
    } else {
        ts
    }
}

fn rescale_price(price: i128, from_dec: u32, to_dec: u32) -> Option<i128> {
    if price <= 0 {
        return None;
    }
    if from_dec == to_dec {
        return Some(price);
    }
    if from_dec > to_dec {
        let diff = from_dec - to_dec;
        let factor = 10_i128.checked_pow(diff)?;
        Some(price / factor)
    } else {
        let diff = to_dec - from_dec;
        let factor = 10_i128.checked_pow(diff)?;
        price.checked_mul(factor)
    }
}

fn compute_median(env: &Env, prices: &Vec<i128>) -> i128 {
    let n = prices.len();
    if n == 0 {
        return 0;
    }
    // Insertion sort into a local Vec (small N: typically 2..10 oracle feeds)
    let mut sorted: Vec<i128> = Vec::new(env);
    for p in prices.iter() {
        sorted.push_back(p);
    }
    for i in 1..n {
        let key = sorted.get(i).unwrap();
        let mut j = i;
        while j > 0 && sorted.get(j - 1).unwrap() > key {
            let prev = sorted.get(j - 1).unwrap();
            sorted.set(j, prev);
            j -= 1;
        }
        sorted.set(j, key);
    }
    if n % 2 == 1 {
        sorted.get(n / 2).unwrap()
    } else {
        let a = sorted.get(n / 2 - 1).unwrap();
        let b = sorted.get(n / 2).unwrap();
        a + (b - a) / 2
    }
}

fn compute_deviation_bps(price: i128, median: i128) -> u32 {
    if median <= 0 {
        return u32::MAX;
    }
    let diff = if price >= median {
        price - median
    } else {
        median - price
    };
    let bps = diff.saturating_mul(BPS_DENOMINATOR) / median;
    if bps > u32::MAX as i128 {
        u32::MAX
    } else {
        bps as u32
    }
}

#[cfg(test)]
mod test;

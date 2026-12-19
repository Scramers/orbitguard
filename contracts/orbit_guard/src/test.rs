#![cfg(test)]

use super::*;
use soroban_sdk::{
    contract, contractimpl,
    testutils::{Address as _, Ledger},
    Address, Env, Symbol, U256,
};

#[contract]
pub struct MockReflector;

#[contractimpl]
impl MockReflector {
    pub fn decimals(_env: Env) -> u32 {
        14
    }
    pub fn lastprice(env: Env, _asset: ReflectorAsset) -> Option<ReflectorPriceData> {
        Some(ReflectorPriceData {
            // $50,000.00 with 14 decimals
            price: 5_000_000_000_000_000_000,
            timestamp: env.ledger().timestamp(),
        })
    }
}

#[contract]
pub struct MockRedStone;

#[contractimpl]
impl MockRedStone {
    pub fn decimals(_env: Env) -> u64 {
        8
    }
    pub fn read_price_and_timestamp(env: Env) -> (U256, u64) {
        // $50,100.00 with 8 decimals, ms timestamp
        (
            U256::from_u128(&env, 5_010_000_000_000),
            env.ledger().timestamp() * 1000,
        )
    }
}

fn setup() -> (Env, Address, OrbitGuardClient<'static>) {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.timestamp = 1_800_000_000;
    });
    let admin = Address::generate(&env);
    let id = env.register(OrbitGuard, ());
    let client = OrbitGuardClient::new(&env, &id);
    client.init(&admin);
    (env, admin, client)
}

#[test]
fn test_median_odd_and_even_feeds() {
    let (env, _admin, client) = setup();
    let btc = Symbol::new(&env, "BTC");
    client.configure_asset(&btc, &2, &600, &500, &100_000_000, &100_000_000_000_000);

    client.register_feed(&btc, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    client.register_feed(&btc, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed2"));
    client.register_feed(&btc, &Symbol::new(&env, "f3"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed3"));

    let now = env.ledger().timestamp();
    // Odd count (3): 49_900, 50_000, 50_200 -> median 50_000
    client.push_feed_price(&Symbol::new(&env, "f1"), &btc, &4_990_000_000_000, &now);
    client.push_feed_price(&Symbol::new(&env, "f2"), &btc, &5_020_000_000_000, &now);
    client.push_feed_price(&Symbol::new(&env, "f3"), &btc, &5_000_000_000_000, &now);

    let safe = client.get_safe_price(&btc);
    assert!(safe.healthy);
    assert_eq!(safe.median, 5_000_000_000_000);
    assert_eq!(safe.active_feeds, 3);
    assert_eq!(safe.spread_bps, 40); // 200 / 50000 = 0.4% = 40 bps

    // Even count (2): disable f2 -> 49_900 and 50_000 -> median 49_950
    client.set_feed_enabled(&btc, &Symbol::new(&env, "f2"), &false);
    let safe_even = client.get_safe_price(&btc);
    assert_eq!(safe_even.median, 4_995_000_000_000);
    assert_eq!(safe_even.active_feeds, 2);
}

#[test]
fn test_deviation_circuit_breaker_trips() {
    let (env, _admin, client) = setup();
    let btc = Symbol::new(&env, "BTC");
    // Max deviation 500 bps (5%)
    client.configure_asset(&btc, &2, &600, &500, &100_000_000, &100_000_000_000_000);
    client.register_feed(&btc, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    client.register_feed(&btc, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed2"));
    client.register_feed(&btc, &Symbol::new(&env, "f3"), &FeedKind::Push, &None, &Symbol::new(&env, "Rogue"));

    let now = env.ledger().timestamp();
    client.push_feed_price(&Symbol::new(&env, "f1"), &btc, &5_000_000_000_000, &now);
    client.push_feed_price(&Symbol::new(&env, "f2"), &btc, &5_010_000_000_000, &now);
    // Rogue oracle spikes +20% ($60,000)
    client.push_feed_price(&Symbol::new(&env, "f3"), &btc, &6_000_000_000_000, &now);

    let res = client.try_get_safe_price(&btc);
    assert_eq!(res, Err(Ok(GuardError::DeviationExceeded)));

    let status = client.check_and_record(&btc);
    assert!(status.breaker_tripped);
    assert_eq!(status.trip_reason, symbol_short!("DEVIATION"));
    assert!(status.spread_bps > 500);
}

#[test]
fn test_staleness_circuit_breaker_trips() {
    let (env, _admin, client) = setup();
    let xlm = Symbol::new(&env, "XLM");
    client.configure_asset(&xlm, &2, &300, &500, &100_000, &10_000_000_000);
    client.register_feed(&xlm, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    client.register_feed(&xlm, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed2"));

    let now = env.ledger().timestamp();
    client.push_feed_price(&Symbol::new(&env, "f1"), &xlm, &12_000_000, &now);
    // Feed 2 is 1000s old (> 300s max_staleness)
    client.push_feed_price(&Symbol::new(&env, "f2"), &xlm, &12_050_000, &(now - 1000));

    let res = client.try_get_safe_price(&xlm);
    assert_eq!(res, Err(Ok(GuardError::StalePrice)));

    let status = client.get_guard_status(&xlm);
    assert!(status.breaker_tripped);
    assert_eq!(status.trip_reason, symbol_short!("STALE"));
    assert_eq!(status.active_feeds, 1);
}

#[test]
fn test_insufficient_quorum_trips() {
    let (env, _admin, client) = setup();
    let eth = Symbol::new(&env, "ETH");
    client.configure_asset(&eth, &3, &600, &500, &1_000_000_000, &10_000_000_000_000);
    client.register_feed(&eth, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    let now = env.ledger().timestamp();
    client.push_feed_price(&Symbol::new(&env, "f1"), &eth, &156_000_000_000, &now);

    let res = client.try_get_safe_price(&eth);
    assert_eq!(res, Err(Ok(GuardError::InsufficientQuorum)));
}

#[test]
fn test_cross_contract_reflector_and_redstone_adapters() {
    let (env, _admin, client) = setup();
    let ref_id = env.register(MockReflector, ());
    let rs_id = env.register(MockRedStone, ());

    let btc = Symbol::new(&env, "BTC");
    client.configure_asset(&btc, &2, &600, &500, &100_000_000, &100_000_000_000_000);
    client.register_feed(&btc, &Symbol::new(&env, "reflector"), &FeedKind::Reflector, &Some(ref_id), &Symbol::new(&env, "Reflector"));
    client.register_feed(&btc, &Symbol::new(&env, "redstone"), &FeedKind::RedStone, &Some(rs_id), &Symbol::new(&env, "RedStone"));

    let safe = client.get_safe_price(&btc);
    assert!(safe.healthy);
    assert_eq!(safe.active_feeds, 2);
    // Median of 50_000.00 and 50_100.00 -> 50_050.00 (5_005_000_000_000)
    assert_eq!(safe.median, 5_005_000_000_000);
    assert_eq!(safe.spread_bps, 9);

    // Simulate override attack on RedStone (+30%)
    let sim = client.simulate_with_override(
        &btc,
        &Symbol::new(&env, "redstone"),
        &6_500_000_000_000,
        &env.ledger().timestamp(),
    );
    assert!(sim.breaker_tripped);
    assert_eq!(sim.trip_reason, symbol_short!("DEVIATION"));
}

#[test]
fn test_price_out_of_bounds_trips() {
    let (env, _admin, client) = setup();
    let usdc = Symbol::new(&env, "USDC");
    // Stablecoin tight band: $0.95 to $1.05
    client.configure_asset(&usdc, &2, &600, &500, &95_000_000, &105_000_000);
    client.register_feed(&usdc, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    client.register_feed(&usdc, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed2"));

    let now = env.ledger().timestamp();
    // Both feeds report depeg to $0.82
    client.push_feed_price(&Symbol::new(&env, "f1"), &usdc, &82_000_000, &now);
    client.push_feed_price(&Symbol::new(&env, "f2"), &usdc, &82_500_000, &now);

    let res = client.try_get_safe_price(&usdc);
    assert_eq!(res, Err(Ok(GuardError::PriceOutOfBounds)));
    let st = client.get_guard_status(&usdc);
    assert_eq!(st.trip_reason, symbol_short!("BOUNDS"));
}

#[test]
fn test_double_init_and_invalid_config_rejected() {
    let (env, admin, client) = setup();
    assert_eq!(client.try_init(&admin), Err(Ok(GuardError::AlreadyInitialized)));
    let bad = client.try_configure_asset(&Symbol::new(&env, "BTC"), &0, &600, &500, &100, &1000);
    assert_eq!(bad, Err(Ok(GuardError::InvalidConfig)));
}


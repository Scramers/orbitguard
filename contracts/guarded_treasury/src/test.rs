#![cfg(test)]

use super::*;
use orbit_guard::{FeedKind, OrbitGuard, OrbitGuardClient as RealOrbitGuardClient};
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Address, Env, Symbol,
};

#[test]
fn test_treasury_executes_when_healthy_and_blocks_on_oracle_attack() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.timestamp = 1_800_000_000;
    });

    let admin = Address::generate(&env);
    let recipient = Address::generate(&env);

    // Deploy OrbitGuard
    let guard_id = env.register(OrbitGuard, ());
    let guard = RealOrbitGuardClient::new(&env, &guard_id);
    guard.init(&admin);

    let btc = Symbol::new(&env, "BTC");
    guard.configure_asset(&btc, &2, &600, &500, &100_000_000, &100_000_000_000_000);
    guard.register_feed(&btc, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "ReflectorSim"));
    guard.register_feed(&btc, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "RedStoneSim"));
    guard.register_feed(&btc, &Symbol::new(&env, "f3"), &FeedKind::Push, &None, &Symbol::new(&env, "Sentinel"));

    let now = env.ledger().timestamp();
    guard.push_feed_price(&Symbol::new(&env, "f1"), &btc, &5_000_000_000_000, &now);
    guard.push_feed_price(&Symbol::new(&env, "f2"), &btc, &5_010_000_000_000, &now);
    guard.push_feed_price(&Symbol::new(&env, "f3"), &btc, &4_995_000_000_000, &now);

    // Deploy GuardedTreasury with $100,000 single-transfer limit
    let treasury_id = env.register(GuardedTreasury, ());
    let treasury = GuardedTreasuryClient::new(&env, &treasury_id);
    treasury.init(&admin, &guard_id, &10_000_000_000_000); // $100,000.00
    treasury.deposit_vault(&btc, &200_000_000); // 2.0 BTC

    // 1) Healthy transfer: 0.5 BTC @ $50,000 = $25,000 -> PASSES
    let receipt = treasury.execute_guarded_transfer(&btc, &50_000_000, &recipient);
    assert_eq!(receipt.price_e8, 5_000_000_000_000);
    assert_eq!(receipt.usd_value_e8, 2_500_000_000_000); // $25,000
    let state = treasury.get_vault_state(&btc);
    assert_eq!(state.balance_e8, 150_000_000);
    assert_eq!(state.executed_count, 1);

    // 2) Rogue oracle manipulation (+25% spike on f3) -> OrbitGuard trips -> Treasury BLOCKS!
    guard.push_feed_price(&Symbol::new(&env, "f3"), &btc, &6_250_000_000_000, &now);
    let blocked = treasury.try_execute_guarded_transfer(&btc, &50_000_000, &recipient);
    assert_eq!(blocked, Err(Ok(TreasuryError::GuardBlocked)));

    // Balance & executed count remain untouched!
    let state_after = treasury.get_vault_state(&btc);
    assert_eq!(state_after.balance_e8, 150_000_000);
    assert_eq!(state_after.executed_count, 1);
}

#[test]
fn test_treasury_blocks_on_stale_oracle_and_usd_limit() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| {
        li.timestamp = 1_800_000_000;
    });

    let admin = Address::generate(&env);
    let recipient = Address::generate(&env);
    let guard_id = env.register(OrbitGuard, ());
    let guard = RealOrbitGuardClient::new(&env, &guard_id);
    guard.init(&admin);

    let eth = Symbol::new(&env, "ETH");
    guard.configure_asset(&eth, &2, &300, &500, &1_000_000_000, &10_000_000_000_000);
    guard.register_feed(&eth, &Symbol::new(&env, "f1"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed1"));
    guard.register_feed(&eth, &Symbol::new(&env, "f2"), &FeedKind::Push, &None, &Symbol::new(&env, "Feed2"));

    let now = env.ledger().timestamp();
    guard.push_feed_price(&Symbol::new(&env, "f1"), &eth, &200_000_000_000, &now); // $2,000
    guard.push_feed_price(&Symbol::new(&env, "f2"), &eth, &201_000_000_000, &now);

    let treasury_id = env.register(GuardedTreasury, ());
    let treasury = GuardedTreasuryClient::new(&env, &treasury_id);
    treasury.init(&admin, &guard_id, &500_000_000_000); // $5,000 limit
    treasury.deposit_vault(&eth, &1_000_000_000); // 10 ETH

    // 5 ETH = $10,000 > $5,000 limit -> ExceedsUsdLimit
    let over = treasury.try_execute_guarded_transfer(&eth, &500_000_000, &recipient);
    assert_eq!(over, Err(Ok(TreasuryError::ExceedsUsdLimit)));

    // Advance ledger beyond staleness window -> GuardBlocked
    env.ledger().with_mut(|li| {
        li.timestamp += 600;
    });
    let stale_res = treasury.try_execute_guarded_transfer(&eth, &100_000_000, &recipient);
    assert_eq!(stale_res, Err(Ok(TreasuryError::GuardBlocked)));
}


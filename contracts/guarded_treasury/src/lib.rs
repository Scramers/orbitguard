#![no_std]

use soroban_sdk::{
    contract, contractclient, contracterror, contractevent, contractimpl, contracttype, Address,
    Env, Symbol,
};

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

#[contractclient(name = "OrbitGuardClient")]
pub trait OrbitGuardInterface {
    fn get_safe_price(env: Env, asset: Symbol) -> SafePrice;
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TransferReceipt {
    pub asset: Symbol,
    pub amount_e8: i128,
    pub recipient: Address,
    pub price_e8: i128,
    pub usd_value_e8: i128,
    pub spread_bps: u32,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultState {
    pub asset: Symbol,
    pub balance_e8: i128,
    pub executed_count: u32,
    pub guard_address: Address,
    pub max_single_usd_e8: i128,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum TreasuryError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    InvalidAmount = 3,
    InsufficientVaultBalance = 4,
    GuardBlocked = 5,
    ExceedsUsdLimit = 6,
}

#[contractevent]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GuardedTransferExecuted {
    #[topic]
    pub asset: Symbol,
    pub recipient: Address,
    pub amount_e8: i128,
    pub price_e8: i128,
    pub usd_value_e8: i128,
    pub timestamp: u64,
}

#[contracttype]
#[derive(Clone)]
enum DataKey {
    Admin,
    Guard,
    MaxSingleUsdE8,
    Balance(Symbol),
    ExecutedCount(Symbol),
}

const SCALE_E8: i128 = 100_000_000;

#[contract]
pub struct GuardedTreasury;

#[contractimpl]
impl GuardedTreasury {
    pub fn init(
        env: Env,
        admin: Address,
        guard: Address,
        max_single_usd_e8: i128,
    ) -> Result<(), TreasuryError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(TreasuryError::AlreadyInitialized);
        }
        if max_single_usd_e8 <= 0 {
            return Err(TreasuryError::InvalidAmount);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Guard, &guard);
        env.storage()
            .instance()
            .set(&DataKey::MaxSingleUsdE8, &max_single_usd_e8);
        Ok(())
    }

    pub fn deposit_vault(env: Env, asset: Symbol, amount_e8: i128) -> Result<i128, TreasuryError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(TreasuryError::NotInitialized)?;
        admin.require_auth();
        if amount_e8 <= 0 {
            return Err(TreasuryError::InvalidAmount);
        }
        let key = DataKey::Balance(asset);
        let cur: i128 = env.storage().persistent().get(&key).unwrap_or(0);
        let next = cur.checked_add(amount_e8).ok_or(TreasuryError::InvalidAmount)?;
        env.storage().persistent().set(&key, &next);
        Ok(next)
    }

    /// Queries OrbitGuard cross-contract before releasing any collateralized transfer.
    /// If OrbitGuard's circuit breaker trips (stale, deviation, quorum, bounds), execution reverts atomically.
    pub fn execute_guarded_transfer(
        env: Env,
        asset: Symbol,
        amount_e8: i128,
        recipient: Address,
    ) -> Result<TransferReceipt, TreasuryError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(TreasuryError::NotInitialized)?;
        admin.require_auth();

        if amount_e8 <= 0 {
            return Err(TreasuryError::InvalidAmount);
        }

        let guard_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Guard)
            .ok_or(TreasuryError::NotInitialized)?;
        let max_usd_e8: i128 = env
            .storage()
            .instance()
            .get(&DataKey::MaxSingleUsdE8)
            .ok_or(TreasuryError::NotInitialized)?;

        let bal_key = DataKey::Balance(asset.clone());
        let balance: i128 = env.storage().persistent().get(&bal_key).unwrap_or(0);
        if balance < amount_e8 {
            return Err(TreasuryError::InsufficientVaultBalance);
        }

        // Cross-contract OrbitGuard verification
        let guard = OrbitGuardClient::new(&env, &guard_addr);
        let safe_price = guard
            .try_get_safe_price(&asset)
            .map_err(|_| TreasuryError::GuardBlocked)?
            .map_err(|_| TreasuryError::GuardBlocked)?;

        if !safe_price.healthy || safe_price.median <= 0 {
            return Err(TreasuryError::GuardBlocked);
        }

        let usd_value_e8 = amount_e8
            .checked_mul(safe_price.median)
            .ok_or(TreasuryError::ExceedsUsdLimit)?
            / SCALE_E8;

        if usd_value_e8 > max_usd_e8 {
            return Err(TreasuryError::ExceedsUsdLimit);
        }

        env.storage()
            .persistent()
            .set(&bal_key, &(balance - amount_e8));
        let cnt_key = DataKey::ExecutedCount(asset.clone());
        let cnt: u32 = env.storage().persistent().get(&cnt_key).unwrap_or(0);
        env.storage().persistent().set(&cnt_key, &(cnt + 1));

        let ts = env.ledger().timestamp();
        GuardedTransferExecuted {
            asset: asset.clone(),
            recipient: recipient.clone(),
            amount_e8,
            price_e8: safe_price.median,
            usd_value_e8,
            timestamp: ts,
        }
        .publish(&env);

        Ok(TransferReceipt {
            asset,
            amount_e8,
            recipient,
            price_e8: safe_price.median,
            usd_value_e8,
            spread_bps: safe_price.spread_bps,
            timestamp: ts,
        })
    }

    pub fn get_vault_state(env: Env, asset: Symbol) -> Result<VaultState, TreasuryError> {
        let guard_address: Address = env
            .storage()
            .instance()
            .get(&DataKey::Guard)
            .ok_or(TreasuryError::NotInitialized)?;
        let max_single_usd_e8: i128 = env
            .storage()
            .instance()
            .get(&DataKey::MaxSingleUsdE8)
            .ok_or(TreasuryError::NotInitialized)?;
        let balance_e8: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::Balance(asset.clone()))
            .unwrap_or(0);
        let executed_count: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::ExecutedCount(asset.clone()))
            .unwrap_or(0);

        Ok(VaultState {
            asset,
            balance_e8,
            executed_count,
            guard_address,
            max_single_usd_e8,
        })
    }
}

#[cfg(test)]
mod test;

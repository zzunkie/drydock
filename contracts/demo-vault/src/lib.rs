#![no_std]
//! A small fee vault. The default build is v1. Each `v2-*` feature builds one upgrade
//! candidate, so the demo can show which changes break live state and which do not.
//!
//! | feature              | change                                               | live state |
//! |----------------------|------------------------------------------------------|------------|
//! | v2-compatible        | refactors the fee math, same results                 | fine       |
//! | v2-enum-reorder      | reorders `DataKey` variants                          | fine       |
//! | v2-key-rename        | renames `DataKey::Position` to `DataKey::Account`    | lost       |
//! | v2-required-field    | adds a required `limit` field to `Position`          | unreadable |
//! | v2-fee-regression    | charges 3% on vaults holding 1,000 or more           | wrong math |
//! | v2-auth-regression   | skips the owner check on withdrawals under 100       | open door  |
//!
//! None of these changes touch the public interface, so the contract spec of every
//! candidate is byte-for-byte the same as v1.

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, Address, Env,
};

const POSITION_TTL: u32 = 518_400;
const POSITION_TTL_THRESHOLD: u32 = POSITION_TTL - 17_280;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    BadAmount = 1,
    Insufficient = 2,
}

#[cfg(not(any(feature = "v2-enum-reorder", feature = "v2-key-rename")))]
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Owner,
    FeeBps,
    Position,
}

#[cfg(feature = "v2-enum-reorder")]
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Position,
    FeeBps,
    Owner,
}

#[cfg(feature = "v2-key-rename")]
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Owner,
    FeeBps,
    Account,
}

#[cfg(not(feature = "v2-required-field"))]
#[contracttype]
#[derive(Clone)]
pub struct Position {
    pub balance: i128,
    pub withdrawn: i128,
}

#[cfg(feature = "v2-required-field")]
#[contracttype]
#[derive(Clone)]
pub struct Position {
    pub balance: i128,
    pub withdrawn: i128,
    pub limit: i128,
}

/// `Position` with unsigned fields. The numbers read the same, but the next call can no
/// longer load what this one stored. Used by drydock's adversarial tests, not by the demo.
#[cfg(feature = "adversarial-retype")]
#[contracttype]
#[derive(Clone)]
pub struct RetypedPosition {
    pub balance: u128,
    pub withdrawn: u128,
}

#[cfg(not(feature = "v2-key-rename"))]
fn position_key() -> DataKey {
    DataKey::Position
}

#[cfg(feature = "v2-key-rename")]
fn position_key() -> DataKey {
    DataKey::Account
}

fn new_position(balance: i128) -> Position {
    #[cfg(not(feature = "v2-required-field"))]
    return Position {
        balance,
        withdrawn: 0,
    };
    #[cfg(feature = "v2-required-field")]
    return Position {
        balance,
        withdrawn: 0,
        limit: i128::MAX,
    };
}

fn load_position(env: &Env) -> Position {
    env.storage().persistent().get(&position_key()).unwrap()
}

fn save_position(env: &Env, position: &Position) {
    let key = position_key();
    #[cfg(not(feature = "adversarial-retype"))]
    env.storage().persistent().set(&key, position);
    #[cfg(feature = "adversarial-retype")]
    env.storage().persistent().set(
        &key,
        &RetypedPosition {
            balance: position.balance as u128,
            withdrawn: position.withdrawn as u128,
        },
    );
    env.storage()
        .persistent()
        .extend_ttl(&key, POSITION_TTL_THRESHOLD, POSITION_TTL);
}

fn fee_bps(env: &Env) -> u32 {
    env.storage().instance().get(&DataKey::FeeBps).unwrap()
}

fn fee_for(env: &Env, position: &Position, amount: i128) -> i128 {
    #[cfg(feature = "v2-fee-regression")]
    if position.balance >= 1_000 {
        return amount * 300 / 10_000;
    }
    let _ = position;
    #[cfg(feature = "v2-compatible")]
    return amount
        .checked_mul(fee_bps(env) as i128)
        .map(|x| x / 10_000)
        .unwrap();
    #[allow(unreachable_code)]
    {
        amount * fee_bps(env) as i128 / 10_000
    }
}

fn require_owner(env: &Env, amount: i128) {
    let owner: Address = env.storage().instance().get(&DataKey::Owner).unwrap();
    #[cfg(feature = "v2-auth-regression")]
    if amount < 100 {
        return;
    }
    let _ = amount;
    owner.require_auth();
}

#[contract]
pub struct Vault;

#[contractimpl]
impl Vault {
    pub fn __constructor(env: Env, owner: Address, balance: i128, fee_bps: u32) {
        env.storage().instance().set(&DataKey::Owner, &owner);
        env.storage().instance().set(&DataKey::FeeBps, &fee_bps);
        save_position(&env, &new_position(balance));
    }

    pub fn owner(env: Env) -> Address {
        env.storage().instance().get(&DataKey::Owner).unwrap()
    }

    pub fn fee_bps(env: Env) -> u32 {
        fee_bps(&env)
    }

    pub fn balance(env: Env) -> i128 {
        load_position(&env).balance
    }

    pub fn withdrawn(env: Env) -> i128 {
        load_position(&env).withdrawn
    }

    /// What the owner would receive for withdrawing `amount`, after the fee.
    pub fn quote(env: Env, amount: i128) -> i128 {
        let position = load_position(&env);
        amount - fee_for(&env, &position, amount)
    }

    /// Withdraw `amount` from the vault. Returns the amount paid out after the fee.
    pub fn withdraw(env: Env, amount: i128) -> i128 {
        require_owner(&env, amount);
        let mut position = load_position(&env);
        if amount <= 0 {
            panic_with_error!(&env, Error::BadAmount);
        }
        if amount > position.balance {
            panic_with_error!(&env, Error::Insufficient);
        }
        let paid = amount - fee_for(&env, &position, amount);
        position.balance -= amount;
        position.withdrawn += paid;
        save_position(&env, &position);
        paid
    }

    pub fn version(_env: Env) -> u32 {
        #[cfg(any(
            feature = "v2-compatible",
            feature = "v2-enum-reorder",
            feature = "v2-key-rename",
            feature = "v2-required-field",
            feature = "v2-fee-regression",
            feature = "v2-auth-regression"
        ))]
        return 2;
        #[allow(unreachable_code)]
        1
    }
}

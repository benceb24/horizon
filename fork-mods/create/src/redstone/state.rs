//! Block state helpers for the redstone packages: properties read and set through the state's
//! string (`Host` has no per-property calls; `LevelHost` hooks use `state_property`).

use mod_api::{BlockState, Host};

/// Property `key` of `state` (`facing`), through its string.
pub fn prop(host: &dyn Host, state: BlockState, key: &str) -> Option<String> {
    let s = host.block_state_string(state)?;
    let inner = s.split_once('[')?.1.strip_suffix(']')?;
    inner.split(',').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| v.to_owned())
    })
}

/// `state` with property `key` set to `value` (None for a property it doesn't have).
pub fn with(host: &dyn Host, state: BlockState, key: &str, value: &str) -> Option<BlockState> {
    let s = host.block_state_string(state)?;
    let (name, rest) = s.split_once('[')?;
    let inner = rest.strip_suffix(']')?;
    let mut found = false;
    let props: Vec<String> = inner
        .split(',')
        .map(|kv| match kv.split_once('=') {
            Some((k, _)) if k == key => {
                found = true;
                format!("{k}={value}")
            }
            _ => kv.to_owned(),
        })
        .collect();
    if !found {
        return None;
    }
    host.block_state_id(&format!("{name}[{}]", props.join(",")))
}

/// `with` for a boolean.
pub fn with_bool(host: &dyn Host, state: BlockState, key: &str, value: bool) -> Option<BlockState> {
    with(host, state, key, if value { "true" } else { "false" })
}

/// Property `key` of `state` for a `LevelHost` hook, through `state_string`: the engine's level
/// read inside a nested `signal` (`ReadLevel`) has no `state_property` (ENGINE_REQUESTS R1-1).
pub fn lprop(level: &dyn mod_api::LevelHost, state: BlockState, key: &str) -> Option<String> {
    let s = level.state_string(state)?;
    let inner = s.split_once('[')?.1.strip_suffix(']')?;
    inner.split(',').find_map(|kv| {
        let (k, v) = kv.split_once('=')?;
        (k == key).then(|| v.to_owned())
    })
}


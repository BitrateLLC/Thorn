//! Short-lived server-side state keyed by an unguessable id: sign-in challenges and the
//! like, which must be used once, soon, and need not outlive a restart.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Entries beyond this are refused, so a flood of requests cannot use up memory.
const MAX_ENTRIES: usize = 20_000;

/// 24 random bytes, base64url: 32 characters.
pub fn random_id() -> String {
    use base64::Engine;
    use rand::RngCore;
    let mut bytes = [0u8; 24];
    rand::rng().fill_bytes(&mut bytes);
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}

pub struct TtlStore<V> {
    entries: Arc<Mutex<HashMap<String, (Instant, V)>>>,
}

impl<V> Clone for TtlStore<V> {
    fn clone(&self) -> Self {
        Self {
            entries: self.entries.clone(),
        }
    }
}

impl<V> Default for TtlStore<V> {
    fn default() -> Self {
        Self {
            entries: Arc::new(Mutex::new(HashMap::new())),
        }
    }
}

impl<V> TtlStore<V> {
    /// Keeps `value` for `ttl` under a new random id, or `None` if the store is full.
    pub fn insert(&self, value: V, ttl: Duration) -> Option<String> {
        let id = random_id();
        let now = Instant::now();
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        if entries.len() >= MAX_ENTRIES / 2 {
            entries.retain(|_, (expires, _)| *expires > now);
        }
        if entries.len() >= MAX_ENTRIES {
            return None;
        }
        entries.insert(id.clone(), (now + ttl, value));
        Some(id)
    }

    /// Removes and returns the value for `id`, if it has not expired.
    pub fn take(&self, id: &str) -> Option<V> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let (expires, value) = entries.remove(id)?;
        (expires > Instant::now()).then_some(value)
    }

    /// Changes the value for `id` in place, if it has not expired; `f` decides whether
    /// it stays (`true`) or goes.
    pub fn update<T>(&self, id: &str, f: impl FnOnce(&mut V) -> (bool, T)) -> Option<T> {
        let mut entries = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let (expires, value) = entries.get_mut(id)?;
        if *expires <= Instant::now() {
            entries.remove(id);
            return None;
        }
        let (keep, out) = f(value);
        if !keep {
            entries.remove(id);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_used_once_and_expire() {
        let store = TtlStore::default();
        let id = store.insert(1, Duration::from_secs(60)).unwrap();
        assert_eq!(id.len(), 32);
        assert_eq!(
            store.update(&id, |v| {
                *v += 1;
                (true, *v)
            }),
            Some(2)
        );
        assert_eq!(store.take(&id), Some(2));
        assert_eq!(store.take(&id), None);
        let gone = store.insert(1, Duration::ZERO).unwrap();
        assert_eq!(store.take(&gone), None);
    }
}

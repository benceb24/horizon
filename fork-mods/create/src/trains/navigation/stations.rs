//! `GlobalStation`'s train reservations: `nearestTrain` (the closest train heading there, a weak
//! reference in Create: in memory here too, not saved), `reserveFor`, `cancelReservation`,
//! `trainDeparted`, `getPresentTrain`, `getImminentTrain`.

use std::collections::BTreeMap;
use std::sync::Mutex;

/// Station → (train, its distance to the station when it reserved).
static NEAREST: Mutex<BTreeMap<u128, u128>> = Mutex::new(BTreeMap::new());

/// `reserveFor(train)`: the train takes the station when it is nearer than the one holding it.
/// `distance_of` gives a train's `navigation.distanceToDestination`.
pub fn reserve_for(station: u128, train: u128, distance: f64, distance_of: impl Fn(u128) -> Option<f64>) {
    let mut m = NEAREST.lock().unwrap();
    let take = match m.get(&station) {
        None => true,
        Some(&other) => distance_of(other).is_none_or(|d| d > distance),
    };
    if take {
        m.insert(station, train);
    }
}

/// `cancelReservation(train)` (and `trainDeparted`).
pub fn cancel_reservation(station: u128, train: u128) {
    let mut m = NEAREST.lock().unwrap();
    if m.get(&station) == Some(&train) {
        m.remove(&station);
    }
}

/// `getNearestTrain`.
pub fn nearest(station: u128) -> Option<u128> {
    NEAREST.lock().unwrap().get(&station).copied()
}

/// `getPresentTrain`: the nearest train, when it stands at the station. `station_of` gives a
/// train's current station.
pub fn present(station: u128, station_of: impl Fn(u128) -> Option<u128>) -> Option<u128> {
    nearest(station).filter(|t| station_of(*t) == Some(station))
}

/// `getImminentTrain`: the nearest train standing there, or navigating and at most 30 blocks out.
/// `nav_of` gives a train's (current station, navigating?, distance to its destination).
pub fn imminent(station: u128, nav_of: impl Fn(u128) -> Option<(Option<u128>, bool, f64)>) -> Option<u128> {
    let t = nearest(station)?;
    let (at, active, distance) = nav_of(t)?;
    if at == Some(station) {
        return Some(t);
    }
    if !active || distance > 30.0 {
        return None;
    }
    Some(t)
}

/// Forgets trains that are gone.
pub fn retain(alive: &std::collections::BTreeSet<u128>) {
    NEAREST.lock().unwrap().retain(|_, t| alive.contains(t));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearer_train_takes_the_station() {
        reserve_for(1001, 1, 50.0, |_| Some(50.0));
        reserve_for(1001, 2, 80.0, |t| Some(if t == 1 { 50.0 } else { 80.0 }));
        assert_eq!(nearest(1001), Some(1));
        reserve_for(1001, 2, 20.0, |t| Some(if t == 1 { 50.0 } else { 20.0 }));
        assert_eq!(nearest(1001), Some(2));
        // Present only once it stands there.
        assert_eq!(present(1001, |_| None), None);
        assert_eq!(present(1001, |_| Some(1001)), Some(2));
        cancel_reservation(1001, 1);
        assert_eq!(nearest(1001), Some(2));
        cancel_reservation(1001, 2);
        assert_eq!(nearest(1001), None);
    }
}

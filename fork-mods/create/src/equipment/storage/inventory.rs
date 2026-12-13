//! `ToolboxInventory`'s rules on a plain list of 32 slots: 8 compartments of 4 stacks, each
//! compartment bound to the first item put in it (its filter), stacks settled to the front.
//!
//! Kept free of the host so the rules can be tested: stacks are `Slot`s (an item id with its
//! components as one key, a count and the item's stack size).

pub const COMPARTMENTS: usize = 8;
pub const STACKS_PER_COMPARTMENT: usize = 4;
pub const SLOTS: usize = COMPARTMENTS * STACKS_PER_COMPARTMENT;

/// One stack: what it is (`key`: the item and its components, for `isSameItemSameComponents`),
/// its item id, how many and how many fit (`getMaxStackSize`).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot<T: Clone> {
    pub key: String,
    pub id: String,
    pub count: u32,
    pub max: u32,
    /// What the caller turns back into a stack (the original `ItemStack`).
    pub stack: T,
}

impl<T: Clone> Slot<T> {
    pub fn with_count(&self, count: u32) -> Slot<T> {
        Slot { count, ..self.clone() }
    }
}

/// `ToolboxInventory.canItemsShareCompartment`: two unstackable damageable items of one kind
/// share (their wear differs), two belt connectors share, otherwise the same item with the same
/// components.
pub fn can_share<T: Clone>(a: &Slot<T>, b: &Slot<T>) -> bool {
    if a.max == 1 && b.max == 1 && a.id == b.id {
        return true;
    }
    if a.id == "create:belt_connector" && b.id == "create:belt_connector" {
        return true;
    }
    a.key == b.key
}

/// `ToolboxInventory.settle`: a compartment's stacks are full ones at the front and at most one
/// part stack after them. An unstackable item is moved forward into gaps; a stackable one is
/// poured into the slots again from the front.
pub fn settle<T: Clone>(slots: &mut [Option<Slot<T>>], compartment: usize) -> bool {
    let base = compartment * STACKS_PER_COMPARTMENT;
    let mut total = 0u32;
    let mut valid = true;
    let mut should_be_empty = false;
    let mut sample: Option<Slot<T>> = None;
    for i in 0..STACKS_PER_COMPARTMENT {
        let s = slots[base + i].as_ref();
        total += s.map_or(0, |s| s.count);
        if !should_be_empty {
            should_be_empty = s.is_none_or(|s| s.count != s.max);
        } else if let Some(s) = s {
            valid = false;
            sample = Some(s.clone());
        }
    }
    if valid {
        return false;
    }
    let sample = sample.expect("an invalid compartment has a sample");
    if sample.max <= 1 {
        for i in 0..STACKS_PER_COMPARTMENT {
            if slots[base + i].is_none() {
                for j in i + 1..STACKS_PER_COMPARTMENT {
                    if slots[base + j].is_some() {
                        slots[base + i] = slots[base + j].take();
                        break;
                    }
                }
            }
        }
    } else {
        for i in 0..STACKS_PER_COMPARTMENT {
            let n = total.min(sample.max);
            slots[base + i] = (n > 0).then(|| sample.with_count(n));
            total -= n;
        }
    }
    true
}

/// `isItemValid`: a stack may go in `slot` when the compartment's filter is empty or shares
/// with it (and, in limited mode, only when it has a filter). `other` is what the compartment's
/// other slots hold, so two kinds never meet in one compartment before its filter is set.
pub fn may_place<T: Clone>(filter: Option<&Slot<T>>, stack: &Slot<T>, others: &[Option<&Slot<T>>], limited: bool) -> bool {
    match filter {
        Some(f) => can_share(f, stack),
        None if limited => false,
        None => others.iter().flatten().all(|o| can_share(o, stack)),
    }
}

/// `distributeToCompartment`: put as much of `stack` as fits in a compartment that has a
/// filter, from its last slot to its first; what is left.
pub fn distribute<T: Clone>(
    slots: &mut [Option<Slot<T>>],
    filters: &[Option<Slot<T>>],
    stack: Slot<T>,
    compartment: usize,
) -> u32 {
    let Some(filter) = filters[compartment].as_ref() else { return stack.count };
    if !can_share(filter, &stack) {
        return stack.count;
    }
    let mut left = stack.count;
    for i in (0..STACKS_PER_COMPARTMENT).rev() {
        let slot = &mut slots[compartment * STACKS_PER_COMPARTMENT + i];
        match slot {
            None => {
                let n = left.min(stack.max);
                *slot = Some(stack.with_count(n));
                left -= n;
            }
            Some(s) if s.key == stack.key => {
                let n = left.min(s.max.saturating_sub(s.count));
                s.count += n;
                left -= n;
            }
            _ => {}
        }
        if left == 0 {
            break;
        }
    }
    left
}

/// `takeFromCompartment`: take up to `amount` from a compartment, from its last slot to its
/// first; the stack taken (of the last kind found), or None.
pub fn take<T: Clone>(slots: &mut [Option<Slot<T>>], amount: u32, compartment: usize) -> Option<Slot<T>> {
    if amount == 0 {
        return None;
    }
    let mut remaining = amount;
    let mut last: Option<Slot<T>> = None;
    for i in (0..STACKS_PER_COMPARTMENT).rev() {
        let slot = &mut slots[compartment * STACKS_PER_COMPARTMENT + i];
        if let Some(s) = slot {
            let n = remaining.min(s.count);
            if n > 0 {
                last = Some(s.clone());
                s.count -= n;
                remaining -= n;
                if s.count == 0 {
                    *slot = None;
                }
            }
        }
        if remaining == 0 {
            break;
        }
    }
    last.map(|l| l.with_count(amount - remaining))
}

/// `setStackInSlot`'s filter rule, for every slot: a compartment without a filter takes the
/// first stack in it as its filter. True when a filter changed.
pub fn fill_filters<T: Clone>(slots: &[Option<Slot<T>>], filters: &mut [Option<Slot<T>>]) -> bool {
    let mut changed = false;
    for c in 0..COMPARTMENTS {
        if filters[c].is_some() {
            continue;
        }
        if let Some(s) = (0..STACKS_PER_COMPARTMENT).find_map(|i| slots[c * STACKS_PER_COMPARTMENT + i].as_ref()) {
            filters[c] = Some(s.with_count(1));
            changed = true;
        }
    }
    changed
}

/// The items in a compartment (`totalCountInCompartment`).
pub fn total<T: Clone>(slots: &[Option<Slot<T>>], compartment: usize) -> u32 {
    (0..STACKS_PER_COMPARTMENT)
        .filter_map(|i| slots[compartment * STACKS_PER_COMPARTMENT + i].as_ref())
        .map(|s| s.count)
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(id: &str, count: u32, max: u32) -> Option<Slot<()>> {
        Some(Slot { key: id.into(), id: id.into(), count, max, stack: () })
    }

    #[test]
    fn a_stackable_compartment_is_poured_to_the_front() {
        let mut slots = vec![None; SLOTS];
        slots[0] = s("a", 10, 64);
        slots[3] = s("a", 64, 64);
        assert!(settle(&mut slots, 0));
        assert_eq!(slots[0..4], [s("a", 64, 64), s("a", 10, 64), None, None]);
        assert!(!settle(&mut slots, 0));
    }

    #[test]
    fn unstackable_items_move_into_gaps() {
        let mut slots = vec![None; SLOTS];
        slots[5] = s("pick", 1, 1);
        slots[7] = s("pick", 1, 1);
        assert!(settle(&mut slots, 1));
        assert_eq!(slots[4..8], [s("pick", 1, 1), s("pick", 1, 1), None, None]);
    }

    #[test]
    fn distributing_fills_from_the_back_and_taking_empties_from_the_back() {
        let mut slots = vec![None; SLOTS];
        let filters: Vec<_> = (0..COMPARTMENTS).map(|c| if c == 2 { s("a", 1, 16) } else { None }).collect();
        let left = distribute(&mut slots, &filters, s("a", 40, 16).unwrap(), 2);
        assert_eq!(left, 0);
        assert_eq!(slots[8..12], [None, s("a", 8, 16), s("a", 16, 16), s("a", 16, 16)]);
        let taken = take(&mut slots, 20, 2).unwrap();
        assert_eq!(taken.count, 20);
        assert_eq!(total(&slots, 2), 20);
        // No filter, nothing goes in.
        assert_eq!(distribute(&mut slots, &filters, s("a", 5, 16).unwrap(), 0), 5);
    }

    #[test]
    fn a_compartment_takes_one_kind() {
        let f = s("a", 1, 64);
        assert!(may_place(f.as_ref(), &s("a", 3, 64).unwrap(), &[], false));
        assert!(!may_place(f.as_ref(), &s("b", 3, 64).unwrap(), &[], false));
        let other = s("a", 3, 64);
        assert!(!may_place(None, &s("b", 3, 64).unwrap(), &[other.as_ref()], false));
        assert!(!may_place(None, &s("b", 3, 64).unwrap(), &[], true));
    }
}

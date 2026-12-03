//! Fluid tanks kept in a block entity's saved data, answering the game's `FLUIDS` capability as
//! Create's `SmartFluidTank`s and `CombinedTankWrapper`s answer `IFluidHandler`: each tank its
//! capacity, which sides fill or drain it. A write goes through the block entity's data
//! (`merge_data`), so the transaction it runs in puts it back on an abort.

use mod_api::{
    Compound, FluidResource, FluidStack, Host, LevelRef, ResourceHandler, ServerHost, Tag,
    Transaction,
};

use super::{Pos, from_nbt, to_nbt};

/// What a tank lets through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub fill: bool,
    pub drain: bool,
}

pub const BOTH: Access = Access {
    fill: true,
    drain: true,
};

/// Tanks under `key` in the data of the block entity at `at`.
pub struct NbtTanks {
    pub level: LevelRef,
    pub at: Pos,
    pub key: &'static str,
    pub capacities: Vec<u32>,
    pub access: Vec<Access>,
    /// `CreativeSmartFluidTank`: drains never empty it, fills are voided.
    pub creative: bool,
}

/// The tanks' contents as kept under `key`.
pub fn read(
    host: &dyn Host,
    level: LevelRef,
    at: Pos,
    key: &str,
    n: usize,
) -> Vec<Option<FluidStack>> {
    let data = host
        .block_entity(level, at)
        .and_then(|e| e.data(host))
        .unwrap_or_default();
    read_from(host, &data, key, n)
}

pub fn read_from(host: &dyn Host, data: &Compound, key: &str, n: usize) -> Vec<Option<FluidStack>> {
    let list = match data.get(&key.into()) {
        Some(Tag::List(list)) => list.clone(),
        _ => Vec::new(),
    };
    (0..n).map(|i| from_nbt(host, list.get(i))).collect()
}

pub fn tag(host: &dyn Host, tanks: &[Option<FluidStack>]) -> Tag {
    Tag::List(
        tanks
            .iter()
            .map(|t| match t {
                Some(s) if s.amount > 0 => to_nbt(host, s),
                _ => Tag::Compound(Compound::new()),
            })
            .collect(),
    )
}

/// Store the tanks under `key`; true when the block entity took it.
pub fn write(
    host: &mut dyn ServerHost,
    level: LevelRef,
    at: Pos,
    key: &str,
    tanks: &[Option<FluidStack>],
) -> bool {
    let Some(entity) = host.block_entity(level, at) else {
        return false;
    };
    let mut data = Compound::new();
    data.insert(key.into(), tag(&*host, tanks));
    entity.merge_data(host, data).is_ok()
}

impl NbtTanks {
    fn tanks(&self, host: &dyn Host) -> Vec<Option<FluidStack>> {
        read(host, self.level, self.at, self.key, self.capacities.len())
    }
}

impl ResourceHandler<FluidResource> for NbtTanks {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        self.capacities.len()
    }

    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<FluidResource> {
        self.tanks(&*host)
            .get(index)
            .cloned()
            .flatten()
            .map(|s| FluidResource::of(&s))
    }

    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.tanks(&*host)
            .get(index)
            .cloned()
            .flatten()
            .map_or(0, |s| s.amount)
    }

    fn capacity(&self, _host: &mut dyn ServerHost, index: usize, _resource: &FluidResource) -> u32 {
        self.capacities.get(index).copied().unwrap_or(0)
    }

    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if !self.access.get(index).is_some_and(|a| a.fill) {
            return 0;
        }
        let mut tanks = self.tanks(&*host);
        let cap = self.capacities[index];
        let went = match &tanks[index] {
            None => amount.min(cap),
            Some(s) if resource.matches(s) => amount.min(cap.saturating_sub(s.amount)),
            Some(_) => 0,
        };
        if self.creative {
            // Voided, as `CreativeSmartFluidTank.fill`; an empty one takes the fluid's kind.
            if tanks[index].is_none() {
                tanks[index] = Some(resource.to_stack(cap));
                write(host, self.level, self.at, self.key, &tanks);
            }
            return amount;
        }
        if went == 0 {
            return 0;
        }
        let new = tanks[index].as_ref().map_or(0, |s| s.amount) + went;
        tanks[index] = Some(resource.to_stack(new));
        if write(host, self.level, self.at, self.key, &tanks) {
            went
        } else {
            0
        }
    }

    /// Into the tank already holding the fluid, else an empty one when none holds it
    /// (`SmartFluidTankBehaviour` enforcing variety; one tank is the same rule).
    fn insert_any(
        &self,
        host: &mut dyn ServerHost,
        tx: &Transaction,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        let tanks = self.tanks(&*host);
        let fillable = |i: &usize| self.access[*i].fill;
        let target = (0..tanks.len())
            .filter(fillable)
            .find(|&i| tanks[i].as_ref().is_some_and(|t| resource.matches(t)))
            .or_else(|| {
                (0..tanks.len())
                    .filter(fillable)
                    .find(|&i| tanks[i].is_none())
            });
        match target {
            Some(i) => self.insert(host, tx, i, resource, amount),
            None => 0,
        }
    }

    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &FluidResource,
        amount: u32,
    ) -> u32 {
        if !self.access.get(index).is_some_and(|a| a.drain) {
            return 0;
        }
        let mut tanks = self.tanks(&*host);
        let Some(held) = tanks[index].clone() else {
            return 0;
        };
        if !resource.matches(&held) {
            return 0;
        }
        let took = amount.min(held.amount);
        if self.creative {
            return took;
        }
        tanks[index] = (held.amount > took).then(|| held.with_amount(held.amount - took));
        if write(host, self.level, self.at, self.key, &tanks) {
            took
        } else {
            0
        }
    }
}

//! The inventories a contraption carries (`MountedStorageManager`): chests, barrels, shulker
//! boxes, dispensers, droppers and hoppers, read and written in the structure's carried block
//! entity data (`structure_blocks`, `set_structure_block_entity`). `ContraptionItems` is all of
//! them as one handler (`getAllItems`, a combined handler in their order), what a portable
//! storage interface hands out; `open` shows one of them to a player as Create's mounted
//! storage menu does.
//!
//! A cart contraption riding a chest minecart also has the cart's chest, after its own
//! inventories (`MountedContraption.addExtraInventories`, `MountedStorageManager.attachExternal`).

use mod_api::{
    Compound, EntityRef, EntityUuid, ItemResource, ItemStack, MovingStructureId, MovingStructureInfo, ResourceHandler,
    ServerHost, Tag, Transaction,
};

use crate::kinetics::world::get_i32;

/// How many slots a carried inventory of block `id` has, if Create mounts it.
pub fn slots_of(id: &str) -> Option<usize> {
    let path = id.strip_prefix("minecraft:")?;
    Some(match path {
        "chest" | "trapped_chest" | "barrel" => 27,
        p if p.ends_with("shulker_box") => 27,
        "dispenser" | "dropper" => 9,
        "hopper" => 5,
        _ => return None,
    })
}

/// One carried inventory: its slots as its `Items` list holds them, and the list's entries
/// that aren't slots of it (kept as they are).
pub struct Mounted {
    pub local: [i32; 3],
    pub block: String,
    pub data: Compound,
    pub slots: Vec<Option<ItemStack>>,
    others: Vec<Tag>,
}

impl Mounted {
    /// Writes the slots back into the structure.
    pub fn save(&mut self, host: &mut dyn ServerHost, sid: MovingStructureId) -> bool {
        let mut list = self.others.clone();
        for (i, s) in self.slots.iter().enumerate() {
            if let Some(s) = s
                && let Some(mut c) = s.to_nbt(&*host)
            {
                c.insert("Slot".into(), Tag::Byte(i as i8));
                list.push(Tag::Compound(c));
            }
        }
        self.data.insert("Items".into(), Tag::List(list.into()));
        host.set_structure_block_entity(sid, self.local, Some(self.data.clone()))
            .is_ok()
    }
}

/// The inventories at `locals` (in that order) structure `sid` carries.
pub fn mounted(host: &dyn ServerHost, sid: MovingStructureId, locals: &[[i32; 3]]) -> Vec<Mounted> {
    let Some(blocks) = host.structure_blocks(sid) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for local in locals {
        let Some(b) = blocks.iter().find(|b| b.pos == *local) else {
            continue;
        };
        let name = host.block_state_string(b.state).unwrap_or_default();
        let block = name.split('[').next().unwrap_or("").to_owned();
        let Some(size) = slots_of(&block) else {
            continue;
        };
        let data = b.nbt.clone().unwrap_or_default();
        let mut slots: Vec<Option<ItemStack>> = vec![None; size];
        let mut others = Vec::new();
        if let Some(Tag::List(list)) = data.get(&"Items".into()) {
            for t in list.iter() {
                let Tag::Compound(c) = t else { continue };
                let slot = get_i32(c, "Slot");
                match ItemStack::from_nbt(host, c) {
                    Some(s) if (0..size as i32).contains(&slot) => slots[slot as usize] = Some(s),
                    _ => others.push(t.clone()),
                }
            }
        }
        out.push(Mounted {
            local: *local,
            block,
            data,
            slots,
            others,
        });
    }
    out
}

/// The carried inventories' local positions kept in a structure's own data (`Storage`), so
/// what reaches a structure without its controller (an interface, a player) finds them.
pub fn locals_of(data: &Compound) -> Vec<[i32; 3]> {
    match data.get(&"Storage".into()) {
        Some(Tag::List(l)) => l
            .iter()
            .filter_map(|t| match t {
                Tag::IntArray(v) if v.len() == 3 => Some([v[0], v[1], v[2]]),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// `MountedStorageManager.getAllItems`: every carried inventory as one handler, then the chest
/// of the cart a cart contraption rides (`cart`), if it has one.
pub struct ContraptionItems {
    pub sid: MovingStructureId,
    pub locals: Vec<[i32; 3]>,
    pub cart: Option<EntityRef>,
}

/// The cart a cart contraption rides (its items are asked for when used: only a container cart,
/// a chest minecart, has any).
pub fn cart_of(host: &dyn ServerHost, info: &MovingStructureInfo) -> Option<EntityRef> {
    if info.kind != super::cart::KIND {
        return None;
    }
    let uuid = super::cart::uuid_of(&info.data)?;
    host.entity_by_uuid(EntityUuid(uuid))
}

impl ContraptionItems {
    /// Every inventory structure `info` carries, and its cart's chest.
    pub fn of(host: &dyn ServerHost, info: &MovingStructureInfo) -> ContraptionItems {
        ContraptionItems {
            sid: info.id,
            locals: locals_of(&info.data),
            cart: cart_of(host, info),
        }
    }

    fn carried(&self, host: &dyn ServerHost) -> usize {
        mounted(host, self.sid, &self.locals).iter().map(|m| m.slots.len()).sum()
    }

    /// The cart chest's handler and the index into it, for an index past the carried slots.
    fn in_cart(
        &self,
        host: &mut dyn ServerHost,
        index: usize,
    ) -> Option<(mod_api::Capability<dyn ResourceHandler<ItemResource>>, usize)> {
        let cart = self.cart?;
        let carried = self.carried(&*host);
        let i = index.checked_sub(carried)?;
        Some((cart.capability(host, &mod_api::ENTITY_ITEMS, ())?, i))
    }

    fn find(&self, host: &dyn ServerHost, index: usize) -> Option<(Mounted, usize)> {
        let mut i = index;
        for m in mounted(host, self.sid, &self.locals) {
            if i < m.slots.len() {
                return Some((m, i));
            }
            i -= m.slots.len();
        }
        None
    }

    fn slot(&self, host: &dyn ServerHost, index: usize) -> Option<ItemStack> {
        let (m, i) = self.find(host, index)?;
        m.slots[i].clone()
    }

    fn set(&self, host: &mut dyn ServerHost, index: usize, stack: Option<ItemStack>) -> bool {
        let Some((mut m, i)) = self.find(&*host, index) else {
            return false;
        };
        m.slots[i] = stack;
        m.save(host, self.sid)
    }
}

impl ResourceHandler<ItemResource> for ContraptionItems {
    fn size(&self, host: &mut dyn ServerHost) -> usize {
        let cart = match self.cart.and_then(|c| c.capability(host, &mod_api::ENTITY_ITEMS, ())) {
            Some(h) => h.size(host),
            None => 0,
        };
        self.carried(&*host) + cart
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        if let Some((h, i)) = self.in_cart(host, index) {
            return h.resource(host, i);
        }
        self.slot(&*host, index).map(|s| ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        if let Some((h, i)) = self.in_cart(host, index) {
            return h.amount(host, i);
        }
        self.slot(&*host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, index: usize, resource: &ItemResource) -> u32 {
        if let Some((h, i)) = self.in_cart(host, index) {
            return h.capacity(host, i, resource);
        }
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn insert(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if let Some((h, i)) = self.in_cart(host, index) {
            return h.insert(host, _tx, i, resource, amount);
        }
        let cap = self.capacity(host, index, resource);
        let (count, went) = match self.slot(&*host, index) {
            None => (0, amount.min(cap)),
            Some(s) if resource.matches(&s) => (s.count(), amount.min(cap.saturating_sub(s.count()))),
            Some(_) => return 0,
        };
        if went == 0 {
            return 0;
        }
        let Some(stack) = resource.to_stack(count + went) else {
            return 0;
        };
        if !self.set(host, index, Some(stack)) {
            return 0;
        }
        went
    }
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        if let Some((h, i)) = self.in_cart(host, index) {
            return h.extract(host, _tx, i, resource, amount);
        }
        let Some(have) = self.slot(&*host, index) else {
            return 0;
        };
        if !resource.matches(&have) {
            return 0;
        }
        let took = amount.min(have.count());
        let rest = (have.count() > took)
            .then(|| resource.to_stack(have.count() - took))
            .flatten();
        if !self.set(host, index, rest) {
            return 0;
        }
        took
    }
}

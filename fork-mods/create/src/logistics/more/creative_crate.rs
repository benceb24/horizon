//! The creative crate (`CreativeCrateBlockEntity`, `BottomlessItemHandler`): a filter slot on
//! top whose item it supplies without end, and a void for everything put in.

use mod_api::{
    BlockEntityPart, BlockEntitySubmitEvent, BlockEntityUpdateTagEvent, BlockPart, ClientHost, Compound, Host,
    ItemResource, ItemStack, LevelRef, ResourceHandler, ServerHost, Transaction,
};

use crate::kinetics::geometry::Dir;
use crate::logistics::filter;
use crate::logistics::value_box::{Board, Found, Kind, Offset};

pub const ID: &str = "create:creative_crate";

/// The crate's block entity: it keeps the filter and shows it.
pub struct CrateEntity;

#[mod_api::horizon_part]
impl BlockPart for CrateEntity {}

#[mod_api::horizon_part]
impl BlockEntityPart for CrateEntity {
    fn block_entity_update_tag(&self, event: &mut BlockEntityUpdateTagEvent<'_>) -> Option<Compound> {
        let mut tag = Compound::new();
        if let Some(v) = event.entity.nbt.get(&filter::FILTER.into()) {
            tag.insert(filter::FILTER.into(), v.clone());
        }
        Some(tag)
    }

    fn block_entity_submit(&self, host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
        crate::render_logistics::draw_filters(host, event);
        event.draw.keep();
    }
}

/// `BottomlessItemHandler`: slot 0 is the filter item at its stack size, slot 1 is always empty.
pub struct Bottomless {
    pub level: LevelRef,
    pub pos: [i32; 3],
}

impl Bottomless {
    /// The filter's item, if the crate has one.
    fn supplied(&self, host: &dyn Host) -> Option<ItemStack> {
        let data = host.block_entity(self.level, self.pos)?.data(host)?;
        ItemStack::from_nbt(host, &filter::of_nbt(&data)?)
    }

    fn slot(&self, host: &dyn Host, index: usize) -> Option<ItemStack> {
        if index != 0 {
            return None;
        }
        let mut stack = self.supplied(host)?;
        let max = host.max_stack_size(stack.item()).unwrap_or(64);
        let _ = stack.set_count(max);
        Some(stack)
    }
}

impl ResourceHandler<ItemResource> for Bottomless {
    fn size(&self, _host: &mut dyn ServerHost) -> usize {
        2
    }
    fn resource(&self, host: &mut dyn ServerHost, index: usize) -> Option<ItemResource> {
        self.slot(&*host, index).map(|s| ItemResource::of(&s))
    }
    fn amount(&self, host: &mut dyn ServerHost, index: usize) -> u32 {
        self.slot(&*host, index).map_or(0, |s| s.count())
    }
    fn capacity(&self, host: &mut dyn ServerHost, _index: usize, resource: &ItemResource) -> u32 {
        host.max_stack_size(resource.item()).unwrap_or(64)
    }
    fn is_valid(&self, _host: &mut dyn ServerHost, _index: usize, _resource: &ItemResource) -> bool {
        true
    }
    /// `insertItem` returns nothing back: whatever goes in is gone.
    fn insert(
        &self,
        _host: &mut dyn ServerHost,
        _tx: &Transaction,
        _index: usize,
        _resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        amount
    }
    /// `extractItem`: up to a stack of the filter's item, from slot 0, without end.
    fn extract(
        &self,
        host: &mut dyn ServerHost,
        _tx: &Transaction,
        index: usize,
        resource: &ItemResource,
        amount: u32,
    ) -> u32 {
        match self.slot(&*host, index) {
            Some(s) if resource.matches(&s) => amount.min(s.count()),
            _ => 0,
        }
    }
}

/// The filter slot (`createFilter`'s transform): (0.5, 0.84375, 0.5), seen from the top.
pub fn slot(_host: &dyn Host, _level: LevelRef, _pos: [i32; 3], _which: u8, side: Dir) -> Offset {
    (side == Dir::Up).then_some([0.5, 0.84375, 0.5])
}

pub static KINDS: [Kind; 1] = [Kind::Filter];

/// The crate's filter takes no amount; this board is never opened.
pub fn board(_host: &dyn Host, _found: Found, _nbt: Option<&Compound>) -> Board {
    Board {
        title: "create.logistics.creative_crate.supply",
        rows: Vec::new(),
        max: 1,
        milestone: 1,
        options: &[],
        icons: [0.0, 0.0],
    }
}

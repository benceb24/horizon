//! `TableClothRenderer`: the items on a cloth (a shop's first four ordered stacks), the price
//! tag partial of a shop, and the price item in its slot (`FilteringRenderer`).

use mod_api::{BlockEntityDrawContext, BlockEntitySubmitEvent, ClientHost, ItemDisplayContext, ItemStack, TerrainModelOptions};

use super::cloth::{self, Cloth};
use crate::features::Part;
use crate::kinetics::geometry::Dir;

pub const PRICE_SIDE: &str = "table_cloth_price_side";
pub const PRICE_TOP: &str = "table_cloth_price_top";

pub const PARTS: &[Part] = &[
    (PRICE_SIDE, "create:block/table_cloth/price_tag_side", Dir::Up),
    (PRICE_TOP, "create:block/table_cloth/price_tag_top", Dir::Up),
    (super::postbox::FLAG_PART, "create:block/package_postbox/flag", Dir::Up),
];

const Y: [f32; 3] = [0.0, 1.0, 0.0];
const X: [f32; 3] = [1.0, 0.0, 0.0];
const CENTRE: [f32; 3] = [0.5, 0.5, 0.5];

fn is_block_item(host: &dyn ClientHost, stack: &ItemStack) -> bool {
    host.item_block(stack.item()).is_some()
}

/// `DepotRenderer.renderItem` for one item: flat, a block item standing.
fn lying(draw: &mut dyn BlockEntityDrawContext, stack: &ItemStack, block_item: bool) {
    draw.push();
    draw.scale([0.5, 0.5, 0.5]);
    if !block_item {
        draw.translate([0.0, -3.0 / 16.0, 0.0]);
        draw.rotate_about(X, 90.0, [0.0; 3]);
    }
    draw.item(stack, ItemDisplayContext::Fixed, None, 0);
    draw.pop();
}

pub fn draw(host: &dyn ClientHost, event: &mut BlockEntitySubmitEvent<'_>) {
    let Some(level) = host.level(host.dimension()) else { return };
    let pos = event.pos;
    let nbt = &event.entity.nbt;
    let c = Cloth::load(host, nbt);
    let facing = c.facing_dir();
    let rot = 180.0 - cloth::yrot(facing);
    let shop = c.is_shop();
    let occluded = cloth::side_occluded(host, level, pos, facing);
    let draw = &mut *event.draw;
    if shop
        && let Some(model) = crate::features::shared().models.get(if occluded { PRICE_TOP } else { PRICE_SIDE }, Dir::Up)
    {
        draw.push();
        draw.rotate_about(Y, rot, CENTRE);
        let _ = draw.terrain_model(model, TerrainModelOptions::default());
        draw.pop();
    }
    // `getItemsForRender`.
    let stacks: Vec<ItemStack> = if shop {
        c.request.as_ref().map(|r| r.order.stacks.iter().take(4).map(|b| b.stack.clone()).collect()).unwrap_or_default()
    } else {
        c.items.iter().filter_map(|s| ItemStack::from_nbt(host, s)).collect()
    };
    let n = stacks.len();
    draw.push();
    draw.rotate_about(Y, rot, CENTRE);
    for (i, stack) in stacks.iter().enumerate() {
        draw.push();
        draw.translate([0.5, 0.1875, 0.5]);
        if n > 1 {
            let a = i as f32 * (360.0 / n as f32);
            draw.rotate_about(Y, a + 45.0, [0.0; 3]);
            draw.translate([0.0, if i % 2 == 0 { -0.005 } else { 0.0 }, 0.3125]);
            draw.rotate_about(Y, -a - 45.0, [0.0; 3]);
        }
        let block_item = is_block_item(host, stack);
        if !block_item {
            draw.rotate_about(Y, -rot + 180.0, [0.0; 3]);
        }
        lying(draw, stack, block_item);
        draw.pop();
    }
    draw.pop();
    // The price tag's filter (`ValueBoxRenderer.renderItemIntoValueBox`).
    if shop && let Some(price) = cloth::payment_item(host, nbt) {
        let o = cloth::price_slot(&c, occluded);
        draw.push();
        // Known gap: in game this item doesn't show on the top tag (it does when lifted well
        // above it, from some views only); kept as Create draws it.
        draw.translate([o[0] as f32, o[1] as f32, o[2] as f32]);
        draw.rotate_about(Y, 180.0 - cloth::yrot(facing), [0.0; 3]);
        draw.rotate_about(X, if occluded { 90.0 } else { 0.0 }, [0.0; 3]);
        draw.scale([0.5, 0.5, 0.5]);
        let block_item = is_block_item(host, &price);
        let s = if block_item { 1.0 } else { 0.5 } + 1.0 / 64.0;
        draw.scale([s, s, s]);
        if !block_item {
            draw.translate([0.0, 0.0, -0.15]);
        }
        draw.item(&price, ItemDisplayContext::Fixed, None, 0);
        draw.pop();
    }
}

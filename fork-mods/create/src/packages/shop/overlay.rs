//! The trade overlay a player sees looking at a shop (`TableClothOverlayRenderer.tick`,
//! `BlueprintOverlayRenderer.displayClothShop` and `renderOverlay`): over the hotbar, the
//! "trade" plate, the price (the payment item times its count) in a slot, an arrow and the
//! shop's order in slots. The slots light up while the network still has the order in stock
//! after what the held shopping list already buys from it, the arrow turns red when the shop
//! has no price or nothing in stock, and a held list's purchases at this shop show beside the
//! plate. Not while aiming at the price tag or holding a clipboard. Not ported: hiding it in spectator mode.
//!
//! The stock comes from the ticker's client snapshot (`getLastClientsideStockSnapshotAsSummary`,
//! asked again once it is 15 ticks old). Not ported: the order items' cycling tooltips.

use std::sync::Mutex;

use mod_api::{ClientHost, Hand, ItemStack, LivingRef};

use super::cloth::{self, Cloth};
use super::list::ShoppingList;
use crate::packages::ticker::request as stock;
use crate::ui::textures as tx;

/// What the overlay shows this tick (built in the client tick, drawn in the HUD hook).
struct Shown {
    price: Option<ItemStack>,
    results: Vec<ItemStack>,
    stock: i32,
    purchases: i32,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

/// `TableClothOverlayRenderer.tick`.
pub fn client_tick(host: &mut dyn ClientHost) {
    let shown = build(host);
    *SHOWN.lock().unwrap() = shown;
}

fn build(host: &mut dyn ClientHost) -> Option<Shown> {
    let Some(mod_api::CrosshairTarget::Block { pos, hit, .. }) = host.crosshair_target() else {
        return None;
    };
    let pos = [pos.x, pos.y, pos.z];
    let level = host.level(host.dimension())?;
    if !cloth::is_cloth(&*host, level, pos) {
        return None;
    }
    let data = host.block_entity(level, pos)?.data(&*host)?;
    let c = Cloth::load(&*host, &data);
    if !c.is_shop() {
        return None;
    }
    let held = host
        .local_player()
        .and_then(|p| LivingRef::new(p.entity()).hand_item(&*host, Hand::Main));
    if held.as_ref().is_some_and(|s| s.item().id(&*host) == "create:clipboard") {
        return None;
    }
    // `targetsPriceTag`: the price tag's box takes the look instead.
    let occluded = cloth::side_occluded_of(&*host, level, pos, c.facing_dir(), &data);
    let tag = cloth::price_slot(&c, occluded);
    let at = [0, 1, 2].map(|i| hit.point[i] - f64::from(pos[i]) - tag[i]);
    if at.iter().all(|d| d.abs() < 0.17) {
        return None;
    }
    let list = held.as_ref().and_then(ShoppingList::read);
    let purchases = list.as_ref().map_or(0, |l| {
        l.purchases.iter().filter(|(_, p)| *p == pos).map(|(n, _)| *n).sum()
    });
    let stock = match c.ticker_pos(pos).and_then(|t| stock::cached_stock(host, t)) {
        None => 0,
        Some(summary) => {
            let modifier = list.as_ref().map(|l| l.bake(&*host, level, Some(pos)).0).unwrap_or_default();
            let mut smallest = i32::MAX;
            for b in c.request.iter().flat_map(|r| r.order.stacks.iter()) {
                if b.count > 0 {
                    let have = summary.iter().filter(|e| crate::packages::boxes::summary::same(&e.stack, &b.stack)).map(|e| e.count).sum::<i32>();
                    smallest = smallest.min((have - modifier.count_of(&b.stack)) / b.count);
                }
            }
            smallest
        }
    };
    let price = cloth::payment_item(&*host, &data).map(|mut s| {
        let _ = s.set_count(cloth::payment_amount(&*host, &data).max(1) as u32);
        s
    });
    let results = c
        .request
        .iter()
        .flat_map(|r| r.order.stacks.iter())
        .map(|b| {
            let mut s = b.stack.clone();
            let _ = s.set_count(b.count.max(1) as u32);
            s
        })
        .collect();
    Some(Shown { price, results, stock, purchases })
}

/// `renderItemDecorations` with the stack's own count (white, bottom right, over 1).
fn stack_with_count(draw: &mut dyn mod_api::DrawContext, stack: &ItemStack, at: [f32; 2]) {
    let _ = draw.item_stack(stack, at, 16.0);
    if stack.count() > 1 {
        let n = stack.count().to_string();
        let w = draw.text_width(&n);
        draw.text(&n, [at[0] + 17.0 - w, at[1] + 9.0], 0xFFFF_FFFF, true);
    }
}

/// `BlueprintOverlayRenderer.renderOverlay` for a shop (`shopContext`, not a checkout).
pub fn render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden || host.mod_screen().is_some() || host.current_screen().is_some() {
        return;
    }
    let guard = SHOWN.lock().unwrap();
    let Some(s) = guard.as_ref() else { return };
    let draw = &mut *event.batch;
    let [gw, gh] = draw.size();
    let invalid = s.price.is_none() || s.stock == 0;
    let in_stock = !invalid && s.stock > s.purchases;
    let w = 21.0 + 21.0 * s.results.len() as f32 + 30.0;
    let mut x = ((gw - w) / 2.0).floor();
    let y = (gh - 100.0).floor();
    // `TooltipRenderUtil.renderTooltipBackground` in 0x55000000, no border.
    let bg = 0x5500_0000;
    let (bx, by, bw, bh) = (x - 2.0, y + 1.0, w + 4.0, 19.0);
    draw.fill([bx, by - 1.0, bw, 1.0], bg);
    draw.fill([bx, by + bh, bw, 1.0], bg);
    draw.fill([bx, by, bw, bh], bg);
    draw.fill([bx - 1.0, by, 1.0, bh], bg);
    draw.fill([bx + bw, by, 1.0, bh], bg);
    tx::TRADE_OVERLAY.draw(draw, [(gw / 2.0).floor() - 48.0, y - 19.0]);
    if s.purchases > 0 {
        if let Some(list) = crate::processing::items::stack_of(host, super::list::ITEM, 1) {
            let _ = draw.item_stack(&list, [(gw / 2.0).floor() + 20.0, y - 20.0], 16.0);
        }
        draw.text(&format!("x{}", s.purchases), [(gw / 2.0).floor() + 36.0, y - 16.0], 0xFFEE_EEEE, true);
    }
    // The price.
    let active = s.price.is_some() && s.stock > s.purchases;
    if active { tx::HOTSLOT_ACTIVE } else { tx::HOTSLOT }.draw(draw, [x, y]);
    if let Some(p) = &s.price {
        stack_with_count(draw, p, [x + 3.0, y + 3.0]);
    }
    x += 21.0 + 5.0;
    if invalid {
        tx::HOTSLOT_ARROW_BAD.draw(draw, [x, y + 4.0]);
    } else {
        tx::HOTSLOT_ARROW.draw(draw, [x, y + 4.0]);
    }
    x += 25.0;
    if s.results.is_empty() {
        tx::HOTSLOT.draw(draw, [x, y]);
        if let Some(b) = crate::processing::items::stack_of(host, "minecraft:barrier", 1) {
            let _ = draw.item_stack(&b, [x + 3.0, y + 3.0], 16.0);
        }
    }
    for r in &s.results {
        if in_stock { tx::HOTSLOT_ACTIVE } else { tx::HOTSLOT }.draw(draw, [x, y]);
        stack_with_count(draw, r, [x + 3.0, y + 3.0]);
        x += 21.0;
    }
}

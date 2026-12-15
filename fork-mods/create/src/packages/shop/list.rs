//! Shopping lists (`ShoppingListItem`), a shop's click (`TableClothBlockEntity.useShop`,
//! `getStockLevelForTrade`) and the stock keeper's side of the trade
//! (`StockTickerInteractionHandler.interactWithShop`).
//!
//! Components, Create's codecs: `create:shopping_list` = `{purchases: [{first: count, second:
//! [x, y, z]}], shop_owner: uuid, shop_network: uuid}`; `create:shopping_list_address` = the
//! address the order goes to.

use mod_api::{Compound, Hand, Host, ItemStack, LevelRef, LivingRef, PlayerRef, ServerHost, Tag, Text};

use super::cloth::{self, Cloth};
use crate::packages::boxes::summary::{Big, Summary};
use crate::packages::network::order::{component, set_component, Order};
use crate::packages::network::{self, logistics};
use crate::packages::ticker::entity as ticker;

pub const ITEM: &str = "create:shopping_list";
pub const LIST: &str = "create:shopping_list";
pub const ADDRESS: &str = "create:shopping_list_address";
pub const COMPONENTS: [&str; 2] = [LIST, ADDRESS];

/// `ShoppingList`.
#[derive(Clone, Debug, PartialEq)]
pub struct ShoppingList {
    /// `purchases`: how many of each cloth's order, by the cloth's position.
    pub purchases: Vec<(i32, [i32; 3])>,
    pub owner: u128,
    pub network: u128,
}

impl ShoppingList {
    pub fn read(stack: &ItemStack) -> Option<ShoppingList> {
        let Some(Tag::Compound(c)) = component(stack, LIST) else { return None };
        let purchases = match c.get(&"purchases".into()) {
            Some(Tag::List(l)) => l
                .iter()
                .filter_map(|t| {
                    let Tag::Compound(e) = t else { return None };
                    let n = match e.get(&"first".into()) {
                        Some(Tag::Int(n)) => *n,
                        _ => return None,
                    };
                    match e.get(&"second".into()) {
                        Some(Tag::IntArray(v)) if v.len() == 3 => Some((n, [v[0], v[1], v[2]])),
                        _ => None,
                    }
                })
                .collect(),
            _ => Vec::new(),
        };
        Some(ShoppingList {
            purchases,
            owner: logistics::uuid_of(c.get(&"shop_owner".into()))?,
            network: logistics::uuid_of(c.get(&"shop_network".into()))?,
        })
    }

    pub fn tag(&self) -> Tag {
        let mut c = Compound::new();
        let list = self
            .purchases
            .iter()
            .map(|(n, p)| {
                let mut e = Compound::new();
                e.insert("first".into(), Tag::Int(*n));
                e.insert("second".into(), Tag::IntArray(p.to_vec()));
                Tag::Compound(e)
            })
            .collect();
        c.insert("purchases".into(), Tag::List(list));
        c.insert("shop_owner".into(), logistics::uuid_tag(self.owner));
        c.insert("shop_network".into(), logistics::uuid_tag(self.network));
        Tag::Compound(c)
    }

    /// `getPurchases(clothPos)`.
    pub fn purchases_of(&self, cloth: [i32; 3]) -> i32 {
        self.purchases.iter().find(|(_, p)| *p == cloth).map_or(0, |(n, _)| *n)
    }

    /// `Mutable.addPurchases`.
    pub fn add(&mut self, cloth: [i32; 3], amount: i32) {
        match self.purchases.iter_mut().find(|(_, p)| *p == cloth) {
            Some((n, _)) => *n += amount,
            None => self.purchases.push((amount, cloth)),
        }
    }

    /// `bakeEntries`: (what is bought, what it costs), from the cloths still there.
    pub fn bake(&self, host: &dyn Host, level: LevelRef, ignore: Option<[i32; 3]>) -> (Summary, Summary) {
        let mut output = Summary::default();
        let mut input = Summary::default();
        for (n, pos) in &self.purchases {
            if ignore == Some(*pos) {
                continue;
            }
            let Some((c, data)) = cloth::load(host, level, *pos) else { continue };
            if let Some(pay) = cloth::payment_item(host, &data) {
                input.add(host, &pay, cloth::payment_amount(host, &data) * n);
            }
            if let Some(r) = &c.request {
                for b in &r.order.stacks {
                    output.add(host, &b.stack, b.count * n);
                }
            }
        }
        (output, input)
    }
}

pub fn address(stack: &ItemStack) -> String {
    match component(stack, ADDRESS) {
        Some(Tag::String(s)) => s.to_string_lossy(),
        _ => String::new(),
    }
}

/// `saveList`.
pub fn save(stack: &mut ItemStack, list: &ShoppingList, address: &str) {
    set_component(stack, LIST, Some(list.tag()));
    set_component(stack, ADDRESS, Some(Tag::String(address.into())));
}

pub fn is_list(host: &dyn Host, stack: &ItemStack) -> bool {
    stack.item().id(host) == ITEM
}

/// `getStacksByCount`: most first.
fn by_count(s: &Summary) -> Vec<Big> {
    let mut v: Vec<Big> = s.entries.iter().filter(|b| b.count > 0).cloned().collect();
    v.sort_by(|a, b| b.count.cmp(&a.count));
    v
}

fn red(key: &str) -> Text {
    crate::ui::colored(crate::ui::lang(key), 0xFF5555, false)
}

fn deny(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3]) {
    crate::fx::play_at_block(host, level, crate::fx::sounds::DENY, pos, 0.5, 1.0);
}

/// The ticker's network, when a keeper is there.
fn keeper_network(host: &dyn ServerHost, level: LevelRef, ticker_pos: [i32; 3]) -> Option<u128> {
    let t = ticker::load(host, level, ticker_pos)?;
    ticker::keeper(host, level, ticker_pos)?;
    t.freq
}

/// `getStockLevelForTrade` on the server: how many more times the cloth's order fits in the
/// network's stock, after what `other` already buys.
pub fn stock_level(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], c: &Cloth, other: Option<&ShoppingList>) -> i32 {
    let Some(tp) = c.ticker_pos(pos) else { return 0 };
    let Some(t) = ticker::load(&*host, level, tp) else { return 0 };
    let Some(freq) = t.freq else { return 0 };
    let stock = network::summary(host, freq, false).summary;
    let modifier = other.map(|l| l.bake(&*host, level, Some(pos)).0).unwrap_or_default();
    let mut smallest = i32::MAX;
    if let Some(r) = &c.request {
        for b in &r.order.stacks {
            if b.count > 0 {
                smallest = smallest.min((stock.count_of(&b.stack) - modifier.count_of(&b.stack)) / b.count);
            }
        }
    }
    smallest
}

/// `useShop`: the click writes (or adds to) the player's shopping list for this shop.
pub fn use_shop(host: &mut dyn ServerHost, level: LevelRef, pos: [i32; 3], player: PlayerRef) {
    let Some((c, data)) = cloth::load(&*host, level, pos) else { return };
    let living = LivingRef::new(player.entity());
    let in_hand = living.hand_item(&*host, Hand::Main);
    let mut prev: Option<ItemStack> = None;
    let mut add_onto = false;
    // Lists in the hotbar are taken (the last one found wins).
    let slots = player.inventory_slots(&*host).unwrap_or_default();
    for (i, s) in slots {
        if i < 9 && is_list(&*host, &s) {
            prev = Some(s);
            add_onto = true;
            let _ = player.set_inventory_slot(host, i, None);
        }
    }
    if let Some(h) = in_hand.as_ref().filter(|h| is_list(&*host, h)) {
        prev = Some(h.clone());
        add_onto = true;
    }
    let in_hand = living.hand_item(&*host, Hand::Main);
    if in_hand.is_some() && !add_onto {
        let _ = player.action_bar(host, crate::ui::lang("stock_keeper.shopping_list_empty_hand"));
        deny(host, level, pos);
        return;
    }
    if cloth::payment_item(&*host, &data).is_none() {
        let _ = player.action_bar(host, crate::ui::lang("stock_keeper.no_price_set"));
        deny(host, level, pos);
        // A list taken from the hotbar is lost here, as in Create.
        return;
    }
    let ticker_id = c.ticker_pos(pos).and_then(|tp| keeper_network(&*host, level, tp));
    let prev_list = prev.as_ref().and_then(ShoppingList::read);
    let stock = stock_level(host, level, pos, &c, prev_list.as_ref());
    let give_back = |host: &mut dyn ServerHost, stack: ItemStack| {
        if living.hand_item(&*host, Hand::Main).is_none() {
            let _ = living.set_hand_item(host, Hand::Main, Some(stack));
        } else {
            let _ = player.give_stack(host, stack);
        }
    };
    let Some(ticker_id) = ticker_id else {
        let _ = player.action_bar(host, red("stock_keeper.keeper_missing"));
        deny(host, level, pos);
        return;
    };
    if stock == 0 {
        let _ = player.action_bar(host, red("stock_keeper.out_of_stock"));
        deny(host, level, pos);
        if let Some(p) = prev {
            give_back(host, p);
        }
        return;
    }
    let owner = c.owner.unwrap_or(0);
    let mut list = ShoppingList { purchases: Vec::new(), owner, network: ticker_id };
    if add_onto {
        match prev_list {
            Some(p) if p.owner == owner && p.network == ticker_id => list = p,
            _ => add_onto = false,
        }
    }
    if list.purchases_of(pos) >= stock {
        for (n, p) in list.purchases.iter_mut() {
            if *p == pos {
                *n = (*n).min(stock);
            }
        }
        let _ = player.action_bar(host, red("stock_keeper.limited_stock"));
    } else {
        crate::fx::play_at_block(host, level, crate::fx::sounds::CONFIRM_2, pos, 0.5, 1.0);
        list.add(pos, 1);
        if !add_onto {
            let text = crate::ui::colored(crate::ui::lang("stock_keeper.use_list_to_add_purchases"), 0xEEEEEE, false);
            let _ = player.action_bar(host, text);
            let at = pos.map(|v| f64::from(v) + 0.5);
            let _ = level.play_sound(host, "minecraft:item.book.page_turn", at, mod_api::SoundSource::Blocks, 1.0, 1.5);
        }
    }
    let Some(mut stack) = stack_of(&*host, ITEM) else { return };
    let address = c.request.as_ref().map(|r| r.address.clone()).unwrap_or_default();
    save(&mut stack, &list, &address);
    give_back(host, stack);
}

fn stack_of(host: &dyn Host, id: &str) -> Option<ItemStack> {
    let mut nbt = Compound::new();
    nbt.insert("id".into(), Tag::String(id.into()));
    nbt.insert("count".into(), Tag::Int(1));
    ItemStack::from_nbt(host, &nbt)
}

/// `interactWithShop`: a keeper handed a shopping list takes the payment from the player's
/// inventory into the ticker's `ReceivedPayments` and sends the order.
pub fn pay(host: &mut dyn ServerHost, player: PlayerRef, level: LevelRef, ticker_pos: [i32; 3], list_stack: &ItemStack) {
    let Some(list) = ShoppingList::read(list_stack) else { return };
    let Some(t) = ticker::load(&*host, level, ticker_pos) else { return };
    let at = player.entity().position(&*host).map(|p| p.map(|v| v.floor() as i32)).unwrap_or(ticker_pos);
    if t.freq != Some(list.network) {
        deny(host, level, at);
        let _ = player.action_bar(host, red("stock_keeper.wrong_network"));
        return;
    }
    let freq = list.network;
    let (orders, payments) = list.bake(&*host, level, None);
    let order = Order::simple(by_count(&orders));
    let stock = network::summary(host, freq, true).summary;
    for b in &order.stacks {
        if stock.count_of(&b.stack) < b.count {
            deny(host, level, at);
            let _ = player.action_bar(host, red("stock_keeper.stock_level_too_low"));
            return;
        }
    }
    // Room in the cash register.
    let mut occupied = 0;
    for b in by_count(&payments) {
        let max = host.max_stack_size(b.stack.item()).unwrap_or(64) as i32;
        occupied += (b.count + max - 1) / max;
    }
    occupied -= 27 - t.payments.len() as i32;
    if occupied > 0 {
        deny(host, level, at);
        let _ = player.action_bar(host, red("stock_keeper.cash_register_full"));
        return;
    }
    // Simulate, then take.
    let slots = player.inventory_slots(&*host).unwrap_or_default();
    let main: Vec<(u32, ItemStack)> = slots.into_iter().filter(|(i, _)| *i < 36).collect();
    let mut tally = payments.clone();
    let mut takes: Vec<(u32, ItemStack, u32)> = Vec::new();
    for (i, item) in &main {
        let want = tally.count_of(item);
        if want <= 0 {
            continue;
        }
        let n = (item.count() as i32).min(want);
        tally.add(&*host, item, -n);
        takes.push((*i, item.clone(), n as u32));
    }
    if tally.entries.iter().any(|b| b.count != 0) {
        deny(host, level, at);
        let _ = player.action_bar(host, red("stock_keeper.too_broke"));
        return;
    }
    let mut transfer: Vec<ItemStack> = Vec::new();
    for (i, item, n) in takes {
        let rest = (item.count() > n).then(|| {
            let mut r = item.clone();
            let _ = r.set_count(item.count() - n);
            r
        });
        let _ = player.set_inventory_slot(host, i, rest);
        let mut moved = item.clone();
        let _ = moved.set_count(n);
        transfer.push(moved);
    }
    let _ = ticker::with(host, level, ticker_pos, |h, t| {
        for s in transfer {
            insert_payment(h, &mut t.payments, s);
        }
    });
    // `broadcastPackageRequest(PLAYER, order, null, address)`.
    let address = address(list_stack);
    if !order.is_empty() {
        network::request(host, freq, &order, &address, network::RequestType::Player);
        logistics::invalidate(freq);
    }
    let _ = ticker::with(host, level, ticker_pos, |_, t| t.previous_address = address.clone());
    let _ = LivingRef::new(player.entity()).set_hand_item(host, Hand::Main, None);
    if !order.is_empty() {
        crate::fx::play_at_block(host, level, crate::fx::sounds::STOCK_TICKER_TRADE, ticker_pos, 1.0, 1.0);
    }
}

/// `ItemHandlerHelper.insertItemStacked` into the 27 payment slots (saved with `Slot`).
fn insert_payment(host: &dyn Host, payments: &mut Vec<Compound>, stack: ItemStack) {
    let mut slots: Vec<Option<ItemStack>> = vec![None; 27];
    for p in payments.iter() {
        let slot = match p.get(&"Slot".into()) {
            Some(Tag::Int(n)) => *n,
            Some(Tag::Byte(n)) => i32::from(*n),
            _ => continue,
        };
        let mut c = p.clone();
        c.remove(&"Slot".into());
        if (0..27).contains(&slot) {
            slots[slot as usize] = ItemStack::from_nbt(host, &c);
        }
    }
    let _ = crate::packages::boxes::package::insert_stacked(host, &mut slots, stack);
    payments.clear();
    for (i, s) in slots.iter().enumerate() {
        if let Some(s) = s
            && let Some(mut c) = s.to_nbt(host)
        {
            c.insert("Slot".into(), Tag::Int(i as i32));
            payments.push(c);
        }
    }
}

/// `ShoppingListItem.use` / `useOn`: sneaking with it in the main hand throws it away.
pub fn discard(host: &mut dyn ServerHost, player: PlayerRef) {
    let _ = LivingRef::new(player.entity()).set_hand_item(host, Hand::Main, None);
    let _ = player.action_bar(host, crate::ui::lang("table_cloth.shopping_list_discarded"));
    if let (Some(level), Some(at)) = (player.level(&*host), player.entity().position(&*host)) {
        let _ = level.play_sound(host, "minecraft:item.book.page_turn", at, mod_api::SoundSource::Players, 1.0, 1.0);
    }
}

/// `appendHoverText`: what the list buys, the total cost, and the two hints.
pub fn tooltip(host: &dyn mod_api::ClientHost, stack: &ItemStack, lines: &mut Vec<(Text, u32)>) {
    let gold = 0xFFAA00;
    let gray = 0xAAAAAA;
    let yellow = 0xFFFF55;
    let mut out: Vec<Text> = Vec::new();
    if let Some(list) = ShoppingList::read(stack)
        && let Some(level) = host.level(host.dimension())
    {
        let (orders, costs) = list.bake(host, level, None);
        for (cost, items) in [(false, &orders), (true, &costs)] {
            let entries = by_count(items);
            if cost {
                out.push(Text::literal(""));
            }
            let name = |b: &Big| {
                let n = b.stack.display_name(host).unwrap_or_else(|| Text::literal(b.stack.item().id(host)));
                crate::ui::colored(n.append(Text::literal(format!(" x{}", b.count))), if cost { yellow } else { gray }, false)
            };
            if entries.len() == 1 {
                let head = if cost { crate::ui::lang("table_cloth.total_cost") } else { Text::literal("") };
                out.push(crate::ui::colored(head, gold, false).append(name(&entries[0])));
            } else {
                if cost {
                    out.push(crate::ui::colored(crate::ui::lang("table_cloth.total_cost"), gold, false));
                }
                for b in &entries {
                    out.push(name(b));
                }
            }
        }
    }
    out.push(crate::ui::colored(crate::ui::lang("table_cloth.hand_to_shop_keeper"), gray, false));
    out.push(crate::ui::colored(crate::ui::lang("table_cloth.sneak_click_discard"), 0x555555, false));
    let at = 1.min(lines.len());
    for (i, l) in out.into_iter().enumerate() {
        lines.insert(at + i, (l, u32::MAX));
    }
}

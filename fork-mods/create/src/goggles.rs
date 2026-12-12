//! Engineer's goggles (`GogglesItem`, `GoggleOverlayRenderer`): worn on the head, looking at a
//! kinetic block or a fluid tank shows Create's goggle tooltip beside the crosshair: a consumer's
//! stress impact, a generator's capacity, a speedometer's speed, a stressometer's load, a tank's
//! fluid. And the gauges' comparator output (`GaugeBlock.getAnalogOutputSignal`).

use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::text::TextStyle;
use mod_api::{ClientHost, Compound, Host, Tag, Text};

use crate::kinetics::kinds::Generator;
use crate::kinetics::world::{self as kw, get_bool, get_f32};

fn styled(t: Text, color: &str) -> Text {
    let mut style = TextStyle::default();
    style.color = Some(color.to_owned());
    t.with_style(style)
}

fn tr(key: &str) -> Text {
    Text::translate(format!("create.{key}"), Vec::new())
}

/// `CreateLang.forGoggles`: four spaces in, one more per indent.
fn line(indent: usize, t: Text) -> Text {
    Text::literal(" ".repeat(4 + indent)).append(t)
}

/// `CreateLang.number`: grouped thousands, no decimals.
fn number(v: f32) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn su_at_speed(v: f32) -> Text {
    let amount = styled(Text::literal(format!("{} ", number(v))).append(tr("generic.unit.stress")), "aqua");
    amount.append(Text::literal(" ")).append(styled(tr("gui.goggles.at_current_speed"), "dark_gray"))
}

/// `IRotate.SpeedLevel` colours.
fn speed_color(rpm: f32) -> &'static str {
    let s = rpm.abs();
    if s >= 100.0 {
        "light_purple"
    } else if s >= 30.0 {
        "aqua"
    } else if s > 0.0 {
        "green"
    } else {
        "dark_gray"
    }
}

/// The goggle lines for the block `path` with block entity data `nbt`: the port's own, then
/// the features' (`features::Goggles`).
pub fn lines(host: &dyn Host, path: &str, state: mod_api::BlockState, nbt: &Compound) -> Vec<Text> {
    let mut out = own_lines(host, path, state, nbt);
    for g in crate::features::goggles(path) {
        (g.lines)(host, state, nbt, &mut out);
    }
    out
}

fn own_lines(host: &dyn Host, path: &str, state: mod_api::BlockState, nbt: &Compound) -> Vec<Text> {
    let mut out = Vec::new();
    if matches!(path, "fluid_tank" | "creative_fluid_tank") {
        // `FluidTankBlockEntity.addToGoggleTooltip` (the controller holds the fluid).
        out.push(line(0, tr("gui.goggles.fluid_container")));
        let width = kw::get_i32(nbt, crate::fluids::tank::WIDTH).max(1);
        let height = kw::get_i32(nbt, crate::fluids::tank::HEIGHT).max(1);
        let capacity = 8000 * width * width * height;
        let mut any = false;
        if let Some(Tag::List(list)) = nbt.get(&crate::fluids::tank::FLUIDS.into()) {
            for t in list {
                let Tag::Compound(c) = t else { continue };
                let id = match c.get(&"id".into()) {
                    Some(Tag::String(s)) => s.to_string_lossy().to_string(),
                    _ => continue,
                };
                let amount = kw::get_i32(c, "amount");
                if amount <= 0 {
                    continue;
                }
                any = true;
                let (ns, p) = id.split_once(':').unwrap_or(("minecraft", &id));
                out.push(line(1, styled(Text::translate(format!("block.{ns}.{p}"), Vec::new()), "gray")));
                out.push(line(
                    1,
                    styled(Text::literal(format!("{} ", number(amount as f32))).append(tr("generic.unit.millibuckets")), "gold")
                        .append(styled(Text::literal(format!(" / {} ", number(capacity as f32))), "gray"))
                        .append(styled(tr("generic.unit.millibuckets"), "gray")),
                ));
            }
        }
        if !any {
            out.push(line(
                1,
                styled(tr("gui.goggles.fluid_container.capacity"), "gray").append(
                    styled(Text::literal(format!("{} ", number(capacity as f32))).append(tr("generic.unit.millibuckets")), "gold"),
                ),
            ));
        }
        return out;
    }
    let Some(desc) = kw::describe_state(host, state) else {
        return out;
    };
    let speed = get_f32(nbt, kw::SPEED);
    let theoretical = get_f32(nbt, kw::THEORETICAL);
    let overstressed = get_bool(nbt, kw::OVERSTRESSED);
    match path {
        "speedometer" => {
            out.push(line(0, tr("gui.gauge.info_header")));
            out.push(line(0, styled(tr("gui.speedometer.title"), "gray")));
            out.push(line(
                1,
                styled(Text::literal(format!("{} ", number(speed.abs()))).append(tr("generic.unit.rpm")), speed_color(speed)),
            ));
            return out;
        }
        "stressometer" => {
            out.push(line(0, tr("gui.gauge.info_header")));
            out.push(line(0, styled(tr("gui.stressometer.title"), "gray")));
            let stress = get_f32(nbt, kw::STRESS);
            let capacity = get_f32(nbt, kw::CAPACITY);
            if overstressed {
                out.push(line(1, styled(tr("gui.stressometer.overstressed"), "red")));
            } else if speed == 0.0 {
                out.push(line(1, styled(tr("gui.stressometer.no_rotation"), "dark_gray")));
            } else {
                let pct = if capacity > 0.0 { stress / capacity * 100.0 } else { 0.0 };
                out.push(line(1, styled(Text::literal(format!("{}%", number(pct))), "aqua")));
                out.push(line(0, styled(tr("gui.stressometer.capacity"), "gray")));
                out.push(line(
                    1,
                    styled(Text::literal(format!("{} ", number(capacity - stress))).append(tr("generic.unit.stress")), "aqua"),
                ));
            }
            return out;
        }
        _ => {}
    }
    // `KineticBlockEntity.addToGoggleTooltip`: a consumer's impact at its speed.
    if desc.impact != 0.0 {
        out.push(line(0, tr("gui.goggles.kinetic_stats")));
        out.push(line(0, styled(tr("tooltip.stressImpact"), "gray")));
        out.push(line(1, su_at_speed(desc.impact * theoretical.abs())));
    }
    // `GeneratingKineticBlockEntity.addToGoggleTooltip`.
    let capacity = if matches!(desc.generator, Generator::None) { 0.0 } else { desc.capacity };
    if capacity != 0.0 {
        out.push(line(0, tr("gui.goggles.generator_stats")));
        out.push(line(0, styled(tr("tooltip.capacityProvided"), "gray")));
        out.push(line(1, su_at_speed(capacity * theoretical.abs())));
    }
    out
}

fn wearing_goggles(host: &dyn ClientHost) -> bool {
    let Some(player) = host.local_player() else { return false };
    let Some(living) = host.living(player.entity()) else { return false };
    living
        .equipment(host, mod_api::EquipmentSlot::Head)
        .is_some_and(|s| s.item().id(host) == "create:goggles")
}

/// `GoggleOverlayRenderer.renderOverlay`: the tooltip 20 px right of the crosshair, with the
/// goggles drawn beside its first line.
pub fn render(host: &dyn ClientHost, event: &mut mod_api::GuiRenderPostEvent<'_>) {
    if event.gui_hidden || host.mod_screen().is_some() || !wearing_goggles(host) {
        return;
    }
    let Some(mod_api::CrosshairTarget::Block { pos, state, .. }) = host.crosshair_target() else {
        return;
    };
    let Some(name) = host.block_state_string(state) else { return };
    let path = name.split('[').next().unwrap_or("").strip_prefix("create:").unwrap_or("");
    if path.is_empty() {
        return;
    }
    let Some(player) = host.local_player() else { return };
    let Some(level) = player.level(host) else { return };
    let p = [pos.x, pos.y, pos.z];
    // A tank part shows its controller's fluid.
    let mut nbt = host.block_entity(level, p).and_then(|e| e.data(host)).unwrap_or_default();
    if matches!(path, "fluid_tank" | "creative_fluid_tank")
        && let Some(c) = crate::fluids::get_pos(&nbt, crate::fluids::tank::CONTROLLER)
        && c != p
    {
        nbt = host.block_entity(level, c).and_then(|e| e.data(host)).unwrap_or_default();
    }
    let lines = lines(host, path, state, &nbt);
    if lines.is_empty() {
        return;
    }
    let draw = &mut *event.batch;
    let [w, h] = draw.size();
    let x = w / 2.0 + 20.0;
    let y = h / 2.0;
    let _ = draw.gui_tooltip(&lines, [x, y]);
    if let Some(goggles) = crate::processing::items::stack_of(host, "create:goggles", 1) {
        let _ = draw.item_stack(&goggles, [x - 2.0, y - 8.0], 16.0);
    }
}

/// Each gauge's comparator signal, by position (`getAnalogOutputSignal` from `dialTarget`).
pub static GAUGE_SIGNALS: Mutex<Option<HashMap<[i32; 3], i32>>> = Mutex::new(None);

/// `SpeedGaugeBlockEntity.getDialTarget` / `StressGaugeBlockEntity.onSpeedChanged`, then
/// `ceil(clamp(dialTarget * 14, 0, 15))`.
pub fn gauge_signal(stress_gauge: bool, speed: f32, stress: f32, capacity: f32, overstressed: bool) -> i32 {
    let dial = if stress_gauge {
        if speed == 0.0 {
            0.0
        } else if overstressed {
            1.125
        } else if capacity == 0.0 {
            0.0
        } else {
            stress / capacity
        }
    } else {
        let s = speed.abs();
        let lerp = |t: f32, a: f32, b: f32| a + (b - a) * t;
        if s == 0.0 {
            0.0
        } else if s < 30.0 {
            lerp(s / 30.0, 0.0, 0.45)
        } else if s < 100.0 {
            lerp((s - 30.0) / 70.0, 0.45, 0.75)
        } else {
            lerp((s - 100.0) / 156.0, 0.75, 1.125)
        }
    };
    (dial * 14.0).clamp(0.0, 15.0).ceil() as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauges_read_out_as_create_dials() {
        // 64 rpm sits between medium (30) and fast (100): lerp(34/70, .45, .75) * 14 ≈ 8.3.
        assert_eq!(gauge_signal(false, 64.0, 0.0, 0.0, false), 9);
        assert_eq!(gauge_signal(false, 256.0, 0.0, 0.0, false), 15);
        assert_eq!(gauge_signal(true, 16.0, 512.0, 1024.0, false), 7);
        assert_eq!(gauge_signal(true, 16.0, 0.0, 1024.0, true), 15);
        assert_eq!(number(16384.0), "16,384");
    }
}

//! NeoForge's `IFluidHandler` calls Create makes (`fill`, `drain(int)`, `drain(FluidStack)`,
//! `getFluidInTank`), each in a transaction of its own over the game's `FLUIDS` handler at a
//! block's side: simulating aborts it, executing commits it.

use mod_api::{
    Direction, FLUIDS, FluidResource, FluidStack, HostTransaction, LevelRef, ResourceHandler,
    ServerHost,
};

use super::Pos;

pub type Handler = mod_api::Capability<dyn ResourceHandler<FluidResource>>;

/// The fluid handler of the block at `pos`, reached from `side`.
pub fn at(
    host: &mut dyn ServerHost,
    level: LevelRef,
    pos: Pos,
    side: Option<Direction>,
) -> Option<Handler> {
    level.capability(host, &FLUIDS, pos, side)
}

/// `getFluidInTank` for every tank.
pub fn contents(
    host: &mut dyn ServerHost,
    h: &dyn ResourceHandler<FluidResource>,
) -> Vec<Option<FluidStack>> {
    (0..h.size(host))
        .map(|i| {
            let amount = h.amount(host, i);
            if amount == 0 {
                return None;
            }
            h.resource(host, i).map(|r| r.to_stack(amount))
        })
        .collect()
}

fn run<T>(
    host: &mut dyn ServerHost,
    simulate: bool,
    f: impl FnOnce(&mut dyn ServerHost, &mod_api::Transaction) -> T,
) -> T {
    let out = host.transaction(|host, tx| {
        let v = f(host, tx);
        if simulate { Err(v) } else { Ok(v) }
    });
    match out {
        Ok(v) | Err(v) => v,
    }
}

/// `fill`: how much of `stack` went in.
pub fn fill(
    host: &mut dyn ServerHost,
    h: &dyn ResourceHandler<FluidResource>,
    stack: &FluidStack,
    simulate: bool,
) -> u32 {
    if stack.amount == 0 {
        return 0;
    }
    let resource = FluidResource::of(stack);
    run(host, simulate, |host, tx| {
        h.insert_any(host, tx, &resource, stack.amount)
    })
}

/// `drain(FluidStack)`: up to `stack.amount` of that fluid.
pub fn drain(
    host: &mut dyn ServerHost,
    h: &dyn ResourceHandler<FluidResource>,
    stack: &FluidStack,
    simulate: bool,
) -> Option<FluidStack> {
    if stack.amount == 0 {
        return None;
    }
    let resource = FluidResource::of(stack);
    let got = run(host, simulate, |host, tx| {
        let mut got = 0;
        for i in 0..h.size(host) {
            if got >= stack.amount {
                break;
            }
            if h.resource(host, i).is_some_and(|r| r == resource) {
                got += h.extract(host, tx, i, &resource, stack.amount - got);
            }
        }
        got
    });
    (got > 0).then(|| stack.with_amount(got))
}

/// `drain(int)`: up to `max` of the first fluid held.
pub fn drain_any(
    host: &mut dyn ServerHost,
    h: &dyn ResourceHandler<FluidResource>,
    max: u32,
    simulate: bool,
) -> Option<FluidStack> {
    let first = contents(host, h).into_iter().flatten().next()?;
    drain(host, h, &first.with_amount(max), simulate)
}

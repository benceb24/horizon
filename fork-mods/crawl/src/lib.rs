//! Crawl: press a key (C by default) to lie down and crawl, the pose a trapdoor forces, anywhere.
//! Press it again to stand up; standing waits until there is room. A setting makes the key a hold
//! instead. A WebAssembly mod, built against this checkout's API, on the `player_desired_pose`
//! hook: the client asks for `Pose::Swimming` for its own player, and tells the server, which asks
//! for the same pose for that player, so its box (the one moves are checked with) and the pose
//! other players see agree. The game's own fit checks still decide: a crawl starts only where
//! vanilla's pose update allows it (not flying, swimming, gliding, sleeping or riding).
use std::sync::{Mutex, MutexGuard, OnceLock};

use mod_api::{
    ClientHost, ClientPlayerCloneEvent, ClientPlayerLoggingOutEvent, ClientTickPostEvent, Hooks,
    KeyConflictContext, KeyRegistration, LoopContext, LoopSide, PayloadCodec, PayloadId,
    PlayerCloneEvent, PlayerDesiredPoseEvent, PlayerLoggedOutEvent, Pose, Registrar,
    RegistrationContext, ServerHost, SettingSpec, ToServer,
};

/// The mod's id: its settings, its key's line and its payload's namespace.
pub const ID: &str = "crawl";
/// The key's id within the mod.
pub const KEY: &str = "crawl";
pub const DEFAULT_KEY: &str = "key.keyboard.c";
/// The setting that turns the key into a hold.
pub const HOLD: &str = "hold";

/// What the client tells the server: whether its player wants to crawl now.
#[derive(Debug, Clone, PayloadCodec)]
pub struct Crawl {
    pub crawl: bool,
}

static SEND: OnceLock<ToServer<Crawl>> = OnceLock::new();

/// The settings the player picks on Crawl's page in Options > Mods.
pub fn settings() -> [SettingSpec; 1] {
    [
        SettingSpec::toggle(HOLD, "crawl.setting.hold", false)
            .tooltip("crawl.setting.hold.tooltip"),
    ]
}

/// The key and the player as the client reads them on one tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Input {
    /// The key is down now.
    pub down: bool,
    /// Presses since the last tick.
    pub presses: u32,
    /// The key is a hold, not a toggle.
    pub hold: bool,
    /// Crawling may be asked for now: playing, the mod on, and the player not flying, riding or
    /// asleep.
    pub allowed: bool,
}

/// The client's side: whether its own player wants to crawl, and what the server was last told.
#[derive(Debug, Default)]
pub struct ClientState {
    pub wants: bool,
    /// The local player's entity id, which the hook answers for.
    pub player: Option<u32>,
}

impl ClientState {
    /// Follows one tick's input; true when `wants` changed and the server should hear of it.
    pub fn follow(&mut self, input: Input) -> bool {
        let before = self.wants;
        self.wants = if !input.allowed {
            false
        } else if input.hold {
            input.down
        } else {
            self.wants ^ (input.presses % 2 == 1)
        };
        self.wants != before
    }
}

/// The server's side: the players who asked to crawl, by UUID and current entity id.
#[derive(Debug, Default)]
pub struct ServerState {
    pub crawling: Vec<(u128, u32)>,
}

impl ServerState {
    pub fn set(&mut self, uuid: u128, entity: u32, crawl: bool) {
        self.crawling.retain(|&(u, _)| u != uuid);
        if crawl {
            self.crawling.push((uuid, entity));
        }
    }
    pub fn forget(&mut self, uuid: u128) {
        self.crawling.retain(|&(u, _)| u != uuid);
    }
    /// A body that follows another (a dimension change) keeps the crawl under its new id.
    pub fn moved(&mut self, uuid: u128, entity: u32) {
        for row in self.crawling.iter_mut().filter(|(u, _)| *u == uuid) {
            row.1 = entity;
        }
    }
    pub fn crawls(&self, entity: u32) -> bool {
        self.crawling.iter().any(|&(_, e)| e == entity)
    }
}

/// The hook's answer: crawling for a player who wants it, vanilla's pose otherwise.
pub fn answer(wants: bool, pose: &mut Pose) {
    if wants {
        *pose = Pose::Swimming;
    }
}

// Never held across a host call: a host call can fire another of this mod's hooks.
static CLIENT: Mutex<ClientState> = Mutex::new(ClientState {
    wants: false,
    player: None,
});
static SERVER: Mutex<ServerState> = Mutex::new(ServerState {
    crawling: Vec::new(),
});

fn client() -> MutexGuard<'static, ClientState> {
    CLIENT.lock().unwrap_or_else(|e| e.into_inner())
}
fn server() -> MutexGuard<'static, ServerState> {
    SERVER.lock().unwrap_or_else(|e| e.into_inner())
}

fn send(host: &mut dyn ClientHost, crawl: bool) -> bool {
    SEND.get()
        .is_some_and(|token| token.send(host, &Crawl { crawl }).is_ok())
}

/// The input of this tick, and the local player's id.
fn read_input(host: &mut dyn ClientHost) -> (Input, Option<u32>) {
    let mut presses = 0;
    while host.consume_click(ID, KEY) {
        presses += 1;
    }
    let player = host.local_player();
    let blocked = player.is_some_and(|p| {
        let h: &dyn mod_api::Host = &*host;
        p.abilities(h).is_some_and(|a| a.flying)
            || p.entity().is_passenger(h) == Some(true)
            || mod_api::LivingRef::new(p.entity()).is_sleeping(h) == Some(true)
    });
    let input = Input {
        down: host.is_down(ID, KEY),
        presses,
        hold: host.setting_bool(HOLD).unwrap_or(false),
        allowed: player.is_some() && host.playing() && host.on(ID) && !blocked,
    };
    (input, player.map(|p| p.entity().id()))
}

#[derive(Default)]
struct CrawlMod;

#[mod_api::horizon_mod]
impl Hooks for CrawlMod {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        r.register_key_mapping(
            KeyRegistration::new(KEY, DEFAULT_KEY)
                .label("key.crawl.crawl")
                .category("key.categories.movement")
                .context(KeyConflictContext::InGame),
        );
        for setting in settings() {
            // Only a malformed spec is refused, and the tests check the spec.
            let _ = r.register_setting(setting);
        }
        let mut payloads = r.payload_handlers();
        let mut view = payloads.registrar("1");
        let token =
            view.play_to_server_typed::<Crawl>(PayloadId("crawl:crawl".into()), |packet, cx| {
                let player = cx.player().map_err(|e| format!("{e:?}"))?;
                let host = cx.server_host().map_err(|e| format!("{e:?}"))?;
                let crawl = packet.crawl && host.on(ID);
                server().set(player.uuid(), player.entity().id(), crawl);
                Ok(())
            });
        let _ = SEND.set(token);
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        let (input, player) = read_input(host);
        let (changed, wants) = {
            let mut state = client();
            state.player = player;
            (state.follow(input), state.wants)
        };
        // A server without the mod can't take the crawl: stay standing rather than fight its box.
        if changed && !send(host, wants) && wants {
            client().wants = false;
        }
    }

    fn client_player_clone(&self, host: &mut dyn ClientHost, event: &mut ClientPlayerCloneEvent) {
        let stop = {
            let mut state = client();
            state.player = Some(event.new_id as u32);
            event.died && std::mem::take(&mut state.wants)
        };
        if stop {
            send(host, false);
        }
    }

    fn client_player_logging_out(
        &self,
        _: &mut dyn ClientHost,
        _: &mut ClientPlayerLoggingOutEvent,
    ) {
        *client() = ClientState::default();
    }

    fn player_clone(&self, host: &mut dyn ServerHost, event: &mut PlayerCloneEvent<'_>) {
        if event.was_death {
            server().forget(event.player);
        } else if let Some(player) = host.player(event.player) {
            server().moved(event.player, player.entity().id());
        }
    }

    fn player_logged_out(&self, _: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        server().forget(event.player);
    }

    fn player_desired_pose(
        &self,
        context: &dyn LoopContext,
        event: &mut PlayerDesiredPoseEvent<'_>,
    ) {
        let wants = match context.side() {
            LoopSide::Client => {
                let state = client();
                state.wants && state.player.is_none_or(|p| p == event.entity)
            }
            LoopSide::Server => server().crawls(event.entity),
            _ => false,
        };
        answer(wants, event.pose);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAYING: Input = Input {
        down: false,
        presses: 0,
        hold: false,
        allowed: true,
    };

    #[test]
    fn the_setting_is_one_the_game_takes() {
        for setting in settings() {
            assert_eq!(setting.check(), Ok(()), "{}", setting.key);
        }
    }

    #[test]
    fn a_press_toggles_and_a_blocked_player_stands() {
        let mut s = ClientState::default();
        assert!(s.follow(Input {
            presses: 1,
            down: true,
            ..PLAYING
        }));
        assert!(s.wants);
        // Held on, no new press: still crawling, nothing to tell.
        assert!(!s.follow(Input {
            down: true,
            ..PLAYING
        }));
        assert!(s.wants);
        // Two presses in one tick cancel out.
        assert!(!s.follow(Input {
            presses: 2,
            ..PLAYING
        }));
        assert!(s.follow(Input {
            presses: 1,
            ..PLAYING
        }));
        assert!(!s.wants);
        s.follow(Input {
            presses: 1,
            ..PLAYING
        });
        // Taking off (or boarding, or sleeping) ends the crawl for good.
        assert!(s.follow(Input {
            allowed: false,
            ..PLAYING
        }));
        assert!(!s.follow(PLAYING));
        assert!(!s.wants);
    }

    #[test]
    fn a_hold_crawls_only_while_down() {
        let mut s = ClientState::default();
        let hold = Input {
            hold: true,
            ..PLAYING
        };
        assert!(s.follow(Input {
            down: true,
            presses: 1,
            ..hold
        }));
        assert!(!s.follow(Input { down: true, ..hold }));
        assert!(s.follow(hold));
        assert!(!s.wants);
        assert!(!s.follow(Input {
            down: true,
            allowed: false,
            ..hold
        }));
    }

    #[test]
    fn the_server_follows_each_player_by_id_until_death_or_logout() {
        let mut s = ServerState::default();
        s.set(1, 10, true);
        s.set(2, 20, true);
        s.set(2, 20, false);
        assert!(s.crawls(10) && !s.crawls(20));
        s.moved(1, 11);
        assert!(!s.crawls(10) && s.crawls(11));
        s.forget(1);
        assert!(!s.crawls(11));
    }

    #[test]
    fn only_a_crawler_is_answered() {
        let mut pose = Pose::Crouching;
        answer(false, &mut pose);
        assert_eq!(pose, Pose::Crouching);
        answer(true, &mut pose);
        assert_eq!(pose, Pose::Swimming);
    }
}

//! The server side of `horizon:lod`: what each request gets
//! ([`Service::request`]), the one background thread that samples the tiles
//! admitted, every player in turn, and the replies it hands back to the game
//! thread ([`Service::deliver`]), which sends them with its own packets. A
//! tile sampled once answers every player who asks for it next (`cache`).
use super::{
    Bucket, IN_FLIGHT, MAX_DISTANCE, Offer, PER_SECOND, Request, SIDE,
    cache::{self, TileCache},
    encode_tile, refusal, reply,
};
use crate::streaming::{LodSampler, LodSource};
use std::{
    collections::{HashMap, VecDeque},
    panic::{AssertUnwindSafe, catch_unwind},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

/// The widest cells drawn from decorated chunks, as single player's far terrain refines them
/// (`lod::DETAIL_LEVEL`: tiles of 64 blocks, cells of 4): a tile of them is refused, and asked
/// for again by the client, while its chunks are decorated, so it carries the world's real trees
/// rather than the generator's stand-ins.
const DETAIL_STRIDE: i32 = 4;
/// How long a tile waits for its decoration before the stand-ins are served instead, marked
/// provisional: the client draws them and asks again.
const DETAIL_WAIT: Duration = Duration::from_secs(5);
/// How long a chunk stays asked for after the last refusal of a tile over it: a player who
/// moved on stops asking.
const DETAIL_KEEP: Duration = Duration::from_secs(10);

/// The chunks a tile's cells cover.
fn tile_chunks(r: &Request) -> Vec<(i32, i32)> {
    let span = r.stride * SIDE as i32;
    let (x0, z0) = (r.x.div_euclid(16), r.z.div_euclid(16));
    let (x1, z1) = (
        (r.x + span - 1).div_euclid(16),
        (r.z + span - 1).div_euclid(16),
    );
    (z0..=z1)
        .flat_map(|z| (x0..=x1).map(move |x| (x, z)))
        .collect()
}

/// Tiles the server lets a player ask for at once, past [`PER_SECOND`]: the
/// network bunches requests the client spaced out.
const SERVER_BURST: f64 = 4.0 * PER_SECOND as f64;
/// Requests a Horizon client never sends (unreadable, or past the offer's
/// rate) a player may make before they are disconnected.
pub const STRIKES: u32 = 64;

/// One player's limits at the server.
struct Player {
    bucket: Bucket,
    /// Requests admitted whose reply the player's connection hasn't taken.
    in_flight: usize,
    strikes: u32,
}

/// What a request gets.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Sampled: [`Service::push`] it.
    Serve(Request),
    /// Answered at once with this refusal: out of reach, in a level with no
    /// far terrain, or every slot taken.
    Refuse(Vec<u8>),
    /// Not answered: unreadable, or past the rate. A strike.
    Ignore,
    /// Too many strikes: disconnect the player.
    Kick,
}

/// How [`Service::deliver`]'s connection took a reply.
pub enum Delivery {
    Sent,
    /// Its backlog is long: the reply waits for the next delivery.
    Busy,
    /// The player left.
    Gone,
}

/// The server's far terrain: what each request gets ([`Self::request`]), and
/// the thread that samples the tiles admitted.
pub struct Service {
    pub distance: u32,
    players: HashMap<u32, Player>,
    biome_names: Arc<Vec<String>>,
    worker: Option<Worker>,
    /// Replies the worker finished, waiting for their connection.
    ready: VecDeque<Completed>,
}
/// A tile admitted, waiting for the worker.
pub struct Job {
    pub conn: u32,
    /// The level's id: its sampler is kept.
    pub level: String,
    pub source: Arc<dyn LodSource>,
    pub request: Request,
}

struct Completed {
    conn: u32,
    level: String,
    data: Vec<u8>,
}

impl Service {
    pub fn new(distance: u32, biome_names: Vec<String>) -> Self {
        Self {
            distance: distance.min(MAX_DISTANCE),
            players: HashMap::new(),
            biome_names: Arc::new(biome_names),
            worker: None,
            ready: VecDeque::new(),
        }
    }
    /// The offer Horizon clients hear.
    pub fn offer(&self) -> Offer {
        Offer::new(self.distance)
    }
    /// What `conn`'s request `data` gets from a player at `position`, in a
    /// level with far terrain when `open`. Every
    /// request takes a token, refused or not; one with no token left, or
    /// unreadable, is a strike. A served one holds a slot until its reply
    /// leaves ([`Self::deliver`]).
    pub fn request(
        &mut self,
        conn: u32,
        data: &[u8],
        position: [f64; 3],
        open: bool,
        now: Instant,
    ) -> Verdict {
        let player = self.players.entry(conn).or_insert_with(|| Player {
            bucket: Bucket::new(f64::from(PER_SECOND), SERVER_BURST, now),
            in_flight: 0,
            strikes: 0,
        });
        // The token goes first, so an unreadable request is charged too.
        let token = player.bucket.take(now);
        let request = match Request::decode(data) {
            Ok(request) if token => request,
            _ => {
                player.strikes += 1;
                return if player.strikes >= STRIKES {
                    Verdict::Kick
                } else {
                    Verdict::Ignore
                };
            }
        };
        if !open
            || !request.allowed(self.distance, position)
            || player.in_flight >= IN_FLIGHT as usize
        {
            return Verdict::Refuse(refusal(request.id));
        }
        player.in_flight += 1;
        Verdict::Serve(request)
    }
    /// Forget the players for whom `keep` is false (they left).
    pub fn retain(&mut self, keep: impl Fn(u32) -> bool) {
        self.players.retain(|&conn, _| keep(conn));
    }
    pub fn players(&self) -> usize {
        self.players.len()
    }
    /// Queue a served tile: the worker starts with the first.
    pub fn push(&mut self, job: Job) {
        let names = self.biome_names.clone();
        let worker = self.worker.get_or_insert_with(|| Worker::start(names));
        let mut queue = lock(&worker.shared.queue);
        match queue.players.iter_mut().find(|(conn, _)| *conn == job.conn) {
            Some((_, jobs)) => jobs.push_back(job),
            None => queue.players.push_back((job.conn, VecDeque::from([job]))),
        }
        drop(queue);
        worker.shared.wake.notify_one();
    }
    /// Hands the finished replies to `send`, on the game thread, so they
    /// keep their place among the game's packets. A reply its connection
    /// is too busy for waits; one taken frees its player's slot.
    pub fn deliver(&mut self, mut send: impl FnMut(u32, &mut Vec<u8>) -> Delivery) {
        self.deliver_in_level(|conn, _, data| send(conn, data));
    }

    /// Also supplies the level sampled by the worker, so the game can recheck the
    /// player's current dimension and terrain view before sending the reply.
    pub fn deliver_in_level(&mut self, mut send: impl FnMut(u32, &str, &mut Vec<u8>) -> Delivery) {
        if let Some(worker) = &self.worker {
            self.ready.extend(lock(&worker.shared.done).drain(..));
        }
        let players = &mut self.players;
        self.ready.retain_mut(
            |reply| match send(reply.conn, &reply.level, &mut reply.data) {
                Delivery::Sent => {
                    if let Some(p) = players.get_mut(&reply.conn) {
                        p.in_flight = p.in_flight.saturating_sub(1);
                    }
                    false
                }
                Delivery::Busy => true,
                Delivery::Gone => false,
            },
        );
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Worker {
    shared: Arc<WorkerShared>,
    thread: Option<thread::JoinHandle<()>>,
}
struct WorkerShared {
    queue: Mutex<Queue>,
    wake: Condvar,
    /// Replies sampled, for [`Service::deliver`].
    done: Mutex<Vec<Completed>>,
    tiles: Mutex<TileCache>,
}
#[derive(Default)]
struct Queue {
    /// Each player's tiles, players in turn.
    players: VecDeque<(u32, VecDeque<Job>)>,
    stop: bool,
}
impl Worker {
    fn start(biome_names: Arc<Vec<String>>) -> Self {
        let shared = Arc::new(WorkerShared {
            queue: Mutex::default(),
            wake: Condvar::new(),
            done: Mutex::default(),
            tiles: Mutex::new(TileCache::new(cache::MAX_BYTES)),
        });
        let worker = shared.clone();
        let thread = thread::Builder::new()
            .name("Far terrain server".into())
            .spawn(move || {
                // The ticks come first (horizon_threads).
                horizon_threads::behind_server();
                // A sampler per level, kept while its level's source is the same.
                let mut samplers: HashMap<String, (Arc<dyn LodSource>, Box<dyn LodSampler>)> =
                    HashMap::new();
                // Near tiles waiting for decoration: since when, by level and request.
                let mut waiting: HashMap<(String, i32, i32, i32), Instant> = HashMap::new();
                // The chunks they wait for, by level, until when they are wanted.
                let mut wanted: HashMap<String, HashMap<(i32, i32), Instant>> = HashMap::new();
                while let Some(job) = worker.next() {
                    let r = job.request;
                    let kept = lock(&worker.tiles).get(&job.level, &job.source, &r);
                    if let Some(reply) = kept {
                        lock(&worker.done).push(Completed {
                            conn: job.conn,
                            level: job.level,
                            data: reply,
                        });
                        continue;
                    }
                    // A sampler that panics is dropped, and the tile refused
                    // (not kept): every job gets a reply, which frees its slot.
                    let mut sampled = false;
                    let mut refused = false;
                    let mut provisional = false;
                    let tile = catch_unwind(AssertUnwindSafe(|| {
                        let same = samplers
                            .get(&job.level)
                            .is_some_and(|(source, _)| same_source(source, &job.source));
                        if !same {
                            // The sampler keeps its chunk decoration threads, for the near
                            // tiles' real trees (`DETAIL_STRIDE`).
                            let sampler = job.source.clone().sampler();
                            samplers.insert(job.level.clone(), (job.source.clone(), sampler));
                            wanted.remove(&job.level);
                        }
                        let (_, sampler) = samplers.get_mut(&job.level).expect("inserted above");
                        sampler.set_approximate(r.approximate);
                        if r.stride <= DETAIL_STRIDE && !r.approximate {
                            let now = Instant::now();
                            if waiting.len() > 4096 {
                                // Players who left stop asking.
                                waiting.retain(|_, since| now.duration_since(*since) < DETAIL_WAIT);
                            }
                            let key = (job.level.clone(), r.x, r.z, r.stride);
                            let since = *waiting.entry(key.clone()).or_insert(now);
                            let chunks = tile_chunks(&r);
                            let level = wanted.entry(job.level.clone()).or_default();
                            level.retain(|_, until| *until > now);
                            for &chunk in &chunks {
                                level.insert(chunk, now + DETAIL_KEEP);
                            }
                            let all: Vec<_> = level.keys().copied().collect();
                            let center = [r.x + r.stride * 8, r.z + r.stride * 8];
                            let ready = sampler.detail_ready(&chunks, &all, center);
                            if ready == Some(false) && now.duration_since(since) < DETAIL_WAIT {
                                refused = true;
                                return Vec::new();
                            }
                            waiting.remove(&key);
                            if ready == Some(false) {
                                // Waited long enough: the stand-ins now, marked provisional and
                                // not kept, and its chunks still decorated, so the client's next
                                // ask (`lod::RECHECK`) gets the real trees.
                                provisional = true;
                                for &chunk in &chunks {
                                    level.insert(chunk, now + DETAIL_WAIT);
                                }
                            } else {
                                for chunk in &chunks {
                                    level.remove(chunk);
                                }
                            }
                        }
                        let columns = sampler.grid(r.x, r.z, r.stride, SIDE);
                        let tile = encode_tile(Some(&columns), &biome_names);
                        // Kept only once encoded: an unwind leaves `sampled` false.
                        sampled = true;
                        tile
                    }));
                    if refused {
                        // Not kept: the client asks again (`lod::RETRY`), and gets the
                        // decorated tile once its chunks are in.
                        lock(&worker.done).push(Completed {
                            conn: job.conn,
                            level: job.level,
                            data: refusal(r.id),
                        });
                        continue;
                    }
                    let tile = tile.unwrap_or_else(|_| {
                        log::warn!("Far terrain: sampling {} failed; tile refused", job.level);
                        samplers.remove(&job.level);
                        encode_tile(None, &[])
                    });
                    // The tile, not this request's reply: a refusal kept is
                    // one every request gets (`encode_tile`).
                    if sampled && !provisional {
                        lock(&worker.tiles).put(&job.level, &job.source, &r, &tile);
                    }
                    let tile = if provisional {
                        super::provisional(&tile)
                    } else {
                        tile
                    };
                    lock(&worker.done).push(Completed {
                        conn: job.conn,
                        level: job.level,
                        data: reply(r.id, &tile),
                    });
                }
            })
            .expect("far terrain server thread");
        Self {
            shared,
            thread: Some(thread),
        }
    }
}
impl WorkerShared {
    /// The next player's next tile, None once the service stops.
    fn next(&self) -> Option<Job> {
        let mut queue = lock(&self.queue);
        loop {
            if queue.stop {
                return None;
            }
            if let Some((conn, mut jobs)) = queue.players.pop_front() {
                let job = jobs.pop_front();
                if !jobs.is_empty() {
                    queue.players.push_back((conn, jobs));
                }
                if job.is_some() {
                    return job;
                }
                continue;
            }
            queue = self
                .wake
                .wait(queue)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}
impl Drop for Worker {
    fn drop(&mut self) {
        lock(&self.shared.queue).stop = true;
        self.shared.wake.notify_all();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
fn same_source(a: &Arc<dyn LodSource>, b: &Arc<dyn LodSource>) -> bool {
    std::ptr::addr_eq(Arc::as_ptr(a), Arc::as_ptr(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lod_net::encode_reply;
    use std::time::Duration;

    fn request(id: u32, x: i32) -> Vec<u8> {
        Request {
            id,
            x,
            z: 0,
            stride: 1,
            approximate: false,
        }
        .encode()
    }

    #[test]
    fn players_are_held_to_their_rate_and_slots() {
        let now = Instant::now();
        let mut service = Service::new(64, Vec::new());
        let at = [0.0; 3];
        let served = |v: Verdict| matches!(v, Verdict::Serve(_));
        for _ in 0..IN_FLIGHT {
            assert!(served(service.request(1, &request(0, 0), at, true, now)));
        }
        // Every slot taken: refused until a reply leaves.
        assert_eq!(
            service.request(1, &request(5, 0), at, true, now),
            Verdict::Refuse(refusal(5))
        );
        assert!(served(service.request(2, &request(0, 0), at, true, now)));
        // Out of reach: refused, and charged like any request.
        assert!(matches!(
            service.request(2, &request(0, 1 << 20), at, true, now),
            Verdict::Refuse(_)
        ));
        let mut spent = IN_FLIGHT as usize + 1;
        while matches!(
            service.request(1, &request(0, 1 << 20), at, true, now),
            Verdict::Refuse(_)
        ) {
            spent += 1;
        }
        // The burst spent, every request is a strike, up to a kick.
        assert_eq!(spent, SERVER_BURST as usize);
        for _ in 1..STRIKES - 1 {
            assert_eq!(
                service.request(1, &request(0, 0), at, true, now),
                Verdict::Ignore
            );
        }
        assert_eq!(service.request(1, b"junk", at, true, now), Verdict::Kick);
        // A second later there are tokens again; slots come back as replies leave.
        let later = now + Duration::from_secs(1);
        assert!(matches!(
            service.request(1, &request(0, 0), at, true, later),
            Verdict::Refuse(_)
        ));
        for conn in [1, 2] {
            service.ready.push_back(Completed {
                conn,
                level: "minecraft:overworld".into(),
                data: Vec::new(),
            });
        }
        service.deliver(|conn, _| {
            if conn == 1 {
                Delivery::Sent
            } else {
                Delivery::Busy
            }
        });
        assert_eq!(service.ready.len(), 1);
        assert!(served(service.request(1, &request(0, 0), at, true, later)));
        // A level with no far terrain refuses.
        assert!(matches!(
            service.request(1, &request(9, 0), at, false, later),
            Verdict::Refuse(_)
        ));
        service.retain(|conn| conn == 2);
        assert_eq!(service.players(), 1);
    }

    /// Far terrain that fails west of x = 0.
    struct Brittle;
    impl LodSampler for Brittle {
        fn sample(&mut self, x: i32, _z: i32) -> Option<crate::lod::Surface> {
            assert!(x >= 0, "a broken chunk");
            None
        }
    }
    impl LodSource for Brittle {
        fn sampler(self: Arc<Self>) -> Box<dyn LodSampler> {
            Box::new(Brittle)
        }
    }

    /// Far terrain that counts the columns it samples.
    struct Counted(Arc<std::sync::atomic::AtomicUsize>);
    impl LodSampler for Counted {
        fn sample(&mut self, x: i32, z: i32) -> Option<crate::lod::Surface> {
            self.0.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Some(crate::lod::Surface {
                height: 60 + (x ^ z) % 9,
                state: horizon_world::registry::BlockStateId(1 + (x & 3) as u32),
                water: (z % 5 == 0).then_some((62, horizon_world::registry::BlockStateId(86))),
                biome: (x & 1) as u16,
            })
        }
    }
    impl LodSource for Counted {
        fn sampler(self: Arc<Self>) -> Box<dyn LodSampler> {
            Box::new(Counted(self.0.clone()))
        }
    }

    /// Every reply in `service` for `count` requests.
    fn replies(service: &mut Service, count: usize) -> Vec<(String, Vec<u8>)> {
        let mut replies = Vec::new();
        let start = Instant::now();
        while replies.len() < count && start.elapsed() < Duration::from_secs(10) {
            service.deliver_in_level(|_, level, data| {
                replies.push((level.to_owned(), std::mem::take(data)));
                Delivery::Sent
            });
            thread::sleep(Duration::from_millis(2));
        }
        replies
    }

    #[test]
    fn players_asking_for_the_same_tile_cost_one_sample_and_get_the_same_bytes() {
        let now = Instant::now();
        let names: Vec<String> = ["minecraft:plains", "minecraft:desert"]
            .map(String::from)
            .into();
        let mut service = Service::new(64, names.clone());
        let columns = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let source: Arc<dyn LodSource> = Arc::new(Counted(columns.clone()));
        let at = [0.0; 3];
        // Four players, the same tile, each its own id; one asks again later.
        for (conn, id) in [(1, 5), (2, 300), (3, 7), (4, 1 << 20), (1, 6)] {
            let Verdict::Serve(request) = service.request(conn, &request(id, -16), at, true, now)
            else {
                panic!("served");
            };
            service.push(Job {
                conn,
                level: "minecraft:overworld".into(),
                source: source.clone(),
                request,
            });
        }
        let got = replies(&mut service, 5);
        assert_eq!(got.len(), 5);
        assert_eq!(
            columns.load(std::sync::atomic::Ordering::Relaxed),
            SIDE * SIDE
        );
        // Each the bytes a fresh sample makes for its id.
        let mut fresh = Counted(Arc::default());
        let fresh = fresh.grid(-16, 0, 1, SIDE);
        for (level, reply) in &got {
            assert_eq!(level, "minecraft:overworld");
            let id = super::super::reply_id(reply).unwrap();
            assert_eq!(*reply, encode_reply(id, Some(&fresh), &names));
        }
        // Another level, or the same one under another source, is sampled anew.
        let reopened: Arc<dyn LodSource> = Arc::new(Counted(columns.clone()));
        for (level, source) in [
            ("minecraft:the_nether", &source),
            ("minecraft:overworld", &reopened),
        ] {
            let Verdict::Serve(request) = service.request(2, &request(8, -16), at, true, now)
            else {
                panic!("served");
            };
            service.push(Job {
                conn: 2,
                level: level.into(),
                source: source.clone(),
                request,
            });
        }
        assert_eq!(
            replies(&mut service, 2)
                .into_iter()
                .map(|(level, _)| level)
                .collect::<Vec<_>>(),
            ["minecraft:the_nether", "minecraft:overworld"]
        );
        assert_eq!(
            columns.load(std::sync::atomic::Ordering::Relaxed),
            3 * SIDE * SIDE
        );
    }

    /// Far terrain whose decorated chunks come in after `pending` asks.
    struct Decorating {
        pending: Arc<std::sync::atomic::AtomicUsize>,
        asked: Arc<Mutex<Vec<(i32, i32)>>>,
    }
    impl LodSampler for Decorating {
        fn detail_ready(
            &mut self,
            ready: &[(i32, i32)],
            wanted: &[(i32, i32)],
            _center: [i32; 2],
        ) -> Option<bool> {
            *lock(&self.asked) = wanted.to_vec();
            assert!(ready.iter().all(|chunk| wanted.contains(chunk)));
            let left = self.pending.load(std::sync::atomic::Ordering::Relaxed);
            self.pending
                .store(left.saturating_sub(1), std::sync::atomic::Ordering::Relaxed);
            Some(left == 0)
        }
        fn sample(&mut self, _x: i32, _z: i32) -> Option<crate::lod::Surface> {
            None
        }
    }
    impl LodSource for Decorating {
        fn sampler(self: Arc<Self>) -> Box<dyn LodSampler> {
            Box::new(Decorating {
                pending: self.pending.clone(),
                asked: self.asked.clone(),
            })
        }
    }

    #[test]
    fn a_near_tile_is_refused_until_its_chunks_are_decorated() {
        let now = Instant::now();
        let mut service = Service::new(64, Vec::new());
        let pending = Arc::new(std::sync::atomic::AtomicUsize::new(1));
        let asked = Arc::default();
        let source: Arc<dyn LodSource> = Arc::new(Decorating {
            pending: pending.clone(),
            asked: Arc::clone(&asked),
        });
        let mut got = Vec::new();
        for id in [1, 2] {
            let Verdict::Serve(request) =
                service.request(1, &request(id, -16), [0.0; 3], true, now)
            else {
                panic!("served");
            };
            service.push(Job {
                conn: 1,
                level: "minecraft:overworld".into(),
                source: source.clone(),
                request,
            });
            got.extend(replies(&mut service, 1));
        }
        assert_eq!(got.len(), 2);
        // Refused while decorated (asked for again), then served.
        assert_eq!(got[0].1, refusal(1));
        assert_ne!(got[1].1, refusal(2));
        // A tile of 16 one-block cells at x = -16 covers chunk (-1, 0).
        assert_eq!(*lock(&asked), [(-1, 0)]);
    }

    #[test]
    fn a_sampler_that_panics_refuses_the_tile_and_frees_the_slot() {
        let now = Instant::now();
        let mut service = Service::new(64, Vec::new());
        let source: Arc<dyn LodSource> = Arc::new(Brittle);
        let mut replies = Vec::new();
        for (id, x) in [(1, -16), (2, 0)] {
            let Verdict::Serve(request) = service.request(1, &request(id, x), [0.0; 3], true, now)
            else {
                panic!("served");
            };
            service.push(Job {
                conn: 1,
                level: "minecraft:overworld".into(),
                source: source.clone(),
                request,
            });
        }
        let start = Instant::now();
        while replies.len() < 2 && start.elapsed() < Duration::from_secs(10) {
            service.deliver(|_, data| {
                replies.push(std::mem::take(data));
                Delivery::Sent
            });
            thread::sleep(Duration::from_millis(5));
        }
        let refused = |data: &Vec<u8>| data[1] == 1;
        assert_eq!(
            replies.iter().map(refused).collect::<Vec<_>>(),
            [true, false]
        );
        assert_eq!(service.players[&1].in_flight, 0);
    }
}

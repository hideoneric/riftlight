//! Tells the loading screen of a game from the game itself, for the loading
//! screen overlay.
//!
//! The League client reports the same gameflow phase for both, and the Live
//! Client Data API answers "no game yet" while the game loads. It can also
//! miss a request during a game, so one missing answer says nothing.
//! [`GameLoad`] remembers that a game has started until the client says that
//! it is over. It does no I/O and gets the time passed in.

use std::time::{Duration, Instant};

use rl_lcu::GameflowPhase;

/// Polls without data in a row that count as "no data" and not as a hiccup.
pub(crate) const MISSES_TOLERATED: u32 = 3;

/// The loading screen never counts as showing for longer than this, in case
/// the game never answers with data that has a clock.
pub(crate) const LOADING_LIMIT: Duration = Duration::from_secs(5 * 60);

/// Game clock from which the loading screen is gone, in seconds.
const STARTED_AT: f64 = 1.0;

/// True while a game runs, its loading screen and a reconnect included.
pub(crate) fn phase_in_game(phase: &GameflowPhase) -> bool {
    matches!(
        phase,
        GameflowPhase::GameStart | GameflowPhase::InProgress | GameflowPhase::Reconnect
    )
}

/// What one Live Client Data poll says about the loading screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum PollAnswer {
    /// Game data with this game clock.
    Clock(f64),
    /// Game data that does not parse. Only a loaded game sends data.
    Unreadable,
    /// The game says it has no data yet, or it cannot be reached.
    NotReady,
    /// No usable answer: a timeout or a server error.
    Failed,
}

/// What the League client last said.
#[derive(Debug, Clone, Default, PartialEq)]
enum Client {
    /// Nothing: Riftlight just started, or the client is gone.
    #[default]
    Unknown,
    /// No game runs.
    Idle,
    /// A game runs since this moment, as far as Riftlight knows.
    InGame {
        phase: GameflowPhase,
        since: Instant,
    },
}

/// Whether the current game is still on its loading screen.
#[derive(Debug, Clone, Default)]
pub(crate) struct GameLoad {
    client: Client,
    /// Id of the current game, 0 while unknown (custom games may have none).
    game_id: u64,
    /// The current game is past its loading screen.
    started: bool,
    /// The current game was seen before it started, so it is loading until
    /// something says otherwise.
    seen_loading: bool,
    /// "Not ready" answers in a row.
    not_ready: u32,
    /// Id of the last game known to have started, 0 for none. Unlike the
    /// other fields it outlives the game, in case the phase leaves the game
    /// for a moment.
    last_started: u64,
}

impl GameLoad {
    /// The client reported `phase`.
    pub fn phase(&mut self, phase: &GameflowPhase, now: Instant) {
        if !phase_in_game(phase) {
            *self = Self {
                client: Client::Idle,
                last_started: self.last_started,
                ..Self::default()
            };
            return;
        }
        let since = match self.client {
            Client::InGame { since, .. } => since,
            Client::Idle => {
                // A reconnect without a start is to a game that already ran.
                if *phase == GameflowPhase::Reconnect {
                    self.start();
                } else {
                    self.seen_loading = true;
                }
                now
            }
            // Riftlight or the client was started again. Only a game that
            // starts right now is known to be new.
            Client::Unknown => {
                self.not_ready = 0;
                if *phase == GameflowPhase::GameStart {
                    self.game_id = 0;
                    self.started = false;
                    self.seen_loading = true;
                } else if *phase == GameflowPhase::Reconnect && !self.seen_loading {
                    self.start();
                }
                now
            }
        };
        self.client = Client::InGame {
            phase: phase.clone(),
            since,
        };
    }

    /// The client's gameflow session names the game `id`, 0 when it does not.
    pub fn game(&mut self, id: u64, now: Instant) {
        let Client::InGame { since, .. } = &mut self.client else {
            return;
        };
        if id == 0 || id == self.game_id {
            return;
        }
        if self.game_id != 0 {
            // Another game, without a phase in between.
            *since = now;
            self.started = false;
            self.seen_loading = false;
            self.not_ready = 0;
        }
        self.game_id = id;
        if self.started || id == self.last_started {
            self.start();
        }
    }

    /// The League client is gone. The game may still run.
    pub fn client_gone(&mut self) {
        self.client = Client::Unknown;
    }

    /// The Live Client Data API was polled.
    pub fn poll(&mut self, answer: PollAnswer) {
        // The last game's process can answer for a moment after its end.
        if self.client == Client::Idle {
            return;
        }
        self.not_ready = match answer {
            PollAnswer::NotReady => self.not_ready.saturating_add(1),
            _ => 0,
        };
        match answer {
            PollAnswer::Clock(time) if time < STARTED_AT => self.seen_loading = true,
            PollAnswer::Clock(_) | PollAnswer::Unreadable => self.start(),
            PollAnswer::NotReady | PollAnswer::Failed => {}
        }
    }

    fn start(&mut self) {
        self.started = true;
        if self.game_id != 0 {
            self.last_started = self.game_id;
        }
    }

    /// True while the game is on its loading screen. A game that was already
    /// there when Riftlight started counts only after a few "not ready"
    /// answers in a row, because it may be long past its loading screen.
    pub fn loading(&self, now: Instant) -> bool {
        let Client::InGame { phase, since } = &self.client else {
            return false;
        };
        *phase != GameflowPhase::Reconnect
            && !self.started
            && (self.seen_loading || self.not_ready >= MISSES_TOLERATED)
            && now.saturating_duration_since(*since) < LOADING_LIMIT
    }
}

/// Keeps the last game data through a short run of polls without any.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct DataHold {
    holding: bool,
    misses: u32,
}

impl DataHold {
    /// True while the last data still counts.
    pub fn holding(self) -> bool {
        self.holding
    }

    /// Records a poll. Returns true when the data is now gone: after
    /// [`MISSES_TOLERATED`] misses in a row, or at once when the client says
    /// that no game runs (`game_over`).
    pub fn poll(&mut self, has_data: bool, game_over: bool) -> bool {
        if has_data {
            *self = Self {
                holding: true,
                misses: 0,
            };
            return false;
        }
        self.misses = self.misses.saturating_add(1);
        let gone = self.holding && (game_over || self.misses >= MISSES_TOLERATED);
        if gone {
            self.holding = false;
        }
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::GameflowPhase::{
        ChampSelect, EndOfGame, GameStart, InProgress, Lobby, None as NoPhase, Reconnect,
    };
    use super::PollAnswer::{Clock, Failed, NotReady, Unreadable};
    use super::*;

    /// A [`GameLoad`] whose clock stands still unless a test moves it.
    struct Game {
        load: GameLoad,
        now: Instant,
    }

    impl Game {
        fn new() -> Self {
            Self {
                load: GameLoad::default(),
                now: Instant::now(),
            }
        }

        fn phase(&mut self, phase: GameflowPhase) -> bool {
            self.load.phase(&phase, self.now);
            self.loading()
        }

        fn id(&mut self, id: u64) -> bool {
            self.load.game(id, self.now);
            self.loading()
        }

        fn poll(&mut self, answer: PollAnswer) -> bool {
            self.load.poll(answer);
            self.loading()
        }

        fn loading(&self) -> bool {
            self.load.loading(self.now)
        }

        /// A game with this id, from champion select until it has started.
        fn started(id: u64) -> Self {
            let mut g = Self::new();
            assert!(!g.phase(ChampSelect));
            assert!(g.phase(GameStart));
            assert!(g.phase(InProgress));
            assert!(g.id(id));
            assert!(g.poll(NotReady));
            assert!(g.poll(Failed));
            assert!(g.poll(Clock(0.0)));
            assert!(!g.poll(Clock(1.5)));
            g
        }

        fn never_loading_again(&mut self) {
            for answer in [NotReady, NotReady, NotReady, NotReady, Failed, Clock(0.0)] {
                assert!(!self.poll(answer), "{answer:?}");
            }
        }
    }

    #[test]
    fn a_started_game_never_loads_again() {
        Game::started(7).never_loading_again();
        // A custom or practice game without an id.
        Game::started(0).never_loading_again();
    }

    #[test]
    fn a_game_id_that_arrives_late_is_the_same_game() {
        let mut g = Game::started(0);
        assert!(!g.id(7));
        g.never_loading_again();
    }

    #[test]
    fn riftlight_started_during_a_game() {
        let mut g = Game::new();
        assert!(!g.phase(InProgress));
        assert!(!g.id(7));
        // The first polls miss.
        assert!(!g.poll(NotReady));
        assert!(!g.poll(NotReady));
        assert!(!g.poll(Failed));
        assert!(!g.poll(NotReady));
        assert!(!g.poll(Clock(313.0)));
        g.never_loading_again();
    }

    #[test]
    fn riftlight_started_on_the_loading_screen() {
        let mut g = Game::new();
        assert!(!g.phase(InProgress));
        assert!(!g.poll(NotReady));
        assert!(!g.poll(NotReady));
        assert!(g.poll(NotReady));
        assert!(!g.poll(Clock(2.0)));

        let mut g = Game::new();
        assert!(!g.phase(InProgress));
        assert!(g.poll(Clock(0.0)));
    }

    #[test]
    fn reconnect() {
        let mut g = Game::started(7);
        assert!(!g.phase(Reconnect));
        assert!(!g.phase(InProgress));
        g.never_loading_again();

        // Riftlight was started while the player was out of the game.
        let mut g = Game::new();
        assert!(!g.phase(Reconnect));
        assert!(!g.phase(InProgress));
        g.never_loading_again();

        // The restarted client is in the lobby before it offers the game.
        let mut g = Game::new();
        assert!(!g.phase(NoPhase));
        assert!(!g.phase(Reconnect));
        assert!(!g.phase(InProgress));
        g.never_loading_again();

        // The game crashed on its loading screen.
        let mut g = Game::new();
        g.phase(ChampSelect);
        assert!(g.phase(InProgress));
        assert!(!g.phase(Reconnect));
        assert!(g.phase(InProgress));
    }

    #[test]
    fn a_new_game_after_a_remake_loads() {
        for (first, second) in [(7, 8), (0, 0)] {
            let mut g = Game::started(first);
            assert!(!g.phase(EndOfGame));
            // The old game's process still answers.
            assert!(!g.poll(Clock(200.0)));
            assert!(!g.phase(Lobby));
            assert!(g.phase(GameStart));
            assert!(g.id(second));
            assert!(g.poll(NotReady));
            assert!(!g.poll(Clock(1.0)));
        }
    }

    #[test]
    fn a_phase_that_leaves_the_game_for_a_moment() {
        let mut g = Game::started(7);
        assert!(!g.phase(NoPhase));
        g.phase(InProgress);
        assert!(!g.id(7));
        g.never_loading_again();
    }

    #[test]
    fn the_client_restarts_during_a_game() {
        for id in [7, 0] {
            let mut g = Game::started(id);
            g.load.client_gone();
            assert!(!g.loading());
            assert!(!g.phase(InProgress));
            assert!(!g.id(id));
            g.never_loading_again();
        }

        // It comes back in another game.
        let mut g = Game::started(7);
        g.load.client_gone();
        assert!(!g.phase(InProgress));
        assert!(!g.id(8));
        assert!(g.poll(Clock(0.0)));

        let mut g = Game::started(0);
        g.load.client_gone();
        assert!(g.phase(GameStart));

        // The game was noticed before the client.
        let mut g = Game::new();
        assert!(!g.poll(Clock(313.0)));
        assert!(!g.phase(InProgress));
        assert!(!g.id(7));
        g.never_loading_again();
    }

    #[test]
    fn spectating_a_running_game() {
        let mut g = Game::new();
        g.phase(Lobby);
        assert!(g.phase(InProgress));
        assert!(g.poll(NotReady));
        assert!(!g.poll(Clock(840.0)));
        g.never_loading_again();

        // A phase this version does not know is not a game.
        let mut g = Game::new();
        assert!(!g.phase(GameflowPhase::Unknown("Spectating".into())));
        assert!(!g.poll(NotReady));
    }

    #[test]
    fn a_game_without_readable_data() {
        let mut g = Game::new();
        g.phase(ChampSelect);
        assert!(g.phase(InProgress));
        assert!(!g.poll(Unreadable));
        g.never_loading_again();

        // No answer at all: the time limit ends the loading screen.
        let mut g = Game::new();
        g.phase(ChampSelect);
        assert!(g.phase(InProgress));
        g.now += LOADING_LIMIT - Duration::from_secs(1);
        assert!(g.poll(NotReady));
        g.now += Duration::from_secs(1);
        assert!(!g.poll(NotReady));
    }

    #[test]
    fn data_survives_a_hiccup() {
        let mut hold = DataHold::default();
        // Nothing to lose yet.
        assert!(!hold.poll(false, false));
        assert!(!hold.poll(true, false));
        for _ in 0..3 {
            assert!(!hold.poll(false, false));
            assert!(!hold.poll(false, false));
            assert!(hold.holding());
            assert!(!hold.poll(true, false));
        }
        assert!(!hold.poll(false, false));
        assert!(!hold.poll(false, false));
        assert!(hold.poll(false, false));
        assert!(!hold.holding());
        // Reported once.
        assert!(!hold.poll(false, false));

        // After the game one miss is enough.
        assert!(!hold.poll(true, true));
        assert!(hold.poll(false, true));
    }

    #[test]
    fn in_game_phases() {
        assert!(phase_in_game(&InProgress));
        assert!(phase_in_game(&Reconnect));
        assert!(phase_in_game(&GameStart));
        assert!(!phase_in_game(&ChampSelect));
        assert!(!phase_in_game(&EndOfGame));
    }
}

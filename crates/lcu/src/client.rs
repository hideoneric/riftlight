//! REST client for the League Client API.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::Engine as _;
use reqwest::header::{ACCEPT, AUTHORIZATION, HeaderMap, HeaderValue};
use reqwest::{Method, StatusCode, Url};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::discovery::Credentials;
use crate::error::{LcuError, Result};
use crate::models::{
    ActionPatch, Challenge, ChampSelectSession, ChampionMastery, ChatConversation, ChatMessage,
    EogStatsBlock, GameTimeline, GameflowPhase, GameflowSession, ItemSets, Lobby, MatchHistory,
    MatchHistoryGame, MySelection, NewPerkPage, PerkInventory, PerkPage, RankedStats, ReadyCheck,
    RegionLocale, Summoner,
};

/// The only host the client talks to.
pub const LCU_HOST: &str = "127.0.0.1";

const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Error bodies longer than this are truncated in [`LcuError::Http`].
const MAX_ERROR_BODY: usize = 2048;

/// `Basic` authorization header value for `riot:<token>`.
pub(crate) fn basic_auth_value(token: &str) -> String {
    let encoded = base64::engine::general_purpose::STANDARD.encode(format!("riot:{token}"));
    format!("Basic {encoded}")
}

/// HTTP client for `https://127.0.0.1:<port>`.
///
/// The League Client serves a certificate signed by Riot's own root, so
/// certificate checks are off for this client. To keep that safe it only
/// ever sends requests to `127.0.0.1` on the credential's port and never
/// follows redirects.
///
/// Cloning is cheap; clones share the connection pool.
#[derive(Clone)]
pub struct LcuClient {
    http: reqwest::Client,
    base: Url,
    port: u16,
    install_dir: Option<PathBuf>,
}

impl std::fmt::Debug for LcuClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LcuClient")
            .field("base", &self.base.as_str())
            .finish()
    }
}

impl LcuClient {
    /// Builds a client for the given credentials.
    pub fn new(creds: Credentials) -> Result<Self> {
        let mut auth = HeaderValue::from_str(&basic_auth_value(&creds.token))
            .map_err(|e| LcuError::Setup(format!("invalid token: {e}")))?;
        auth.set_sensitive(true);
        let mut headers = HeaderMap::new();
        headers.insert(AUTHORIZATION, auth);
        headers.insert(ACCEPT, HeaderValue::from_static("application/json"));

        let http = reqwest::Client::builder()
            .default_headers(headers)
            .tls_danger_accept_invalid_certs(true)
            .redirect(reqwest::redirect::Policy::none())
            .no_proxy()
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(REQUEST_TIMEOUT)
            .build()
            .map_err(|e| LcuError::Setup(e.to_string()))?;
        let base = base_url(creds.port)?;
        Ok(Self {
            http,
            base,
            port: creds.port,
            install_dir: creds.install_dir,
        })
    }

    /// Port this client talks to.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Folder League is installed in, when known.
    pub fn install_dir(&self) -> Option<&Path> {
        self.install_dir.as_deref()
    }

    /// Resolves `path` against the base URL. See [`build_url`].
    pub fn url(&self, path: &str) -> Result<Url> {
        build_url(&self.base, path)
    }

    async fn send(&self, method: Method, path: &str, body: Option<Vec<u8>>) -> Result<Vec<u8>> {
        let url = self.url(path)?;
        tracing::trace!(%method, path, "LCU request");
        let mut req = self.http.request(method, url);
        if let Some(body) = body {
            req = req
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(body);
        }
        let resp = req.send().await.map_err(LcuError::Transport)?;
        let status = resp.status();
        let bytes = resp.bytes().await.map_err(LcuError::Transport)?;
        check_status(status, path, &bytes)?;
        Ok(bytes.to_vec())
    }

    async fn send_json<B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: &B,
    ) -> Result<Vec<u8>> {
        let body = serde_json::to_vec(body).map_err(|source| LcuError::Encode {
            path: path.to_owned(),
            source,
        })?;
        self.send(method, path, Some(body)).await
    }

    /// `GET path`, decoded as `T`.
    pub async fn get<T: DeserializeOwned>(&self, path: &str) -> Result<T> {
        let bytes = self.send(Method::GET, path, None).await?;
        decode(path, &bytes)
    }

    /// `GET path`, with 404 mapped to `None`.
    pub async fn get_opt<T: DeserializeOwned>(&self, path: &str) -> Result<Option<T>> {
        match self.get(path).await {
            Ok(v) => Ok(Some(v)),
            Err(LcuError::NotFound { .. }) => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// `POST path` with a JSON body, decoded as `T` (use `()` or
    /// `serde_json::Value` when the response does not matter).
    pub async fn post<B: Serialize + ?Sized, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        let bytes = self.send_json(Method::POST, path, body).await?;
        decode(path, &bytes)
    }

    /// `PUT path` with a JSON body, decoded as `T`.
    pub async fn put<B: Serialize + ?Sized, T: DeserializeOwned>(
        &self,
        path: &str,
        body: &B,
    ) -> Result<T> {
        let bytes = self.send_json(Method::PUT, path, body).await?;
        decode(path, &bytes)
    }

    /// `PATCH path` with a JSON body. The response body is ignored.
    pub async fn patch<B: Serialize + ?Sized>(&self, path: &str, body: &B) -> Result<()> {
        self.send_json(Method::PATCH, path, body).await.map(drop)
    }

    /// `DELETE path`. The response body is ignored.
    pub async fn delete(&self, path: &str) -> Result<()> {
        self.send(Method::DELETE, path, None).await.map(drop)
    }

    // ------------------------------------------------------------ summoner

    /// The logged-in summoner. Fails with `NotFound` before login.
    pub async fn current_summoner(&self) -> Result<Summoner> {
        self.get("/lol-summoner/v1/current-summoner").await
    }

    /// A summoner by PUUID.
    pub async fn summoner_by_puuid(&self, puuid: &str) -> Result<Summoner> {
        self.get(&format!(
            "/lol-summoner/v2/summoners/puuid/{}",
            encode_segment(puuid)
        ))
        .await
    }

    /// A summoner by summoner id.
    pub async fn summoner_by_id(&self, summoner_id: u64) -> Result<Summoner> {
        self.get(&format!("/lol-summoner/v1/summoners/{summoner_id}"))
            .await
    }

    // ------------------------------------------------------------ gameflow

    /// The language the client and the game run in.
    pub async fn region_locale(&self) -> Result<RegionLocale> {
        self.get("/riotclient/region-locale").await
    }

    /// Current gameflow phase.
    pub async fn gameflow_phase(&self) -> Result<GameflowPhase> {
        self.get("/lol-gameflow/v1/gameflow-phase").await
    }

    /// Current gameflow session, `None` when the client has none.
    pub async fn gameflow_session(&self) -> Result<Option<GameflowSession>> {
        self.get_opt("/lol-gameflow/v1/session").await
    }

    // ------------------------------------------------------------ champ select

    /// Champ select session, `None` outside champ select.
    pub async fn champ_select_session(&self) -> Result<Option<ChampSelectSession>> {
        self.get_opt("/lol-champ-select/v1/session").await
    }

    /// Sets the local player's summoner spells during champ select.
    pub async fn set_summoner_spells(&self, spell1: u64, spell2: u64) -> Result<()> {
        let body = MySelection {
            spell1_id: Some(spell1),
            spell2_id: Some(spell2),
            selected_skin_id: None,
        };
        self.patch("/lol-champ-select/v1/session/my-selection", &body)
            .await
    }

    /// Puts `champion_id` into a champ select action of the local player
    /// (a ban or pick). With `completed` false the client only shows it as
    /// the player's hover or intent; with `completed` true the same request
    /// locks it in or bans it, which only works while the action is in
    /// progress.
    pub async fn set_champ_select_action(
        &self,
        action_id: i64,
        champion_id: i64,
        completed: bool,
    ) -> Result<()> {
        self.patch(
            &format!("/lol-champ-select/v1/session/actions/{action_id}"),
            &ActionPatch {
                champion_id,
                completed,
            },
        )
        .await
    }

    /// Takes a champion from the ARAM bench.
    pub async fn bench_swap(&self, champion_id: i64) -> Result<()> {
        self.send(
            Method::POST,
            &format!("/lol-champ-select/v1/session/bench/swap/{champion_id}"),
            None,
        )
        .await
        .map(drop)
    }

    /// Asks a teammate to trade champions (`trades[].id` of the session).
    pub async fn request_trade(&self, trade_id: i64) -> Result<()> {
        self.send(
            Method::POST,
            &format!("/lol-champ-select/v1/session/trades/{trade_id}/request"),
            None,
        )
        .await
        .map(drop)
    }

    // ------------------------------------------------------------ chat

    /// Open chat conversations, including the champ select room.
    pub async fn chat_conversations(&self) -> Result<Vec<ChatConversation>> {
        self.get("/lol-chat/v1/conversations").await
    }

    /// Sends a chat message to a conversation.
    pub async fn send_chat_message(&self, conversation_id: &str, body: &str) -> Result<()> {
        let message = ChatMessage {
            body: body.to_owned(),
            kind: "chat",
        };
        self.send_json(
            Method::POST,
            &format!(
                "/lol-chat/v1/conversations/{}/messages",
                encode_segment(conversation_id)
            ),
            &message,
        )
        .await
        .map(drop)
    }

    // ------------------------------------------------------------ ready check

    /// Ready check state, `None` when no ready check is running.
    pub async fn ready_check(&self) -> Result<Option<ReadyCheck>> {
        self.get_opt("/lol-matchmaking/v1/ready-check").await
    }

    /// Accepts the current ready check.
    pub async fn accept_ready_check(&self) -> Result<()> {
        self.send(Method::POST, "/lol-matchmaking/v1/ready-check/accept", None)
            .await
            .map(drop)
    }

    // ------------------------------------------------------------ perks

    /// All rune pages, including the read-only preset pages.
    pub async fn perk_pages(&self) -> Result<Vec<PerkPage>> {
        self.get("/lol-perks/v1/pages").await
    }

    /// The selected rune page, `None` if the client reports none.
    pub async fn current_perk_page(&self) -> Result<Option<PerkPage>> {
        self.get_opt("/lol-perks/v1/currentpage").await
    }

    /// Creates a rune page and returns it with its new id.
    pub async fn create_perk_page(&self, page: &NewPerkPage) -> Result<PerkPage> {
        self.post("/lol-perks/v1/pages", page).await
    }

    /// Overwrites an existing editable rune page in place
    /// (`PUT /lol-perks/v1/pages/{id}`). The response body is ignored.
    pub async fn update_perk_page(&self, page: &PerkPage) -> Result<()> {
        self.send_json(
            Method::PUT,
            &format!("/lol-perks/v1/pages/{}", page.id),
            page,
        )
        .await
        .map(drop)
    }

    /// Deletes a rune page.
    pub async fn delete_perk_page(&self, id: i64) -> Result<()> {
        self.delete(&format!("/lol-perks/v1/pages/{id}")).await
    }

    /// Selects a rune page by id.
    pub async fn set_current_perk_page(&self, id: i64) -> Result<()> {
        self.send_json(Method::PUT, "/lol-perks/v1/currentpage", &id)
            .await
            .map(drop)
    }

    /// Rune page limits of the account.
    pub async fn perk_inventory(&self) -> Result<PerkInventory> {
        self.get("/lol-perks/v1/inventory").await
    }

    // ------------------------------------------------------------ item sets

    /// All item sets of a summoner.
    pub async fn item_sets(&self, summoner_id: u64) -> Result<ItemSets> {
        self.get(&item_sets_path(summoner_id)).await
    }

    /// Replaces all item sets of a summoner. Read with [`Self::item_sets`]
    /// first and keep sets you did not create.
    pub async fn put_item_sets(&self, summoner_id: u64, sets: &ItemSets) -> Result<()> {
        self.send_json(Method::PUT, &item_sets_path(summoner_id), sets)
            .await
            .map(drop)
    }

    // ------------------------------------------------------------ ranked

    /// Ranked stats of the logged-in player.
    pub async fn current_ranked_stats(&self) -> Result<RankedStats> {
        self.get("/lol-ranked/v1/current-ranked-stats").await
    }

    /// Ranked stats of any player by PUUID.
    pub async fn ranked_stats(&self, puuid: &str) -> Result<RankedStats> {
        self.get(&format!(
            "/lol-ranked/v1/ranked-stats/{}",
            encode_segment(puuid)
        ))
        .await
    }

    // ------------------------------------------------------------ mastery

    /// Champion mastery of any player by summoner id.
    pub async fn champion_masteries(&self, summoner_id: u64) -> Result<Vec<ChampionMastery>> {
        self.get(&format!(
            "/lol-collections/v1/inventories/{summoner_id}/champion-mastery"
        ))
        .await
    }

    // ------------------------------------------------------------ challenges

    /// The logged-in player's challenges by challenge id.
    pub async fn challenges(&self) -> Result<HashMap<String, Challenge>> {
        self.get("/lol-challenges/v1/challenges/local-player").await
    }

    // ------------------------------------------------------------ match history

    /// Match history of a player, games `beg..=end` (newest first, 0-based).
    pub async fn match_history(&self, puuid: &str, beg: u32, end: u32) -> Result<MatchHistory> {
        self.get(&match_history_path(Some(puuid), beg, end)).await
    }

    /// Match history of the logged-in player.
    pub async fn current_match_history(&self, beg: u32, end: u32) -> Result<MatchHistory> {
        self.get(&match_history_path(None, beg, end)).await
    }

    // ------------------------------------------------------------ end of game, lobby

    /// `GET /lol-match-history/v1/games/{gameId}`: a full game with every
    /// participant's stats and both teams.
    pub async fn game(&self, game_id: u64) -> Result<MatchHistoryGame> {
        self.get(&format!("/lol-match-history/v1/games/{game_id}"))
            .await
    }

    /// `GET /lol-match-history/v1/game-timelines/{gameId}`: per-minute
    /// frames and events of a game.
    pub async fn game_timeline(&self, game_id: u64) -> Result<GameTimeline> {
        self.get(&format!("/lol-match-history/v1/game-timelines/{game_id}"))
            .await
    }

    /// End of game stats of the last game, `None` when there are none.
    pub async fn eog_stats_block(&self) -> Result<Option<EogStatsBlock>> {
        self.get_opt("/lol-end-of-game/v1/eog-stats-block").await
    }

    /// Current lobby, `None` when not in a lobby.
    pub async fn lobby(&self) -> Result<Option<Lobby>> {
        self.get_opt("/lol-lobby/v2/lobby").await
    }
}

/// `https://127.0.0.1:<port>/`.
pub(crate) fn base_url(port: u16) -> Result<Url> {
    Url::parse(&format!("https://{LCU_HOST}:{port}/"))
        .map_err(|e| LcuError::Setup(format!("bad base URL: {e}")))
}

/// Joins an absolute request path (with optional query) onto `base`.
///
/// Rejects anything that would leave `https://127.0.0.1:<port>`: relative
/// paths, scheme-relative `//host` paths and full URLs.
pub fn build_url(base: &Url, path: &str) -> Result<Url> {
    if !path.starts_with('/') || path.starts_with("//") || path.contains('\\') {
        return Err(LcuError::InvalidPath(path.to_owned()));
    }
    let url = base
        .join(path)
        .map_err(|_| LcuError::InvalidPath(path.to_owned()))?;
    if url.scheme() != "https"
        || url.host_str() != Some(LCU_HOST)
        || url.port() != base.port()
        || !url.username().is_empty()
    {
        return Err(LcuError::InvalidPath(path.to_owned()));
    }
    Ok(url)
}

/// Maps a response status to an error. 2xx passes.
pub(crate) fn check_status(status: StatusCode, path: &str, body: &[u8]) -> Result<()> {
    if status.is_success() {
        return Ok(());
    }
    if status == StatusCode::NOT_FOUND {
        return Err(LcuError::NotFound {
            path: path.to_owned(),
        });
    }
    let mut body = String::from_utf8_lossy(body).into_owned();
    if body.len() > MAX_ERROR_BODY {
        let mut cut = MAX_ERROR_BODY;
        while !body.is_char_boundary(cut) {
            cut -= 1;
        }
        body.truncate(cut);
        body.push('…');
    }
    Err(LcuError::Http {
        status: status.as_u16(),
        path: path.to_owned(),
        body,
    })
}

/// Decodes a JSON body. An empty body (e.g. 204) decodes as `null`, so `()`
/// and `Option<T>` work.
pub(crate) fn decode<T: DeserializeOwned>(path: &str, bytes: &[u8]) -> Result<T> {
    let bytes: &[u8] = if bytes.iter().all(u8::is_ascii_whitespace) {
        b"null"
    } else {
        bytes
    };
    serde_json::from_slice(bytes).map_err(|source| LcuError::Decode {
        path: path.to_owned(),
        source,
    })
}

/// Percent-encodes one path segment (RFC 3986 unreserved characters pass).
fn encode_segment(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn item_sets_path(summoner_id: u64) -> String {
    format!("/lol-item-sets/v1/item-sets/{summoner_id}/sets")
}

fn match_history_path(puuid: Option<&str>, beg: u32, end: u32) -> String {
    let who = puuid.map_or_else(|| "current-summoner".to_owned(), encode_segment);
    format!("/lol-match-history/v1/products/lol/{who}/matches?begIndex={beg}&endIndex={end}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creds(port: u16) -> Credentials {
        Credentials {
            port,
            token: "tok".into(),
            pid: None,
            install_dir: None,
        }
    }

    #[test]
    fn auth_header() {
        // base64("riot:tok")
        assert_eq!(basic_auth_value("tok"), "Basic cmlvdDp0b2s=");
    }

    #[test]
    fn url_building() {
        let base = base_url(54321).unwrap();
        assert_eq!(
            build_url(&base, "/lol-summoner/v1/current-summoner")
                .unwrap()
                .as_str(),
            "https://127.0.0.1:54321/lol-summoner/v1/current-summoner"
        );
        assert_eq!(
            build_url(&base, &match_history_path(Some("ab-12"), 0, 19))
                .unwrap()
                .as_str(),
            "https://127.0.0.1:54321/lol-match-history/v1/products/lol/ab-12/matches?begIndex=0&endIndex=19"
        );
        assert_eq!(
            match_history_path(None, 5, 9),
            "/lol-match-history/v1/products/lol/current-summoner/matches?begIndex=5&endIndex=9"
        );
        assert_eq!(item_sets_path(42), "/lol-item-sets/v1/item-sets/42/sets");
    }

    #[test]
    fn url_rejects_other_hosts() {
        let base = base_url(54321).unwrap();
        for bad in [
            "lol-summoner/v1/current-summoner",
            "//evil.example/x",
            "https://evil.example/x",
            "/\\evil.example/x",
            "",
        ] {
            assert!(
                matches!(build_url(&base, bad), Err(LcuError::InvalidPath(_))),
                "{bad:?} should be rejected"
            );
        }
        // `..` stays on the same origin, which is fine.
        assert_eq!(
            build_url(&base, "/a/../b").unwrap().as_str(),
            "https://127.0.0.1:54321/b"
        );
    }

    #[test]
    fn segment_encoding() {
        assert_eq!(encode_segment("abc-DEF_1.~"), "abc-DEF_1.~");
        assert_eq!(encode_segment("a/b c?"), "a%2Fb%20c%3F");
    }

    #[test]
    fn status_mapping() {
        assert!(check_status(StatusCode::OK, "/x", b"").is_ok());
        assert!(check_status(StatusCode::NO_CONTENT, "/x", b"").is_ok());
        let e = check_status(StatusCode::NOT_FOUND, "/x", b"{}").unwrap_err();
        assert!(e.is_not_found());
        let e = check_status(
            StatusCode::INTERNAL_SERVER_ERROR,
            "/lol-perks/v1/pages",
            br#"{"errorCode":"RPC_ERROR","httpStatus":500,"message":"Max pages reached"}"#,
        )
        .unwrap_err();
        match e {
            LcuError::Http { status, path, body } => {
                assert_eq!(status, 500);
                assert_eq!(path, "/lol-perks/v1/pages");
                assert!(body.contains("Max pages reached"));
            }
            other => panic!("unexpected {other:?}"),
        }
        let long = vec![b'a'; MAX_ERROR_BODY * 2];
        match check_status(StatusCode::BAD_REQUEST, "/x", &long).unwrap_err() {
            LcuError::Http { body, .. } => assert!(body.len() <= MAX_ERROR_BODY + 3),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn decoding() {
        let () = decode("/x", b"").unwrap();
        let v: Option<i64> = decode("/x", b"  ").unwrap();
        assert_eq!(v, None);
        let p: GameflowPhase = decode("/x", b"\"Lobby\"").unwrap();
        assert_eq!(p, GameflowPhase::Lobby);
        let e = decode::<Summoner>("/x", b"not json").unwrap_err();
        assert!(matches!(e, LcuError::Decode { .. }));
    }

    #[test]
    fn client_rejects_bad_paths_without_network() {
        let client = LcuClient::new(creds(54321)).unwrap();
        assert!(client.url("//evil.example/").is_err());
        assert!(!format!("{client:?}").contains("tok"));
    }

    #[tokio::test]
    async fn transport_error_when_nothing_listens() {
        // Grab a free port, then close it so the connection is refused.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        drop(listener);
        let client = LcuClient::new(creds(port)).unwrap();
        let err = client.gameflow_phase().await.unwrap_err();
        assert!(matches!(err, LcuError::Transport(_)), "got {err:?}");
    }

    #[tokio::test]
    async fn transport_error_on_plain_http_server() {
        // A plaintext server cannot complete the TLS handshake.
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 404 Not Found\r\ncontent-length: 0\r\n\r\n")
                    .await;
            }
        });
        let client = LcuClient::new(creds(port)).unwrap();
        let err = client.lobby().await.unwrap_err();
        assert!(matches!(err, LcuError::Transport(_)), "got {err:?}");
    }
}

//! Google Calendar, read-only: sign in through the browser (OAuth 2.0 for desktop apps, loopback
//! redirect, PKCE) and read today's events. Requests go to Google only, straight from this PC.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use keel_core::dates::{NaiveDate, add_days, parse_iso_date};
use keel_core::ical::Event;
use serde::Serialize;
use serde_json::{Value, json};
use tauri::{AppHandle, Manager, State, Url};
use tauri_plugin_opener::OpenerExt;

use crate::{Keel, Screen, ask, build_screen};

pub const SCOPES: &str = "https://www.googleapis.com/auth/calendar.calendarlist.readonly https://www.googleapis.com/auth/calendar.events.readonly";
pub const CANCELLED: &str = "Sign-in cancelled.";
const TOO_LONG: &str = "Google sign-in took too long. Try again.";
const DENIED: &str = "Google sign-in was not allowed, so nothing is connected.";
const BOTH_BOXES: &str =
    "Tick both boxes on Google's page, so Narai can list your calendars and read events.";
const AUTH: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const TOKEN: &str = "https://oauth2.googleapis.com/token";
const REVOKE: &str = "https://oauth2.googleapis.com/revoke";
const API: &str = "https://www.googleapis.com/calendar/v3";
/// Calendar list or events pages followed, 250 entries each.
const PAGES: usize = 10;

#[derive(Clone)]
pub struct Config {
    id: String,
    secret: String,
    auth: String,
    token: String,
    revoke: String,
    api: String,
    https_only: bool,
    /// The name of the refresh token in the Windows Credential Manager.
    pub key_name: &'static str,
}

impl Config {
    /// The test server on this PC instead of Google, with its own stored token.
    #[cfg(any(test, debug_assertions))]
    pub fn stand_in(port: u16) -> Config {
        let at = |path: &str| format!("http://127.0.0.1:{port}/{path}");
        Config {
            id: "test".into(),
            secret: "test".into(),
            auth: at("auth"),
            token: at("token"),
            revoke: at("revoke"),
            api: at("calendar/v3"),
            https_only: false,
            key_name: "google-refresh-token-test",
        }
    }
}

/// None where there is nothing to connect with: a build with no Google client, or Linux, which
/// has no safe place for the token yet.
pub fn config() -> Option<Config> {
    if !cfg!(windows) {
        return None;
    }
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("NARAI_TEST_GOOGLE")
        .ok()
        .and_then(|p| p.parse().ok())
    {
        return Some(Config::stand_in(port));
    }
    let set = |v: Option<&'static str>| v.filter(|v| !v.is_empty());
    Some(Config {
        id: set(option_env!("NARAI_GOOGLE_CLIENT_ID"))?.into(),
        // Not confidential for a desktop app: Google ships it inside every install. PKCE protects.
        secret: set(option_env!("NARAI_GOOGLE_CLIENT_SECRET"))?.into(),
        auth: AUTH.into(),
        token: TOKEN.into(),
        revoke: REVOKE.into(),
        api: API.into(),
        https_only: true,
        key_name: "google-refresh-token",
    })
}

#[derive(Clone)]
pub struct Access {
    token: String,
    until: Instant,
}

pub struct Tokens {
    pub access: Access,
    pub refresh: String,
}

#[derive(Clone)]
pub struct Calendar {
    pub id: String,
    pub name: String,
    pub primary: bool,
}

#[derive(Debug, PartialEq)]
pub enum Fail {
    /// The sign-in expired or was revoked: only signing in again helps.
    Ended,
    /// This calendar is no longer there.
    Gone,
    Temporary,
}

/// The user's day: its date, its ends as RFC 3339, and how an RFC 3339 time reads on the local
/// clock (date and minute after midnight).
pub struct Day {
    pub date: NaiveDate,
    pub min: String,
    pub max: String,
    pub local: fn(&str) -> Option<(NaiveDate, u16)>,
}

#[derive(Default)]
pub struct Session {
    /// Goes up on connect, disconnect and a change of calendars, so a late answer is dropped.
    pub epoch: u64,
    pub access: Option<Access>,
    pub ended: bool,
    pub calendars: Vec<Calendar>,
}

#[derive(Default)]
pub struct Today {
    pub events: Vec<Event>,
    pub offline: bool,
    pub ended: bool,
}

fn agent(cfg: &Config) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .https_only(cfg.https_only)
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .build();
    ureq::Agent::new_with_config(config)
}

/// Status and JSON body, at most 2 MB of it. A body that is not JSON reads as null.
fn answer(
    sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
) -> Result<(u16, Value), Fail> {
    let mut response = sent.map_err(|_| Fail::Temporary)?;
    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(2_000_000)
        .read_to_string()
        .map_err(|_| Fail::Temporary)?;
    Ok((status, serde_json::from_str(&body).unwrap_or(Value::Null)))
}

fn post(cfg: &Config, url: &str, form: &[(&str, &str)]) -> Result<(u16, Value), Fail> {
    answer(agent(cfg).post(url).send_form(form.iter().copied()))
}

fn access_of(body: &Value) -> Option<Access> {
    let lasts = body["expires_in"].as_u64().unwrap_or(3600).min(86_400);
    Some(Access {
        token: body["access_token"].as_str()?.into(),
        until: Instant::now() + Duration::from_secs(lasts.saturating_sub(60)),
    })
}

/// The kept access token, or a new one.
fn access(cfg: &Config, refresh: &str, session: &Mutex<Session>) -> Result<String, Fail> {
    let epoch = {
        let s = session.lock().unwrap();
        if s.ended {
            return Err(Fail::Ended);
        }
        if let Some(a) = s.access.as_ref().filter(|a| a.until > Instant::now()) {
            return Ok(a.token.clone());
        }
        s.epoch
    };
    let (status, body) = post(
        cfg,
        &cfg.token,
        &[
            ("client_id", &cfg.id),
            ("client_secret", &cfg.secret),
            ("refresh_token", refresh),
            ("grant_type", "refresh_token"),
        ],
    )?;
    let mut s = session.lock().unwrap();
    let same = s.epoch == epoch;
    if body["error"] == "invalid_grant" {
        s.ended |= same;
        return Err(Fail::Ended);
    }
    let new = access_of(&body)
        .filter(|_| status == 200)
        .ok_or(Fail::Temporary)?;
    let token = new.token.clone();
    if same {
        s.access = Some(new);
    }
    Ok(token)
}

/// One GET of the Calendar API. A refused access token is replaced once.
fn get(cfg: &Config, refresh: &str, session: &Mutex<Session>, url: &Url) -> Result<Value, Fail> {
    for again in [true, false] {
        let token = access(cfg, refresh, session)?;
        let sent = agent(cfg)
            .get(url.as_str())
            .header("Authorization", format!("Bearer {token}"))
            .call();
        match answer(sent)? {
            (200, body) if body.is_object() => return Ok(body),
            (401, _) if again => session.lock().unwrap().access = None,
            (404 | 410, _) => return Err(Fail::Gone),
            _ => break,
        }
    }
    Err(Fail::Temporary)
}

/// The `items` of every page of a list.
fn pages(
    cfg: &Config,
    refresh: &str,
    session: &Mutex<Session>,
    path: &[&str],
    query: &[(&str, &str)],
) -> Result<Vec<Value>, Fail> {
    let mut url = Url::parse(&cfg.api).map_err(|_| Fail::Temporary)?;
    // Encodes what a calendar id may hold, such as "#".
    url.path_segments_mut()
        .map_err(|()| Fail::Temporary)?
        .extend(path);
    let mut items = Vec::new();
    let mut next: Option<String> = None;
    for _ in 0..PAGES {
        let mut page = url.clone();
        page.query_pairs_mut()
            .extend_pairs(query)
            .append_pair("maxResults", "250");
        if let Some(token) = &next {
            page.query_pairs_mut().append_pair("pageToken", token);
        }
        let mut body = get(cfg, refresh, session, &page)?;
        if let Value::Array(found) = body["items"].take() {
            items.extend(found);
        }
        next = body["nextPageToken"].as_str().map(str::to_string);
        if next.is_none() {
            break;
        }
    }
    Ok(items)
}

pub fn calendars(
    cfg: &Config,
    refresh: &str,
    session: &Mutex<Session>,
) -> Result<Vec<Calendar>, Fail> {
    let fields = "nextPageToken,items(id,summary,summaryOverride,primary)";
    let items = pages(
        cfg,
        refresh,
        session,
        &["users", "me", "calendarList"],
        &[("fields", fields)],
    )?;
    Ok(items
        .iter()
        .filter_map(|c| {
            let id = c["id"].as_str()?;
            Some(Calendar {
                id: id.into(),
                name: c["summaryOverride"]
                    .as_str()
                    .or_else(|| c["summary"].as_str())
                    .unwrap_or(id)
                    .into(),
                primary: c["primary"].as_bool().unwrap_or(false),
            })
        })
        .collect())
}

/// One event as the list shows it, if it belongs to the day. The same rules as for iCal feeds:
/// all-day events cover every day up to their end, timed ones show on the day they start.
fn event(item: &Value, day: &Day) -> Option<Event> {
    if item["status"] == "cancelled" {
        return None;
    }
    let (start_minute, end_minute) = if let Some(first) = item["start"]["date"].as_str() {
        // The end of an all-day event is the day after its last.
        let end = item["end"]["date"].as_str().and_then(parse_iso_date)?;
        (parse_iso_date(first)? <= day.date && day.date < end).then_some((None, None))?
    } else {
        let (date, from) = (day.local)(item["start"]["dateTime"].as_str()?)?;
        if date != day.date {
            return None;
        }
        let to = item["end"]["dateTime"]
            .as_str()
            .and_then(day.local)
            .map(|(d, m)| if d > date { 1440 } else { m.max(from) });
        (Some(from), to)
    };
    Some(Event {
        start_minute,
        end_minute,
        title: item["summary"].as_str().unwrap_or("(No title)").into(),
    })
}

fn fetch(
    cfg: &Config,
    refresh: &str,
    session: &Mutex<Session>,
    chosen: &[String],
    day: &Day,
) -> Result<Vec<Event>, Fail> {
    let query = [
        ("singleEvents", "true"),
        ("timeMin", day.min.as_str()),
        ("timeMax", day.max.as_str()),
        ("fields", "nextPageToken,items(status,summary,start,end)"),
    ];
    let mut events = Vec::new();
    for id in chosen {
        match pages(cfg, refresh, session, &["calendars", id, "events"], &query) {
            Ok(items) => events.extend(items.iter().filter_map(|i| event(i, day))),
            Err(Fail::Gone) => {}
            Err(e) => return Err(e),
        }
    }
    events.sort_by(|a, b| (a.start_minute, &a.title).cmp(&(b.start_minute, &b.title)));
    Ok(events)
}

type Kept = (String, Vec<(Option<u16>, Option<u16>, String)>);

fn keep(cache: &Path, date: NaiveDate, events: &[Event]) -> std::io::Result<()> {
    let list: Vec<_> = events
        .iter()
        .map(|e| json!([e.start_minute, e.end_minute, e.title]))
        .collect();
    if let Some(dir) = cache.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = cache.with_extension("tmp");
    std::fs::write(&tmp, json!([date.to_string(), list]).to_string())?;
    std::fs::rename(tmp, cache)
}

fn kept(cache: &Path, date: NaiveDate) -> Vec<Event> {
    let read = std::fs::read(cache).ok();
    let Some((day, list)) = read.and_then(|b| serde_json::from_slice::<Kept>(&b).ok()) else {
        return Vec::new();
    };
    if day != date.to_string() {
        return Vec::new();
    }
    list.into_iter()
        .map(|(start_minute, end_minute, title)| Event {
            start_minute,
            end_minute,
            title,
        })
        .collect()
}

/// Today's events of the chosen calendars. Never fails: the last good answer of the same day
/// stands in.
pub fn today(
    cfg: &Config,
    refresh: &str,
    session: &Mutex<Session>,
    chosen: &[String],
    day: &Day,
    cache: &Path,
) -> Today {
    let epoch = session.lock().unwrap().epoch;
    let fetched = fetch(cfg, refresh, session, chosen, day);
    // Held while the file is touched, so a disconnect cannot slip in between.
    let s = session.lock().unwrap();
    if s.epoch != epoch {
        return Today::default();
    }
    match fetched {
        Ok(events) => {
            // Without the file only the offline copy is missing.
            let _ = keep(cache, day.date, &events);
            Today {
                events,
                ..Today::default()
            }
        }
        Err(e) => Today {
            events: kept(cache, day.date),
            offline: e != Fail::Ended,
            ended: e == Fail::Ended,
        },
    }
}

/// Drop everything held about the calendars: the access token, the list and the kept events.
pub fn forget(session: &Mutex<Session>, cache: &Path) {
    let mut s = session.lock().unwrap();
    *s = Session {
        epoch: s.epoch + 1,
        ..Session::default()
    };
    let _ = std::fs::remove_file(cache);
}

/// Ask Google to end the sign-in. Whatever it answers, the token is already gone from this PC.
pub fn revoke(cfg: &Config, refresh: &str) {
    let _ = post(cfg, &cfg.revoke, &[("token", refresh)]);
}

fn base64url(bytes: &[u8]) -> String {
    const ABC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, b)| n | u32::from(*b) << (16 - 8 * i));
        out.extend((0..=chunk.len()).map(|i| ABC[(n >> (18 - 6 * i) & 63) as usize] as char));
    }
    out
}

/// PKCE S256.
fn challenge(verifier: &str) -> String {
    base64url(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref())
}

fn random() -> Result<String, String> {
    let mut bytes = [0; 32];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes)
        .map_err(|_| "Windows gave no random numbers. Try again.".to_string())?;
    Ok(base64url(&bytes))
}

/// The query of a request for the redirect address, if this is one and it carries our state.
fn redirected(mut stream: TcpStream, state: &str) -> Option<(TcpStream, Url)> {
    stream.set_nonblocking(false).ok()?;
    stream
        .set_read_timeout(Some(Duration::from_millis(500)))
        .ok()?;
    let started = Instant::now();
    let mut head = Vec::new();
    let mut buf = [0; 2048];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut buf).ok()?;
        head.extend_from_slice(&buf[..n]);
        if n == 0 || head.len() > 16_384 || started.elapsed() > Duration::from_secs(2) {
            return None;
        }
    }
    let line = std::str::from_utf8(&head).ok()?.lines().next()?;
    let target = line.strip_prefix("GET ")?.split(' ').next()?;
    let url = target
        .starts_with("/?")
        .then(|| Url::parse(&format!("http://127.0.0.1{target}")).ok())??;
    let ours = url.query_pairs().any(|(k, v)| k == "state" && v == state);
    ours.then_some((stream, url))
}

fn say_close_the_tab(mut stream: TcpStream) {
    let body = "<!doctype html><meta charset=utf-8><title>Narai</title>\
                <p>You can close this tab and go back to Narai.</p>";
    let _ = write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        body.len()
    );
}

/// The whole sign-in: listen, open the browser, wait for Google to send it back, trade the code.
pub fn sign_in(
    cfg: &Config,
    open: impl FnOnce(&str) -> Result<(), String>,
    cancel: &AtomicBool,
    wait: Duration,
) -> Result<Tokens, String> {
    let no_listener = |_| "Narai couldn't wait for the browser. Try again.".to_string();
    let listener = TcpListener::bind("127.0.0.1:0").map_err(no_listener)?;
    listener.set_nonblocking(true).map_err(no_listener)?;
    let redirect = format!(
        "http://127.0.0.1:{}",
        listener.local_addr().map_err(no_listener)?.port()
    );
    let (verifier, state) = (random()?, random()?);
    let url = Url::parse_with_params(
        &cfg.auth,
        [
            ("client_id", cfg.id.as_str()),
            ("redirect_uri", &redirect),
            ("response_type", "code"),
            ("scope", SCOPES),
            ("code_challenge", &challenge(&verifier)),
            ("code_challenge_method", "S256"),
            ("state", &state),
        ],
    )
    .map_err(|e| e.to_string())?;
    open(url.as_str())?;

    let until = Instant::now() + wait;
    let (stream, back) = loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(CANCELLED.into());
        }
        if Instant::now() > until {
            return Err(TOO_LONG.into());
        }
        match listener.accept() {
            Ok((stream, _)) => {
                if let Some(found) = redirected(stream, &state) {
                    break found;
                }
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    };
    say_close_the_tab(stream);
    let param = |name: &str| {
        back.query_pairs()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    };
    let unfinished = "Google didn't finish the sign-in. Try again.";
    if let Some(error) = param("error") {
        return Err(if error == "access_denied" {
            DENIED.into()
        } else {
            unfinished.into()
        });
    }
    let code = param("code").ok_or(unfinished)?;
    let (status, body) = post(
        cfg,
        &cfg.token,
        &[
            ("client_id", &cfg.id),
            ("client_secret", &cfg.secret),
            ("code", &code),
            ("code_verifier", &verifier),
            ("grant_type", "authorization_code"),
            ("redirect_uri", &redirect),
        ],
    )
    .map_err(|_| "Couldn't reach Google. Try again.")?;
    // Google's page lets each permission be left out.
    if let Some(got) = body["scope"].as_str()
        && !SCOPES.split(' ').all(|s| got.split(' ').any(|g| g == s))
    {
        return Err(BOTH_BOXES.into());
    }
    match (access_of(&body), body["refresh_token"].as_str()) {
        (Some(access), Some(refresh)) if status == 200 => Ok(Tokens {
            access,
            refresh: refresh.into(),
        }),
        _ => Err(unfinished.into()),
    }
}

// ---------- the app's side ----------

static SESSION: Mutex<Session> = Mutex::new(Session {
    epoch: 0,
    access: None,
    ended: false,
    calendars: Vec::new(),
});
/// One sign-in at a time, and the way to stop it.
static WAITING: AtomicBool = AtomicBool::new(false);
static CANCEL: AtomicBool = AtomicBool::new(false);

fn cache_file(app: &AppHandle) -> PathBuf {
    let dir = app.path().app_cache_dir().unwrap_or_default();
    dir.join("google-events.json")
}

fn stored(app: &AppHandle, cfg: &Config) -> Option<String> {
    ask::key::get(&app.config().identifier, cfg.key_name)
}

fn chosen(app: &AppHandle) -> Vec<String> {
    let keel = app.state::<Keel>();
    let settings = keel.settings.lock().unwrap();
    settings.google_calendars.clone()
}

/// Today's events of the connected account; nothing when there is none.
pub fn events(app: &AppHandle) -> Today {
    let chosen = chosen(app);
    let Some(cfg) = config().filter(|_| !chosen.is_empty()) else {
        return Today::default();
    };
    let Some(refresh) = stored(app, &cfg) else {
        return Today::default();
    };
    let date = keel_fs::today();
    let day = Day {
        date,
        min: keel_fs::day_begins(date),
        max: keel_fs::day_begins(add_days(date, 1)),
        local: keel_fs::local_clock,
    };
    today(&cfg, &refresh, &SESSION, &chosen, &day, &cache_file(app))
}

#[derive(Serialize)]
pub struct Choice {
    id: String,
    name: String,
    on: bool,
}

#[derive(Serialize)]
pub struct Status {
    connected: bool,
    waiting: bool,
    ended: bool,
    /// The list of calendars could not be read just now.
    offline: bool,
    calendars: Vec<Choice>,
}

/// What Settings shows. None hides the whole thing.
#[tauri::command]
pub async fn google_status(app: AppHandle) -> Option<Status> {
    let cfg = config()?;
    tauri::async_runtime::spawn_blocking(move || {
        let refresh = stored(&app, &cfg);
        let mut offline = false;
        let (epoch, unlisted) = {
            let s = SESSION.lock().unwrap();
            (s.epoch, s.calendars.is_empty() && !s.ended)
        };
        if let Some(refresh) = refresh.as_ref().filter(|_| unlisted) {
            match calendars(&cfg, refresh, &SESSION) {
                Ok(list) => {
                    let mut s = SESSION.lock().unwrap();
                    if s.epoch == epoch {
                        s.calendars = list;
                    }
                }
                Err(e) => offline = e != Fail::Ended,
            }
        }
        let chosen = chosen(&app);
        let s = SESSION.lock().unwrap();
        Status {
            connected: refresh.is_some(),
            waiting: WAITING.load(Ordering::SeqCst),
            ended: s.ended,
            offline,
            calendars: s
                .calendars
                .iter()
                .map(|c| Choice {
                    id: c.id.clone(),
                    name: c.name.clone(),
                    on: chosen.contains(&c.id),
                })
                .collect(),
        }
    })
    .await
    .ok()
}

fn connect(app: &AppHandle, cfg: &Config) -> Result<(), String> {
    let open = |url: &str| {
        app.opener()
            .open_url(url, None::<&str>)
            .map_err(|_| "Couldn't open your browser.".to_string())
    };
    let tokens = sign_in(cfg, open, &CANCEL, Duration::from_secs(300))?;
    let fresh = Mutex::new(Session {
        access: Some(tokens.access),
        ..Session::default()
    });
    let list = calendars(cfg, &tokens.refresh, &fresh)
        .map_err(|_| "Signed in, but Narai couldn't read your calendars. Try again.")?;
    if CANCEL.load(Ordering::SeqCst) {
        return Err(CANCELLED.into());
    }
    let mut on = chosen(app);
    on.retain(|id| list.iter().any(|c| c.id == *id));
    if on.is_empty() {
        on.extend(list.iter().find(|c| c.primary).map(|c| c.id.clone()));
    }
    ask::key::set(&app.config().identifier, cfg.key_name, &tokens.refresh)
        .map_err(|_| "Windows didn't save the sign-in.")?;
    app.state::<Keel>().update(|s| s.google_calendars = on)?;
    forget(&SESSION, &cache_file(app));
    let mut s = SESSION.lock().unwrap();
    s.access = fresh.into_inner().unwrap().access;
    s.calendars = list;
    Ok(())
}

/// Returns when the browser has come back, the time is up or Cancel was clicked.
#[tauri::command]
pub async fn google_connect(app: AppHandle) -> Result<Screen, String> {
    let cfg = config().ok_or("This copy of Narai can't connect to Google.")?;
    if WAITING.swap(true, Ordering::SeqCst) {
        return Err("Narai is already waiting for your browser.".into());
    }
    CANCEL.store(false, Ordering::SeqCst);
    let handle = app.clone();
    let done = tauri::async_runtime::spawn_blocking(move || connect(&handle, &cfg)).await;
    WAITING.store(false, Ordering::SeqCst);
    match done.map_err(|e| e.to_string())? {
        Err(e) if e != CANCELLED => Err(e),
        _ => Ok(build_screen(&app, &app.state::<Keel>())),
    }
}

#[tauri::command]
pub fn google_cancel() {
    CANCEL.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn google_disconnect(app: AppHandle, keel: State<Keel>) -> Result<Screen, String> {
    let cfg = config().ok_or("This copy of Narai can't connect to Google.")?;
    let refresh = stored(&app, &cfg);
    ask::key::clear(&app.config().identifier, cfg.key_name)
        .map_err(|_| "Windows didn't remove the sign-in.")?;
    forget(&SESSION, &cache_file(&app));
    keel.update(|s| s.google_calendars.clear())?;
    if let Some(refresh) = refresh {
        tauri::async_runtime::spawn_blocking(move || revoke(&cfg, &refresh));
    }
    Ok(build_screen(&app, &keel))
}

/// Show one calendar's events, or stop.
#[tauri::command]
pub fn google_choose(
    app: AppHandle,
    keel: State<Keel>,
    id: String,
    on: bool,
) -> Result<Screen, String> {
    if !SESSION.lock().unwrap().calendars.iter().any(|c| c.id == id) {
        return Err("That calendar is not in the list.".into());
    }
    keel.update(|s| {
        s.google_calendars.retain(|c| *c != id);
        if on {
            s.google_calendars.push(id);
        }
    })?;
    // The kept events are of the old choice.
    let mut s = SESSION.lock().unwrap();
    s.epoch += 1;
    let _ = std::fs::remove_file(cache_file(&app));
    Ok(build_screen(&app, &keel))
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::Arc;

    use super::*;

    struct Req {
        /// "GET /path?query"
        line: String,
    }

    type Log = Arc<Mutex<Vec<String>>>;

    /// A stand-in for Google: every request is answered by `route` and written to the log.
    fn serve(route: impl Fn(&Req) -> (u16, String) + Send + 'static) -> (Config, Log) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let cfg = Config::stand_in(listener.local_addr().unwrap().port());
        let log: Log = Arc::default();
        let seen = log.clone();
        std::thread::spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let mut got = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap_or(0);
                    got.extend_from_slice(&buf[..n]);
                    let all = String::from_utf8_lossy(&got).into_owned();
                    let Some((head, body)) = all.split_once("\r\n\r\n") else {
                        assert!(n > 0, "request cut off");
                        continue;
                    };
                    let length: usize = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse().ok())
                        })
                        .unwrap_or(0);
                    if body.len() >= length || n == 0 {
                        break;
                    }
                }
                let all = String::from_utf8_lossy(&got).into_owned();
                let line = all.split(" HTTP/").next().unwrap().to_string();
                seen.lock().unwrap().push(all.clone());
                let (status, body) = route(&Req { line });
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
            }
        });
        (cfg, log)
    }

    fn ok(body: Value) -> (u16, String) {
        (200, body.to_string())
    }

    fn token() -> (u16, String) {
        ok(json!({"access_token": "at", "expires_in": 3600}))
    }

    /// A cache file in its own folder, removed with the test.
    struct Scratch(PathBuf);

    impl std::ops::Deref for Scratch {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.0.parent().unwrap());
        }
    }

    fn cache(name: &str) -> Scratch {
        let dir = std::env::temp_dir().join(format!("narai-google-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Scratch(dir.join("google-events.json"))
    }

    fn day() -> Day {
        Day {
            date: parse_iso_date("2026-12-30").unwrap(),
            min: "2026-12-30T00:00:00+08:00".into(),
            max: "2026-12-31T00:00:00+08:00".into(),
            // The stand-in already sends local times.
            local: |s| {
                Some((
                    parse_iso_date(s.get(..10)?)?,
                    s.get(11..13)?.parse::<u16>().ok()? * 60
                        + s.get(14..16)?.parse::<u16>().ok()?,
                ))
            },
        }
    }

    fn timed(title: &str, from: &str, to: &str) -> Value {
        json!({"summary": title, "start": {"dateTime": from}, "end": {"dateTime": to}})
    }

    fn all_day(title: &str, from: &str, to: &str) -> Value {
        json!({"summary": title, "start": {"date": from}, "end": {"date": to}})
    }

    fn event(start: Option<u16>, end: Option<u16>, title: &str) -> Event {
        Event {
            start_minute: start,
            end_minute: end,
            title: title.into(),
        }
    }

    /// What the browser does: ask the listener, give back the whole answer.
    fn visit(port: u16, request: &str) -> String {
        let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
        write!(stream, "{request} HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").unwrap();
        let mut answer = String::new();
        let _ = stream.read_to_string(&mut answer);
        answer
    }

    fn params(url: &str) -> std::collections::HashMap<String, String> {
        Url::parse(url)
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect()
    }

    fn port_of(redirect: &str) -> u16 {
        Url::parse(redirect).unwrap().port().unwrap()
    }

    /// Sign in with a browser that sends `answer` (with `{state}` filled in) back.
    fn sign_in_with(cfg: &Config, answer: &'static str) -> Result<Tokens, String> {
        sign_in(
            cfg,
            |url| {
                let q = params(url);
                let port = port_of(&q["redirect_uri"]);
                let request = answer.replace("{state}", &q["state"]);
                std::thread::spawn(move || visit(port, &request));
                Ok(())
            },
            &AtomicBool::new(false),
            Duration::from_secs(2),
        )
    }

    fn granted() -> (u16, String) {
        ok(
            json!({"access_token": "at", "expires_in": 3600, "refresh_token": "rt", "scope": SCOPES}),
        )
    }

    #[test]
    fn the_challenge_is_the_one_in_rfc_7636() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn a_whole_sign_in_answers_only_its_own_redirect() {
        let (cfg, log) = serve(|_| granted());
        let seen: Arc<Mutex<(String, Vec<String>)>> = Arc::default();
        let out = seen.clone();
        let tokens = sign_in(
            &cfg,
            |url| {
                out.lock().unwrap().0 = url.to_string();
                let q = params(url);
                let port = port_of(&q["redirect_uri"]);
                let state = q["state"].clone();
                let out = out.clone();
                std::thread::spawn(move || {
                    let long = format!("GET /?state={state}&code={}", "a".repeat(20_000));
                    for request in [
                        "GET /favicon.ico".to_string(),
                        format!("GET /other?state={state}&code=no"),
                        format!("POST /?state={state}&code=no"),
                        format!("GET /?state={state}x&code=no"),
                        format!("GET /?state={}&code=no", &state[1..]),
                        long,
                        format!("GET /?state={state}&code=the-code"),
                    ] {
                        let answer = visit(port, &request);
                        out.lock().unwrap().1.push(answer);
                    }
                });
                Ok(())
            },
            &AtomicBool::new(false),
            Duration::from_secs(10),
        )
        .unwrap();
        assert_eq!(tokens.refresh, "rt");
        assert_eq!(tokens.access.token, "at");

        std::thread::sleep(Duration::from_millis(200));
        let (url, answers) = &*seen.lock().unwrap();
        let q = params(url);
        assert!(url.starts_with(&cfg.auth));
        assert_eq!(q["code_challenge_method"], "S256");
        assert_eq!(q["response_type"], "code");
        assert_eq!(q["scope"], SCOPES);
        assert!(q["redirect_uri"].starts_with("http://127.0.0.1:"));
        assert_eq!(answers.len(), 7);
        for ignored in &answers[..6] {
            assert!(!ignored.contains("go back to Narai"), "{ignored}");
        }
        assert!(answers[6].contains("You can close this tab and go back to Narai."));

        let log = log.lock().unwrap();
        assert_eq!(log.len(), 1, "one exchange");
        let body = log[0].split_once("\r\n\r\n").unwrap().1;
        let sent = params(&format!("http://x/?{body}"));
        assert_eq!(sent["code"], "the-code");
        assert_eq!(sent["grant_type"], "authorization_code");
        assert_eq!(sent["redirect_uri"], q["redirect_uri"]);
        assert_eq!(challenge(&sent["code_verifier"]), q["code_challenge"]);
    }

    #[test]
    fn a_wrong_state_is_ignored_until_the_time_is_up() {
        let (cfg, log) = serve(|_| granted());
        let err = sign_in_with(&cfg, "GET /?state=wrong&code=c")
            .err()
            .unwrap();
        assert_eq!(err, TOO_LONG);
        assert!(log.lock().unwrap().is_empty());
    }

    #[test]
    fn a_refusal_is_a_plain_sentence() {
        let (cfg, _) = serve(|_| granted());
        let err = sign_in_with(&cfg, "GET /?state={state}&error=access_denied");
        assert_eq!(err.err().unwrap(), DENIED);
    }

    #[test]
    fn cancel_ends_the_wait() {
        let (cfg, _) = serve(|_| granted());
        let cancel = AtomicBool::new(false);
        let open = |_: &str| {
            cancel.store(true, Ordering::SeqCst);
            Ok(())
        };
        let err = sign_in(&cfg, open, &cancel, Duration::from_secs(60));
        assert_eq!(err.err().unwrap(), CANCELLED);
    }

    #[test]
    fn a_box_left_unticked_is_said() {
        let (cfg, _) = serve(|_| {
            ok(
                json!({"access_token": "at", "expires_in": 3600, "refresh_token": "rt",
                "scope": SCOPES.split(' ').next().unwrap()}),
            )
        });
        let err = sign_in_with(&cfg, "GET /?state={state}&code=c");
        assert_eq!(err.err().unwrap(), BOTH_BOXES);
    }

    #[test]
    fn the_calendar_list_follows_pages() {
        let (cfg, _) = serve(|r| match r.line.as_str() {
            "POST /token" => token(),
            line if line.contains("pageToken=2") => {
                ok(json!({"items": [{"id": "b", "summary": "B", "summaryOverride": "Mine"}]}))
            }
            _ => ok(
                json!({"items": [{"id": "a@x", "summary": "A", "primary": true}],
                "nextPageToken": "2"}),
            ),
        });
        let session = Mutex::default();
        let list = calendars(&cfg, "rt", &session).unwrap();
        let got: Vec<_> = list
            .iter()
            .map(|c| (c.id.as_str(), c.name.as_str(), c.primary))
            .collect();
        assert_eq!(got, [("a@x", "A", true), ("b", "Mine", false)]);
    }

    #[test]
    fn todays_events_from_two_pages() {
        let (cfg, log) = serve(|r| match r.line.as_str() {
            "POST /token" => token(),
            line if line.contains("pageToken=2") => ok(json!({"items": [
                timed("Late", "2026-12-30T23:30:00+08:00", "2026-12-31T00:30:00+08:00"),
                timed("Last night", "2026-12-29T23:00:00+08:00", "2026-12-30T01:00:00+08:00"),
                timed("Tomorrow", "2026-12-31T00:00:00+08:00", "2026-12-31T01:00:00+08:00"),
                all_day("Ended yesterday", "2026-12-29", "2026-12-30"),
            ]})),
            _ => ok(json!({"nextPageToken": "2", "items": [
                timed("Midnight", "2026-12-30T00:00:00+08:00", "2026-12-30T01:00:00+08:00"),
                all_day("Trip", "2026-12-29", "2027-01-02"),
                {"status": "cancelled", "summary": "Gone",
                    "start": {"date": "2026-12-30"}, "end": {"date": "2026-12-31"}},
                {"start": {"dateTime": "2026-12-30T09:00:00+08:00"}},
            ]})),
        });
        let session = Mutex::default();
        let file = cache("pages");
        let chosen = ["me@x.org".to_string()];
        let got = today(&cfg, "rt", &session, &chosen, &day(), &file);
        assert_eq!(
            got.events,
            [
                event(None, None, "Trip"),
                event(Some(0), Some(60), "Midnight"),
                event(Some(540), None, "(No title)"),
                event(Some(1410), Some(1440), "Late"),
            ]
        );
        assert!(!got.offline && !got.ended);
        today(&cfg, "rt", &session, &chosen, &day(), &file);
        let log = log.lock().unwrap();
        let tokens = log.iter().filter(|r| r.starts_with("POST /token")).count();
        assert_eq!(tokens, 1, "the access token is kept");
        let first = &log[1];
        assert!(first.starts_with("GET /calendar/v3/calendars/me@x.org/events?"));
        assert!(first.contains("singleEvents=true"));
        assert!(first.contains("timeMin=2026-12-30T00%3A00%3A00%2B08%3A00"));
        assert!(
            first
                .to_ascii_lowercase()
                .contains("authorization: bearer at")
        );
    }

    fn one_meeting() -> (u16, String) {
        ok(json!({"items": [timed("Standup", "2026-12-30T09:00:00", "2026-12-30T09:15:00")]}))
    }

    #[test]
    fn an_ended_sign_in_is_not_tried_again_and_keeps_todays_events() {
        let dead = Arc::new(AtomicBool::new(false));
        let flag = dead.clone();
        let (cfg, log) = serve(move |r| match r.line.as_str() {
            "POST /token" if flag.load(Ordering::SeqCst) => {
                (400, json!({"error": "invalid_grant"}).to_string())
            }
            "POST /token" => token(),
            _ => one_meeting(),
        });
        let file = cache("ended");
        let chosen = ["a".to_string()];
        today(&cfg, "rt", &Mutex::default(), &chosen, &day(), &file);
        dead.store(true, Ordering::SeqCst);
        // After a restart.
        let session = Mutex::default();
        let got = today(&cfg, "rt", &session, &chosen, &day(), &file);
        assert!(got.ended && !got.offline);
        assert_eq!(got.events.len(), 1);
        let asked = log.lock().unwrap().len();
        assert!(today(&cfg, "rt", &session, &chosen, &day(), &file).ended);
        assert_eq!(log.lock().unwrap().len(), asked, "no retry loop");
    }

    #[test]
    fn a_passing_error_keeps_the_last_events_of_today_only() {
        let broken = Arc::new(AtomicBool::new(false));
        let flag = broken.clone();
        let (cfg, _) = serve(move |r| match r.line.as_str() {
            _ if flag.load(Ordering::SeqCst) => (500, "{}".into()),
            "POST /token" => token(),
            _ => one_meeting(),
        });
        let file = cache("offline");
        let chosen = ["a".to_string()];
        today(&cfg, "rt", &Mutex::default(), &chosen, &day(), &file);
        broken.store(true, Ordering::SeqCst);
        let got = today(&cfg, "rt", &Mutex::default(), &chosen, &day(), &file);
        assert!(got.offline && !got.ended);
        assert_eq!(got.events, [event(Some(540), Some(555), "Standup")]);
        let next = Day {
            date: parse_iso_date("2026-12-31").unwrap(),
            ..day()
        };
        let got = today(&cfg, "rt", &Mutex::default(), &chosen, &next, &file);
        assert!(got.offline && got.events.is_empty());
    }

    #[test]
    fn a_refused_access_token_is_replaced_once() {
        let asked = Arc::new(Mutex::new(0));
        let count = asked.clone();
        let (cfg, _) = serve(move |r| match r.line.as_str() {
            "POST /token" => token(),
            _ => {
                let mut n = count.lock().unwrap();
                *n += 1;
                if *n == 1 {
                    (401, "{}".into())
                } else {
                    one_meeting()
                }
            }
        });
        let chosen = ["a".to_string()];
        let got = today(
            &cfg,
            "rt",
            &Mutex::default(),
            &chosen,
            &day(),
            &cache("401"),
        );
        assert_eq!(got.events.len(), 1);
    }

    #[test]
    fn disconnect_removes_the_cache_and_a_late_answer_does_not_bring_it_back() {
        let session: Arc<Mutex<Session>> = Arc::default();
        let file = cache("forget");
        let (held, path) = (session.clone(), file.to_path_buf());
        let now = Arc::new(AtomicBool::new(false));
        let flag = now.clone();
        let (cfg, log) = serve(move |r| match r.line.as_str() {
            "POST /token" => token(),
            "POST /revoke" => (400, "{}".into()),
            _ => {
                if flag.load(Ordering::SeqCst) {
                    forget(&held, &path);
                }
                one_meeting()
            }
        });
        let chosen = ["a".to_string()];
        today(&cfg, "rt", &session, &chosen, &day(), &file);
        assert!(file.exists());
        now.store(true, Ordering::SeqCst);
        let got = today(&cfg, "rt", &session, &chosen, &day(), &file);
        assert!(got.events.is_empty());
        assert!(!file.exists());
        assert!(session.lock().unwrap().access.is_none());
        revoke(&cfg, "rt");
        assert!(log.lock().unwrap().last().unwrap().ends_with("token=rt"));
    }

    #[test]
    fn redirects_are_not_followed() {
        let (cfg, log) = serve(|_| (302, String::new()));
        let got = today(
            &cfg,
            "rt",
            &Mutex::default(),
            &["a".to_string()],
            &day(),
            &cache("302"),
        );
        assert!(got.offline);
        assert_eq!(log.lock().unwrap().len(), 1);
    }
}

//! The local web server: the library pages, the reader, and the original files.

mod pages;

use std::io;
use std::net::SocketAddr;
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use anyhow::{Context, Result};
use axum::Router;
use axum::extract::{ConnectInfo, Form, Path, Query, Request, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use maud::Markup;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use tracing::{debug, error, info};

use crate::config::{self, Config};
use crate::database::{self, Dir, Filter, RatingFilter, TagSort, WorkSort};
use crate::parser::TagKind;
use crate::theme::{self, Theme};

struct AppState {
    conn: Mutex<Connection>,
    config_path: PathBuf,
    db_path: PathBuf,
    /// One index at a time. The library keeps its own connection.
    indexing: AtomicBool,
    /// Shown once on the next visit to Manage or Themes, then forgotten.
    notice: Mutex<Option<String>>,
}

type Shared = Arc<AppState>;

const STYLE_CSS: &str = include_str!("../static/style.css");
const SETTINGS_JS: &str = include_str!("../static/settings.js");

/// Works per library page.
const PAGE_SIZE: i64 = 20;
/// Authors, fandoms, and other tag names per list page.
const LIST_PAGE_SIZE: i64 = 100;
/// The largest page number taken from a link. Past the last page is empty anyway,
/// and a larger number would overflow the offset.
const MAX_PAGE: i64 = 1 << 31;

/// Sent with every response. Downloaded works are shown as they are, so this is
/// what stops a work from running scripts, loading plugins, or changing where
/// links go. Our own script is a separate file, so `'self'` is enough.
const CONTENT_SECURITY_POLICY: &str = "script-src 'self'; object-src 'none'; \
     base-uri 'none'; form-action 'self'; frame-src 'none'";

/// One kind of tag with its own list page (`/fandoms`) and tag page (`/fandom/<id>`).
#[derive(Clone, Copy)]
struct Section {
    kind: TagKind,
    singular: &'static str,
    plural: &'static str,
    title: &'static str,
}

const SECTIONS: [Section; 5] = [
    Section {
        kind: TagKind::Author,
        singular: "author",
        plural: "authors",
        title: "Authors",
    },
    Section {
        kind: TagKind::Fandom,
        singular: "fandom",
        plural: "fandoms",
        title: "Fandoms",
    },
    Section {
        kind: TagKind::Relationship,
        singular: "relationship",
        plural: "relationships",
        title: "Relationships",
    },
    Section {
        kind: TagKind::Character,
        singular: "character",
        plural: "characters",
        title: "Characters",
    },
    Section {
        kind: TagKind::Additional,
        singular: "tag",
        plural: "tags",
        title: "Tags",
    },
];

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn is_first_page(page: &i64) -> bool {
    *page <= 1
}

fn query_params<T: Serialize>(query: &T) -> Vec<(String, String)> {
    let encoded = serde_urlencoded::to_string(query).expect("query serializes");
    serde_urlencoded::from_str(&encoded).expect("query parses")
}

/// The library's query string. Defaults are left out of links.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct WorkListQuery {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    q: String,
    #[serde(default, skip_serializing_if = "is_default")]
    sort: WorkSort,
    #[serde(default, skip_serializing_if = "is_default")]
    dir: Dir,
    #[serde(default, skip_serializing_if = "is_default")]
    rating: RatingFilter,
    #[serde(default, skip_serializing_if = "is_first_page")]
    page: i64,
}

impl WorkListQuery {
    fn page(&self) -> i64 {
        self.page.clamp(1, MAX_PAGE)
    }

    /// The filters as query parameters, without the page.
    fn params(&self) -> Vec<(String, String)> {
        query_params(&Self {
            page: 1,
            ..self.clone()
        })
    }

    fn filter(&self, tag_id: Option<i64>) -> Filter<'_> {
        Filter {
            rating: self.rating,
            query: &self.q,
            tag_id,
        }
    }
}

/// The query string of a tag name list. Default: most works first.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
struct TagListQuery {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    q: String,
    #[serde(default, skip_serializing_if = "is_default")]
    sort: TagSort,
    #[serde(default, skip_serializing_if = "is_default")]
    dir: Dir,
    #[serde(default, skip_serializing_if = "is_first_page")]
    page: i64,
}

impl TagListQuery {
    fn page(&self) -> i64 {
        self.page.clamp(1, MAX_PAGE)
    }

    fn params(&self) -> Vec<(String, String)> {
        query_params(&Self {
            page: 1,
            ..self.clone()
        })
    }
}

/// Turns any error into a plain 500 and logs it.
struct AppError(anyhow::Error);

impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(error: E) -> Self {
        Self(error.into())
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        error!("{:#}", self.0);
        (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong.").into_response()
    }
}

/// Serves until the process is stopped.
pub fn run(conn: Connection, config_path: PathBuf, db_path: PathBuf, port: u16) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind((config::HOST, port)).await?;
        info!("Serving at http://{}:{port} (Ctrl-C to stop)", config::HOST);
        let app =
            router(conn, config_path, db_path).into_make_service_with_connect_info::<SocketAddr>();
        axum::serve(listener, app).await?;
        Ok(())
    })
}

fn router(conn: Connection, config_path: PathBuf, db_path: PathBuf) -> Router {
    let state = Arc::new(AppState {
        conn: Mutex::new(conn),
        config_path,
        db_path,
        indexing: AtomicBool::new(false),
        notice: Mutex::new(None),
    });
    let mut router = Router::new()
        .route("/", get(home))
        .route("/random", get(random))
        .route("/works/{id}", get(|state, Path(id)| work(state, id, 1)))
        .route(
            "/works/{id}/{position}",
            get(|state, Path((id, position))| work(state, id, position)),
        )
        .route("/raw/{id}", get(raw))
        .route(
            "/static/style.css",
            get(|| async { asset("text/css", STYLE_CSS) }),
        )
        .route(
            "/static/settings.js",
            get(|| async { asset("text/javascript", SETTINGS_JS) }),
        )
        .route("/theme.css", get(theme_css));
    for section in SECTIONS {
        router = router
            .route(
                &format!("/{}", section.plural),
                get(move |state, query| tag_index(state, query, section)),
            )
            .route(
                &format!("/{}/{{id}}", section.singular),
                get(move |state, id, query| tag_works(state, id, query, section)),
            );
    }
    // Changes to the config are made from this computer.
    let local = Router::new()
        .route("/theme", axum::routing::post(choose_theme))
        .route("/themes", get(themes_page))
        .route("/themes/duplicate", axum::routing::post(duplicate_theme))
        .route("/themes/save", axum::routing::post(save_theme))
        .route("/themes/delete", axum::routing::post(delete_theme))
        .route("/themes/paste", axum::routing::post(paste_themes))
        .route("/manage", get(manage_page))
        .route("/manage/add", axum::routing::post(manage_add))
        .route("/manage/remove", axum::routing::post(manage_remove))
        .route("/manage/index", axum::routing::post(manage_index))
        .route("/manage/port", axum::routing::post(manage_port))
        .layer(middleware::from_fn(local_only));
    router
        .merge(local)
        .fallback(|| async { not_found() })
        .layer(middleware::from_fn(known_host))
        .layer(middleware::from_fn(finish))
        .with_state(state)
}

/// Adds the security header to every response (unless the handler set its own)
/// and logs the request.
async fn finish(request: Request, next: Next) -> Response {
    let request_line = format!("{} {}", request.method(), request.uri());
    let mut response = next.run(request).await;
    response
        .headers_mut()
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(CONTENT_SECURITY_POLICY));
    debug!("{request_line} -> {}", response.status());
    response
}

fn db(state: &Shared) -> MutexGuard<'_, Connection> {
    state.conn.lock().expect("database lock poisoned")
}

/// The config is read on each request, so a change made elsewhere shows on the next page.
fn config(state: &Shared) -> Result<Config> {
    Config::load(&state.config_path)
}

/// The themes to pick from, and the one in use.
fn look(config: &Config) -> pages::Look<'_> {
    pages::Look {
        themes: theme::all(&config.themes),
        current: &theme::find(&config.themes, &config.theme).name,
    }
}

/// Linked from every page, so the theme shows before the page is drawn.
async fn theme_css(State(state): State<Shared>) -> Result<Response, AppError> {
    let config = config(&state)?;
    Ok((
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        theme::find(&config.themes, &config.theme).css(),
    )
        .into_response())
}

#[derive(Deserialize)]
struct ThemeForm {
    name: String,
}

/// Saves the theme, then goes back to the page it was picked on.
async fn choose_theme(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<ThemeForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = config(&state)?;
    if !theme::all(&config.themes)
        .iter()
        .any(|theme| theme.name == form.name)
    {
        return Ok((StatusCode::BAD_REQUEST, pages::message("Unknown theme.")).into_response());
    }
    if config.theme != form.name {
        config.theme = form.name;
        config.save(&state.config_path)?;
    }
    Ok(Redirect::to(&page_before(&headers)).into_response())
}

#[derive(Deserialize)]
struct EditQuery {
    edit: Option<String>,
}

async fn themes_page(
    State(state): State<Shared>,
    Query(query): Query<EditQuery>,
) -> Result<Response, AppError> {
    let config = config(&state)?;
    let editing = query
        .edit
        .as_deref()
        .and_then(|name| own_theme(&config, name))
        .map(|theme| pages::Editing {
            original: &theme.name,
            theme,
        });
    let notice = take_notice(&state);
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        themes_markup(&config, editing.as_ref(), None, notice.as_deref()),
    )
        .into_response())
}

fn themes_markup(
    config: &Config,
    editing: Option<&pages::Editing>,
    pasted: Option<&str>,
    notice: Option<&str>,
) -> Markup {
    let look = look(config);
    let unused = config
        .themes
        .iter()
        .filter(|theme| !look.themes.iter().any(|used| std::ptr::eq(*used, *theme)))
        .map(|theme| pages::Unused {
            name: &theme.name,
            reason: theme
                .check()
                .err()
                .unwrap_or_else(|| "Another theme has its name.".to_string()),
        })
        .collect::<Vec<_>>();
    pages::themes(&look, &unused, editing, pasted, notice)
}

/// One of your themes that is in use, by name. Built-in themes cannot be changed.
fn own_theme<'a>(config: &'a Config, name: &str) -> Option<&'a Theme> {
    theme::all(&config.themes)
        .into_iter()
        .find(|theme| theme.name == name && !theme::is_built_in(name))
}

fn redirect_themes(edit: Option<&str>) -> Response {
    match edit {
        Some(name) => Redirect::to(&format!(
            "/themes?{}",
            serde_urlencoded::to_string([("edit", name)]).expect("query serializes")
        ))
        .into_response(),
        None => Redirect::to("/themes").into_response(),
    }
}

/// `name` if no theme has it, or else "<name> copy", "<name> copy 2", and on.
fn free_name(config: &Config, name: &str) -> String {
    let taken = |name: &str| {
        theme::is_built_in(name)
            || config
                .themes
                .iter()
                .any(|t| theme::same_name(&t.name, name))
    };
    if !taken(name) {
        return name.to_string();
    }
    // Room for " copy 99" within the longest name.
    let base = format!(
        "{} copy",
        name.chars().take(32).collect::<String>().trim_end()
    );
    std::iter::once(base.clone())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|name| !taken(name))
        .expect("some name is free")
}

async fn duplicate_theme(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<ThemeForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = config(&state)?;
    let Some(source) = theme::all(&config.themes)
        .into_iter()
        .find(|theme| theme.name == form.name)
        .cloned()
    else {
        flash(&state, "That theme is gone.");
        return Ok(redirect_themes(None));
    };
    let name = free_name(&config, &source.name);
    config.themes.push(Theme {
        name: name.clone(),
        ..source
    });
    config.save(&state.config_path)?;
    Ok(redirect_themes(Some(&name)))
}

#[derive(Deserialize)]
struct PasteForm {
    toml: String,
}

/// Adds the pasted themes. A name that is taken gets " copy". Text with a
/// mistake comes back as it was pasted, with what is wrong.
async fn paste_themes(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<PasteForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = config(&state)?;
    let pasted = match theme::parse(&form.toml) {
        Ok(pasted) => pasted,
        Err(problem) => {
            let page = themes_markup(&config, None, Some(&form.toml), Some(&problem));
            return Ok((StatusCode::BAD_REQUEST, page).into_response());
        }
    };
    let mut names = Vec::new();
    for theme in pasted {
        let name = free_name(&config, &theme.name);
        names.push(name.clone());
        config.themes.push(Theme { name, ..theme });
    }
    config.save(&state.config_path)?;
    flash(&state, format!("Added {}.", names.join(", ")));
    Ok(redirect_themes(Some(&names[0])))
}

#[derive(Deserialize)]
struct SaveQuery {
    original: String,
}

/// Saves your theme, renamed or not. A theme with a mistake comes back in the
/// editor as it was typed, with what is wrong.
async fn save_theme(
    State(state): State<Shared>,
    headers: HeaderMap,
    Query(query): Query<SaveQuery>,
    Form(theme): Form<Theme>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = config(&state)?;
    let Some(index) = config
        .themes
        .iter()
        .position(|t| t.name == query.original && own_theme(&config, &t.name).is_some())
    else {
        flash(&state, "That theme is gone.");
        return Ok(redirect_themes(None));
    };
    let problem = theme.check().err().or_else(|| {
        let taken = theme::is_built_in(&theme.name)
            || config
                .themes
                .iter()
                .enumerate()
                .any(|(i, t)| i != index && theme::same_name(&t.name, &theme.name));
        taken.then(|| format!("{} is taken. Use another name.", theme.name))
    });
    if let Some(problem) = problem {
        let editing = pages::Editing {
            original: &query.original,
            theme: &theme,
        };
        let page = themes_markup(&config, Some(&editing), None, Some(&problem));
        return Ok((StatusCode::BAD_REQUEST, page).into_response());
    }
    if config.theme == query.original {
        config.theme = theme.name.clone();
    }
    let name = theme.name.clone();
    config.themes[index] = theme;
    config.save(&state.config_path)?;
    flash(&state, format!("Saved {name}."));
    Ok(redirect_themes(Some(&name)))
}

async fn delete_theme(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<ThemeForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = config(&state)?;
    let before = config.themes.len();
    config.themes.retain(|theme| theme.name != form.name);
    if config.themes.len() == before {
        flash(&state, "That theme is gone.");
    } else {
        if config.theme == form.name {
            config.theme = theme::BUILT_IN[0].name.clone();
        }
        config.save(&state.config_path)?;
        flash(&state, format!("Deleted {}.", form.name));
    }
    Ok(redirect_themes(None))
}

/// The path of the page this request came from, if it was on this site.
fn page_before(headers: &HeaderMap) -> String {
    let header = |name| {
        headers
            .get(name)
            .and_then(|value: &HeaderValue| value.to_str().ok())
    };
    header(header::REFERER)
        .zip(header(header::HOST))
        .and_then(|(referer, host)| referer.strip_prefix(&format!("http://{host}")))
        .filter(|path| path.starts_with('/') && !path.starts_with("//"))
        .unwrap_or("/")
        .to_string()
}

fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            format!("{content_type}; charset=utf-8"),
        )],
        body,
    )
}

fn not_found() -> Response {
    (StatusCode::NOT_FOUND, pages::message("Not found.")).into_response()
}

fn forbidden() -> Response {
    (
        StatusCode::FORBIDDEN,
        pages::message("That request was refused."),
    )
        .into_response()
}

/// Manage shows the folders on this computer. A published library does not publish them.
async fn local_only(request: Request, next: Next) -> Response {
    let loopback = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .is_some_and(|info| info.0.ip().to_canonical().is_loopback());
    if loopback {
        next.run(request).await
    } else {
        not_found()
    }
}

/// Whether a `Host` header names this computer. A missing header is a
/// non-browser client.
fn names_this_computer(headers: &HeaderMap) -> bool {
    let mut hosts = headers.get_all(header::HOST).iter();
    let Some(host) = hosts.next() else {
        return true;
    };
    if hosts.next().is_some() {
        return false;
    }
    let Ok(host) = host.to_str() else {
        return false;
    };
    let (name, rest) = match host.strip_prefix("[::1]") {
        Some(rest) => ("[::1]", rest),
        None => match host.find(':') {
            Some(colon) => (&host[..colon], &host[colon..]),
            None => (host, ""),
        },
    };
    let valid_port = rest.is_empty()
        || rest.strip_prefix(':').is_some_and(|port| {
            port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok()
        });
    valid_port && (name.eq_ignore_ascii_case("localhost") || matches!(name, "127.0.0.1" | "[::1]"))
}

/// A web page can point its own name at this computer (DNS rebinding) and then
/// read the library as if it were that site. Its requests still carry its name
/// in `Host`, so they are refused.
async fn known_host(request: Request, next: Next) -> Response {
    if !names_this_computer(request.headers()) {
        return forbidden();
    }
    next.run(request).await
}

/// A form posted from another site would otherwise run here, because the
/// browser is on this computer. A missing Origin is a non-browser client.
fn posted_from_here(headers: &HeaderMap) -> bool {
    let Some(host) = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
    else {
        return false;
    };
    if let Some(origin) = headers
        .get(header::ORIGIN)
        .and_then(|value| value.to_str().ok())
        && origin != format!("http://{host}")
        && origin != format!("https://{host}")
    {
        return false;
    }
    match headers
        .get("sec-fetch-site")
        .and_then(|value| value.to_str().ok())
    {
        Some("same-origin" | "none") | None => true,
        Some(_) => false,
    }
}

fn flash(state: &Shared, text: impl Into<String>) {
    *state.notice.lock().expect("notice lock poisoned") = Some(text.into());
}

fn take_notice(state: &Shared) -> Option<String> {
    state.notice.lock().expect("notice lock poisoned").take()
}

fn redirect_manage() -> Response {
    Redirect::to("/manage").into_response()
}

#[derive(Deserialize)]
struct DirForm {
    dir: String,
}

async fn manage_page(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    let config = Config::load(&state.config_path)?;
    let folders = config
        .dirs
        .iter()
        .map(|dir| pages::ListedFolder {
            path: dir.display().to_string(),
            missing: !dir.is_dir(),
        })
        .collect::<Vec<_>>();
    let address = headers
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .map(|host| format!("http://{host}"))
        .unwrap_or_else(|| format!("http://{}:{}", config::HOST, config.port));
    let facts = vec![
        (
            "Config".to_string(),
            state.config_path.display().to_string(),
        ),
        ("Address".to_string(), address),
        ("Database".to_string(), state.db_path.display().to_string()),
        (
            "Contents".to_string(),
            crate::maintenance::database_summary(&state.db_path)?,
        ),
    ];
    let notice = take_notice(&state);
    let indexing = state.indexing.load(Ordering::Acquire);
    Ok((
        [(header::CACHE_CONTROL, "no-store")],
        pages::manage(
            &look(&config),
            &folders,
            &facts,
            notice.as_deref(),
            indexing,
            config.port,
        ),
    )
        .into_response())
}

async fn manage_add(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<DirForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let dir = form.dir.trim();
    if dir.is_empty() {
        flash(&state, "Enter a folder path.");
    } else if !FsPath::new(dir).is_absolute() {
        flash(&state, "Use the full path of the folder.");
    } else {
        let mut config = Config::load(&state.config_path)?;
        match config.add_dir(FsPath::new(dir)) {
            Ok(true) => {
                config.save(&state.config_path)?;
                flash(&state, format!("Added {dir}."));
            }
            Ok(false) => flash(&state, "That folder is already listed."),
            Err(error) => flash(&state, error.to_string()),
        }
    }
    Ok(redirect_manage())
}

async fn manage_remove(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<DirForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let mut config = Config::load(&state.config_path)?;
    if config.remove_dir(FsPath::new(form.dir.trim()))? {
        config.save(&state.config_path)?;
        flash(&state, "Removed. Index to take its works out of the shelf.");
    } else {
        flash(&state, "That folder is not listed.");
    }
    Ok(redirect_manage())
}

#[derive(Deserialize)]
struct PortForm {
    port: String,
}

async fn manage_port(
    State(state): State<Shared>,
    headers: HeaderMap,
    Form(form): Form<PortForm>,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    let Some(port) = form
        .port
        .trim()
        .parse::<u16>()
        .ok()
        .filter(|port| *port > 0)
    else {
        flash(&state, "Use a port from 1 to 65535.");
        return Ok(redirect_manage());
    };
    let mut config = Config::load(&state.config_path)?;
    if config.port == port {
        flash(&state, format!("Port is {port}."));
    } else {
        config.port = port;
        config.save(&state.config_path)?;
        flash(
            &state,
            format!("Port saved. Restart the server to use {port}."),
        );
    }
    Ok(redirect_manage())
}

/// Clears the index flag however the run ends. It moves into the indexing
/// thread, so a browser that goes away does not clear it while that runs.
struct Indexing(Shared);

impl Drop for Indexing {
    fn drop(&mut self) {
        self.0.indexing.store(false, Ordering::Release);
    }
}

async fn manage_index(
    State(state): State<Shared>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    if !posted_from_here(&headers) {
        return Ok(forbidden());
    }
    if state
        .indexing
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        flash(&state, "An index is already running.");
        return Ok(redirect_manage());
    }
    let guard = Indexing(state.clone());
    let config = Config::load(&state.config_path)?;
    let db_path = state.db_path.clone();
    let dirs = config.dirs.clone();
    let started = Instant::now();
    let indexed = tokio::task::spawn_blocking(move || {
        let _guard = guard;
        let mut conn = database::open(&db_path)?;
        crate::indexer::index(&mut conn, &dirs)
    })
    .await
    .context("index task")?;
    // A listed folder that is gone, or a database in use, is for the person at
    // Manage to read and fix, not a server error.
    match indexed {
        Ok(summary) => flash(
            &state,
            format!(
                "Indexed: {} added, {} updated, {} unchanged, {} removed, {} skipped ({:.1}s).",
                summary.added,
                summary.updated,
                summary.unchanged,
                summary.removed,
                summary.skipped,
                started.elapsed().as_secs_f64()
            ),
        ),
        Err(error) => flash(&state, format!("Index failed: {error:#}")),
    }
    Ok(redirect_manage())
}

/// `None` if the file is gone (the work is stale until the next `index`).
async fn read_file(path: &str) -> Result<Option<Vec<u8>>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

async fn home(
    State(state): State<Shared>,
    Query(query): Query<WorkListQuery>,
) -> Result<Markup, AppError> {
    let (total, works) = {
        let conn = db(&state);
        let filter = query.filter(None);
        let offset = (query.page() - 1) * PAGE_SIZE;
        (
            database::count_works_matching(&conn, filter)?,
            database::list_works(&conn, filter, query.sort, query.dir, PAGE_SIZE, offset)?,
        )
    };
    Ok(pages::home(
        &look(&config(&state)?),
        &works,
        total,
        &query,
        PAGE_SIZE,
    ))
}

async fn random(State(state): State<Shared>) -> Result<Response, AppError> {
    let id = database::random_work_id(&db(&state))?;
    Ok(match id {
        Some(id) => Redirect::to(&format!("/works/{id}")).into_response(),
        None => pages::no_works(&look(&config(&state)?)).into_response(),
    })
}

async fn tag_index(
    State(state): State<Shared>,
    Query(query): Query<TagListQuery>,
    section: Section,
) -> Result<Markup, AppError> {
    let (total, tags) = {
        let conn = db(&state);
        let total = database::count_tags_of_kind(&conn, section.kind, &query.q)?;
        let offset = (query.page() - 1) * LIST_PAGE_SIZE;
        let tags = database::tags_of_kind(
            &conn,
            section.kind,
            &query.q,
            query.sort,
            query.dir,
            LIST_PAGE_SIZE,
            offset,
        )?;
        (total, tags)
    };
    Ok(pages::tag_index(
        &look(&config(&state)?),
        section,
        &tags,
        total,
        &query,
        LIST_PAGE_SIZE,
    ))
}

async fn tag_works(
    State(state): State<Shared>,
    Path(id): Path<i64>,
    Query(query): Query<WorkListQuery>,
    section: Section,
) -> Result<Response, AppError> {
    let (tag, total, works) = {
        let conn = db(&state);
        let Some(tag) =
            database::get_tag(&conn, id)?.filter(|tag| tag.kind == section.kind.as_str())
        else {
            return Ok(not_found());
        };
        let filter = query.filter(Some(id));
        let total = database::count_works_matching(&conn, filter)?;
        let offset = (query.page() - 1) * PAGE_SIZE;
        let works = database::list_works(&conn, filter, query.sort, query.dir, PAGE_SIZE, offset)?;
        (tag, total, works)
    };
    let config = config(&state)?;
    Ok(pages::tag_works(
        &look(&config),
        section,
        &tag,
        &works,
        total,
        &query,
        PAGE_SIZE,
    )
    .into_response())
}

/// The reader: one chapter of a work, from the database. The original file is not opened.
async fn work(State(state): State<Shared>, id: i64, position: usize) -> Result<Response, AppError> {
    let (work, html, titles, tags) = {
        let conn = db(&state);
        let Some(work) = database::get_work(&conn, id)? else {
            return Ok(not_found());
        };
        let Some(html) = database::chapter_html(&conn, id, position)? else {
            return Ok(not_found());
        };
        let titles = database::chapter_titles(&conn, id)?;
        let tags = database::work_tags(&conn, id)?;
        (work, html, titles, tags)
    };
    let config = config(&state)?;
    Ok(pages::work(&look(&config), &work, &tags, &titles, position, &html).into_response())
}

/// The original file: HTML in a sandbox so it cannot run scripts, an EPUB as a download.
async fn raw(State(state): State<Shared>, Path(id): Path<i64>) -> Result<Response, AppError> {
    let path = database::work_path(&db(&state), id)?;
    let Some(path) = path else {
        return Ok(not_found());
    };
    let Some(bytes) = read_file(&path).await? else {
        return Ok(not_found());
    };
    if crate::epub::is_epub(FsPath::new(&path)) {
        return Ok((
            [
                (header::CONTENT_TYPE, "application/epub+zip".to_string()),
                (
                    header::CONTENT_DISPOSITION,
                    format!("attachment; filename=\"work-{id}.epub\""),
                ),
            ],
            bytes,
        )
            .into_response());
    }
    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CONTENT_SECURITY_POLICY, "sandbox"),
        ],
        bytes,
    )
        .into_response())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use axum::body::{Body, to_bytes};
    use axum::http::{HeaderMap, Request};
    use tempfile::{TempDir, tempdir};
    use tower::ServiceExt;

    use super::*;
    use crate::indexer;

    const BASIC: &str = include_str!("../tests/fixtures/html/basic.html");
    const ANONYMOUS: &str = include_str!("../tests/fixtures/html/anonymous.html");
    const PLURALS_WIP: &str = include_str!("../tests/fixtures/html/plurals_wip.html");
    const PSEUD_SERIES: &str = include_str!("../tests/fixtures/html/pseud_series.html");

    struct Shelf {
        dir: TempDir,
        app: Router,
        fandom_id: i64,
        author_id: i64,
    }

    impl Shelf {
        fn library(&self) -> PathBuf {
            self.dir.path().join("library")
        }
    }

    /// Three indexed works. Files are indexed in name order, so `anonymous.html`
    /// is work 1, `basic.html` ("Example One-Shot") is work 2, and `plurals_wip.html`
    /// (Teen rating, unfinished, the longest) is work 3.
    fn shelf() -> Shelf {
        let dir = tempdir().unwrap();
        let library = dir.path().join("library");
        fs::create_dir(&library).unwrap();
        fs::write(library.join("basic.html"), BASIC).unwrap();
        fs::write(library.join("anonymous.html"), ANONYMOUS).unwrap();
        fs::write(library.join("plurals_wip.html"), PLURALS_WIP).unwrap();

        let db_path = dir.path().join("nook.sqlite");
        let mut conn = database::open(&db_path).unwrap();
        indexer::index(&mut conn, std::slice::from_ref(&library)).unwrap();
        let config_path = dir.path().join("config.toml");
        Config {
            dirs: vec![library],
            ..Config::default()
        }
        .save(&config_path)
        .unwrap();
        let first_tag = |kind| {
            database::tags_of_kind(&conn, kind, "", TagSort::Name, Dir::Asc, i64::MAX, 0).unwrap()
                [0]
            .id
        };
        let fandom_id = first_tag(TagKind::Fandom);
        let author_id = first_tag(TagKind::Author);
        Shelf {
            dir,
            app: router(conn, config_path, db_path),
            fandom_id,
            author_id,
        }
    }

    async fn get(app: &Router, uri: &str) -> (StatusCode, HeaderMap, String) {
        let request = Request::get(uri).body(Body::empty()).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let headers = response.headers().clone();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, headers, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn home_shows_the_shelf() {
        let shelf = shelf();
        let (status, _, body) = get(&shelf.app, "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("3 works"), "{body}");
        assert!(body.contains(r#"href="/manage""#), "{body}");
        assert!(
            body.contains(r#"<a href="/works/2">Example One-Shot</a>"#),
            "{body}"
        );
        assert!(!body.contains(r#"href="/works""#), "{body}");
    }

    #[tokio::test]
    async fn the_shelf_shows_what_helps_to_recognize_a_work() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/?q=Example+WIP").await;
        // The names are links.
        for name in [
            "ExampleAuthorTwo",
            "Example Fandom A",
            "Example Fandom B",
            "Character A &amp; Character B",
            "Character A/Character C",
            "Character A",
            "Hurt/Comfort",
        ] {
            assert!(body.contains(&format!(">{name}</a>")), "{name}: {body}");
        }
        assert!(
            body.contains("Placeholder WIP summary with plural tag labels."),
            "{body}"
        );
        let facts = r#"<div class="facts">2,660 words · Chapters 3/?</div>"#;
        assert!(body.contains(facts), "{body}");
        for symbol in [
            r#"<span class="rating-teen" role="img" title="Teen And Up Audiences" aria-label="Teen And Up Audiences">T</span>"#,
            r#"<span class="warning-none" role="img" title="No Archive Warnings Apply" aria-label="No Archive Warnings Apply"></span>"#,
            r#"<span class="category-gen" role="img" title="Gen" aria-label="Gen">◯</span>"#,
            r#"<span class="complete-no" role="img" title="Work in progress" aria-label="Work in progress">…</span>"#,
        ] {
            assert!(body.contains(symbol), "{symbol} in {body}");
        }
        let date = r#"<span class="date" title="Last updated">2026-03-15</span>"#;
        assert!(body.contains(date), "{body}");
        // The shelf does not take the keyboard, so ← and → can turn the pages.
        assert!(!body.contains("autofocus"), "{body}");
    }

    #[tokio::test]
    async fn every_response_has_the_security_header_except_raw_which_has_its_own() {
        let shelf = shelf();
        for uri in ["/", "/works/2", "/nothing-here", "/static/style.css"] {
            let (_, headers, _) = get(&shelf.app, uri).await;
            let policy = headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
            assert!(policy.contains("script-src 'self'"), "{uri}: {policy}");
        }
        let (_, headers, _) = get(&shelf.app, "/raw/2").await;
        assert_eq!(headers[header::CONTENT_SECURITY_POLICY], "sandbox");
    }

    #[tokio::test]
    async fn lists_works_in_the_requested_order() {
        let shelf = shelf();
        // Work 1 comes first by title ("Example Anonymous Work") and by age
        // (both were added in the same second, so the id breaks the tie).
        let one_is_first =
            |body: &str| body.find("/works/1").unwrap() < body.find("/works/2").unwrap();

        // Default is Updated descending (anonymous Apr > WIP Mar > basic Jan).
        assert_eq!(ids_at(&shelf.app, "/").await, [1, 3, 2]);
        let (_, _, body) = get(&shelf.app, "/").await;
        assert!(
            body.contains(r#"<option value="updated" selected>"#),
            "{body}"
        );
        assert!(body.contains(r#"<option value="desc" selected>"#), "{body}");

        let (_, _, body) = get(&shelf.app, "/?sort=title&dir=asc").await;
        assert!(one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/?sort=title&dir=desc").await;
        assert!(!one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/?sort=recent&dir=asc").await;
        assert!(one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/?sort=recent&dir=desc").await;
        assert!(!one_is_first(&body));
    }

    /// The work links on a page, such as `[3, 1, 2]`.
    fn work_ids(body: &str) -> Vec<u32> {
        body.split(r#"href="/works/"#)
            .skip(1)
            .map(|rest| rest.split('"').next().unwrap().parse().unwrap())
            .collect()
    }

    async fn ids_at(app: &Router, uri: &str) -> Vec<u32> {
        let (status, _, body) = get(app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        work_ids(&body)
    }

    #[tokio::test]
    async fn filters_and_sorts_the_work_lists() {
        let shelf = shelf();
        let ids = |uri| ids_at(&shelf.app, uri);

        assert_eq!(ids("/?rating=teen").await, [3]);
        assert_eq!(ids("/?rating=general").await, [1, 2]);
        assert_eq!(ids("/?rating=explicit").await, Vec::<u32>::new());
        assert_eq!(ids("/?sort=words&dir=desc").await, [3, 1, 2]);
        assert_eq!(ids("/?sort=words&dir=asc").await, [2, 1, 3]);
        // The search and the tag page take the same options.
        assert_eq!(ids("/?q=example&rating=teen").await, [3]);
        let fandom = format!("/fandom/{}?rating=teen", shelf.fandom_id);
        assert_eq!(ids(&fandom).await, Vec::<u32>::new());
    }

    #[tokio::test]
    async fn the_sort_form_keeps_the_chosen_options() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/?q=example&rating=teen&sort=words&dir=desc").await;
        assert!(body.contains(r#"<option value="teen" selected>"#), "{body}");
        assert!(
            body.contains(r#"<option value="words" selected>"#),
            "{body}"
        );
        assert!(body.contains(r#"<option value="desc" selected>"#), "{body}");
        assert!(body.contains(r#"name="q" value="example""#), "{body}");
        assert!(body.contains(r#"class="filters""#), "{body}");
    }

    #[tokio::test]
    async fn an_unknown_filter_value_is_a_bad_request() {
        let shelf = shelf();
        let (status, _, _) = get(&shelf.app, "/?rating=bogus").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn search_finds_works_and_escapes_the_query() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/?q=one-shot").await;
        assert!(body.contains("1 work"), "{body}");
        assert!(body.contains("/works/2"), "{body}");

        let (_, _, body) = get(&shelf.app, "/?q=%3Cscript%3Ealert(1)%3C%2Fscript%3E").await;
        assert!(body.contains("0 works"), "{body}");
        assert!(body.contains("&lt;script&gt;alert(1)"), "{body}");
        assert!(!body.contains("<script>alert"), "{body}");
    }

    #[tokio::test]
    async fn empty_search_shows_the_full_shelf() {
        let shelf = shelf();
        let (status, _, body) = get(&shelf.app, "/?q=").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("3 works"), "{body}");
        assert!(body.contains(r#"class="works""#), "{body}");
    }

    #[tokio::test]
    async fn pager_links_keep_the_filters() {
        let shelf = shelf();
        // One page of three works does not need a pager.
        let (_, _, body) = get(&shelf.app, "/").await;
        assert!(!body.contains(r#"class="pager""#), "{body}");

        let (_, _, body) = get(&shelf.app, "/fandoms").await;
        assert!(body.contains("in total"), "{body}");
        // Default is most works first.
        assert!(
            body.contains(r#"<option value="count" selected>"#),
            "{body}"
        );
        assert!(body.contains(r#"<option value="desc" selected>"#), "{body}");
    }

    #[tokio::test]
    async fn tag_lists_and_tag_pages() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/fandoms").await;
        assert!(body.contains("Example Fandom"), "{body}");
        assert!(body.contains(r#"type="search""#), "{body}");

        let (_, _, body) = get(&shelf.app, "/fandoms?q=fandom+a").await;
        assert!(body.contains("1 in total"), "{body}");
        assert!(body.contains("Example Fandom A"), "{body}");
        assert!(!body.contains("Example Fandom B"), "{body}");

        let (status, _, body) = get(&shelf.app, &format!("/fandom/{}", shelf.fandom_id)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("<h1>Fandom: "), "{body}");
        assert!(!body.contains("← "), "{body}");
        assert!(body.contains("Example One-Shot"), "{body}");
        assert!(body.contains(r#"type="search""#), "{body}");

        // Search narrows works inside a tag page too.
        let (_, _, body) = get(
            &shelf.app,
            &format!("/fandom/{}?q=nothing-matches", shelf.fandom_id),
        )
        .await;
        assert!(body.contains("0 works"), "{body}");

        let (_, _, body) = get(&shelf.app, &format!("/author/{}", shelf.author_id)).await;
        assert!(body.contains("1 work"), "{body}");
    }

    #[tokio::test]
    async fn a_tag_page_only_exists_under_its_own_kind() {
        let shelf = shelf();
        let (status, _, _) = get(&shelf.app, &format!("/character/{}", shelf.fandom_id)).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
        let (status, _, _) = get(&shelf.app, "/fandom/9999").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn the_reader_shows_the_text_with_links_to_tags() {
        let shelf = shelf();
        let (status, _, body) = get(&shelf.app, "/works/2").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("Character A made tea"), "{body}");
        assert!(body.contains("Published 2026-01-01"), "{body}");
        assert!(body.contains("Additional Tags"), "{body}");
        assert!(body.contains(">Fluff</a>"), "{body}");
        assert!(
            body.contains(&format!(r#"href="/fandom/{}""#, shelf.fandom_id)),
            "{body}"
        );
        assert!(body.contains(r#"href="/raw/2""#), "{body}");
    }

    #[tokio::test]
    async fn a_work_page_is_in_the_language_of_the_work() {
        let shelf = shelf();
        let (_, _, english) = get(&shelf.app, "/works/2").await;
        assert!(english.contains(r#"<html lang="en">"#), "{english}");

        let dir = tempdir().unwrap();
        let library = dir.path().join("library");
        fs::create_dir(&library).unwrap();
        let other = BASIC.replace("<dd>English</dd>", "<dd>Example Language</dd>");
        fs::write(library.join("basic.html"), other).unwrap();
        let db_path = dir.path().join("nook.sqlite");
        let mut conn = database::open(&db_path).unwrap();
        indexer::index(&mut conn, std::slice::from_ref(&library)).unwrap();
        let app = router(conn, dir.path().join("config.toml"), db_path);

        let (_, _, page) = get(&app, "/works/1").await;
        assert!(page.contains("<html>"), "{page}");
        let (_, _, shelf_page) = get(&app, "/").await;
        assert!(shelf_page.contains(r#"<html lang="en">"#), "{shelf_page}");
    }

    #[tokio::test]
    async fn raw_is_the_original_file() {
        let shelf = shelf();
        let (status, headers, body) = get(&shelf.app, "/raw/2").await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(headers[header::CONTENT_TYPE], "text/html; charset=utf-8");
        assert_eq!(body, BASIC);
    }

    #[tokio::test]
    async fn an_epub_reads_in_the_reader_and_downloads_as_itself() {
        let dir = tempdir().unwrap();
        let library = dir.path().join("library");
        fs::create_dir(&library).unwrap();
        let epub = crate::epub::fixture();
        fs::write(library.join("example.epub"), &epub).unwrap();
        let db_path = dir.path().join("nook.sqlite");
        let mut conn = database::open(&db_path).unwrap();
        indexer::index(&mut conn, std::slice::from_ref(&library)).unwrap();
        let app = router(conn, dir.path().join("config.toml"), db_path);

        let (status, _, page) = get(&app, "/works/1").await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("Chapter 1: Example Beginning"), "{page}");
        assert!(page.contains("Original file (EPUB)"), "{page}");

        let response = app
            .oneshot(Request::get("/raw/1").body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/epub+zip"
        );
        assert!(
            response.headers()[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .starts_with("attachment")
        );
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        assert_eq!(body, epub);
    }

    #[tokio::test]
    async fn the_reader_shows_one_chapter_per_page() {
        let shelf = shelf();
        // Work 3 has three chapters, and notes that are only at the end.
        let (status, _, first) = get(&shelf.app, "/works/3").await;
        assert_eq!(status, StatusCode::OK);
        assert!(first.contains("The first placeholder chapter."), "{first}");
        assert!(
            !first.contains("The second placeholder chapter."),
            "{first}"
        );
        assert!(first.contains("Chapter 1: Example Beginning"), "{first}");
        assert!(first.contains("Chapters (3)"), "{first}");
        // The script keeps your place by the AO3 work ID, which `reset` does not change.
        assert!(
            first.contains(r#"<article class="reader" data-work="100002" data-chapter="1">"#),
            "{first}"
        );
        assert!(first.contains(r#"rel="next" href="/works/3/2""#), "{first}");
        assert!(!first.contains(r#"rel="prev""#), "{first}");
        assert!(!first.contains("Placeholder end notes."), "{first}");

        let (_, _, second) = get(&shelf.app, "/works/3/2").await;
        assert!(
            second.contains("The second placeholder chapter."),
            "{second}"
        );
        assert!(second.contains("Placeholder chapter notes."), "{second}");
        assert!(
            second.contains(r#"rel="prev" href="/works/3/1""#),
            "{second}"
        );
        assert!(
            second.contains(r#"rel="next" href="/works/3/3""#),
            "{second}"
        );
        // The list is above the text, and Previous and Next are below it.
        let at = |needle: &str| second.find(needle).expect(needle);
        assert!(at("Chapters (3)") < at("The second placeholder chapter."));
        assert!(at("The second placeholder chapter.") < at(r#"rel="prev""#));
        assert_eq!(second.matches("Chapters (").count(), 1, "{second}");

        let (_, _, last) = get(&shelf.app, "/works/3/3").await;
        assert!(last.contains("The third placeholder chapter."), "{last}");
        assert!(last.contains("Placeholder end notes."), "{last}");
        assert!(!last.contains(r#"rel="next""#), "{last}");
    }

    #[tokio::test]
    async fn the_summary_is_on_the_first_chapter_only_and_the_details_on_every_chapter() {
        let shelf = shelf();
        let summary = "Placeholder WIP summary with plural tag labels.";

        let (_, _, first) = get(&shelf.app, "/works/3").await;
        assert!(first.contains("<h3>Summary</h3>"), "{first}");
        let at = |needle: &str| first.find(needle).expect(needle);
        assert!(at("Chapters (3)") < at(summary));
        assert!(at(summary) < at("The first placeholder chapter."));

        for uri in ["/works/3", "/works/3/2", "/works/3/3"] {
            let (_, _, body) = get(&shelf.app, uri).await;
            for shown in [
                "<h1>Example WIP</h1>",
                "Chapters 3/?",
                r#"class="work-tags""#,
                "Example Fandom A",
                "Original file",
            ] {
                assert!(body.contains(shown), "{uri}: {shown}: {body}");
            }
            assert_eq!(body.contains(summary), uri == "/works/3", "{uri}: {body}");
        }

        // A one-chapter work shows its summary.
        let (_, _, one) = get(&shelf.app, "/works/2").await;
        assert!(one.contains("A short placeholder summary"), "{one}");
    }

    #[tokio::test]
    async fn the_appearance_panel_lists_the_themes_and_marks_the_one_in_use() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/").await;
        assert!(!body.contains("Text size"), "{body}");
        assert!(body.contains(r#"href="/theme.css""#), "{body}");
        assert!(body.contains(r#"href="/themes""#), "{body}");
        for theme in theme::BUILT_IN.iter() {
            let pressed = theme.name == "Snow";
            assert!(
                body.contains(&format!(
                    r#"value="{}" aria-pressed="{pressed}""#,
                    theme.name
                )),
                "{}: {body}",
                theme.name
            );
        }
    }

    const HERE: &str = "http://127.0.0.1:7600";

    /// Posts a form from this computer. Returns the status, the redirect, and the body.
    async fn post_form(
        app: &Router,
        uri: &str,
        body: &str,
        origin: &str,
        referer: &str,
    ) -> (StatusCode, String, String) {
        let request = Request::post(uri)
            .header(header::HOST, "127.0.0.1:7600")
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .header(header::ORIGIN, origin)
            .header(header::REFERER, referer)
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 9))))
            .body(Body::from(body.to_string()))
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .map_or("", |value| value.to_str().unwrap())
            .to_string();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, location, String::from_utf8(body.to_vec()).unwrap())
    }

    async fn choose(app: &Router, name: &str, origin: &str, referer: &str) -> (StatusCode, String) {
        let body = serde_urlencoded::to_string([("name", name)]).unwrap();
        let (status, location, _) = post_form(app, "/theme", &body, origin, referer).await;
        (status, location)
    }

    /// Posts `form` to a `/themes/...` route, from the Themes page.
    async fn themes_post(app: &Router, uri: &str, form: &str) -> (StatusCode, String, String) {
        post_form(app, uri, form, HERE, &format!("{HERE}/themes")).await
    }

    /// Gets a page that only this computer may see.
    async fn local_get(app: &Router, uri: &str) -> String {
        let request = Request::get(uri)
            .header(header::HOST, "127.0.0.1:7600")
            .extension(ConnectInfo(SocketAddr::from(([127, 0, 0, 1], 9))))
            .body(Body::empty())
            .unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::OK, "{uri}");
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(body.to_vec()).unwrap()
    }

    fn name_form(name: &str) -> String {
        serde_urlencoded::to_string([("name", name)]).unwrap()
    }

    fn saved_config(shelf: &Shelf) -> Config {
        Config::load(&shelf.dir.path().join("config.toml")).unwrap()
    }

    #[tokio::test]
    async fn a_built_in_theme_can_be_copied_but_not_edited() {
        let shelf = shelf();
        let page = local_get(&shelf.app, "/themes?edit=Night").await;
        assert!(page.contains("Duplicate"), "{page}");
        assert!(!page.contains(r#"id="editor""#), "{page}");
        assert!(!page.contains("Delete"), "{page}");

        let (status, location, _) =
            themes_post(&shelf.app, "/themes/duplicate", &name_form("Night")).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/themes?edit=Night+copy");
        let (_, location, _) =
            themes_post(&shelf.app, "/themes/duplicate", &name_form("Night")).await;
        assert_eq!(location, "/themes?edit=Night+copy+2");

        let config = saved_config(&shelf);
        let names: Vec<&str> = config.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Night copy", "Night copy 2"]);
        assert_eq!(config.themes[0].bg, theme::find(&[], "Night").bg);

        let page = local_get(&shelf.app, "/themes?edit=Night+copy").await;
        assert!(page.contains(r#"id="editor""#), "{page}");
        assert!(page.contains(r#"value="Night copy""#), "{page}");
        assert!(
            page.contains(r#"action="/themes/save?original=Night+copy""#),
            "{page}"
        );
        assert!(page.contains("--bg: #111316;"), "the preview: {page}");
        let (_, _, home) = get(&shelf.app, "/").await;
        assert!(
            home.contains(r#"value="Night copy 2""#),
            "the panel: {home}"
        );
    }

    #[tokio::test]
    async fn your_theme_is_saved_renamed_and_used() {
        let shelf = shelf();
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Sepia")).await;
        choose(&shelf.app, "Sepia copy", HERE, HERE).await;

        let edited = Theme {
            name: "Mine".to_string(),
            accent: "#123456".to_string(),
            font: "serif".to_string(),
            text_size: 120.0,
            width: 40.0,
            justify: true,
            ..theme::find(&[], "Sepia").clone()
        };
        let form = serde_urlencoded::to_string(&edited).unwrap();
        let (status, location, _) =
            themes_post(&shelf.app, "/themes/save?original=Sepia+copy", &form).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/themes?edit=Mine");

        let config = saved_config(&shelf);
        assert_eq!(config.themes, [edited]);
        assert_eq!(
            config.theme, "Mine",
            "the theme in use follows its new name"
        );
        let (_, _, css) = get(&shelf.app, "/theme.css").await;
        for line in [
            "--accent: #123456;",
            "--text-size: 1.2rem;",
            "--width: 40rem;",
            "--align: justify;",
            "--font: Georgia",
        ] {
            assert!(css.contains(line), "{line} in {css}");
        }
        let page = local_get(&shelf.app, "/themes").await;
        assert!(page.contains("Saved Mine."), "{page}");
    }

    #[tokio::test]
    async fn a_theme_with_a_mistake_comes_back_as_typed() {
        let shelf = shelf();
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Paper")).await;
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Sepia")).await;
        let before = saved_config(&shelf);

        for (theme, problem) in [
            (
                Theme {
                    name: "Paper copy".to_string(),
                    width: 500.0,
                    ..Theme::default()
                },
                "Width goes from 30 to 90.",
            ),
            (
                Theme {
                    name: "night".to_string(),
                    ..Theme::default()
                },
                "night is taken.",
            ),
            (
                Theme {
                    name: "Sepia copy".to_string(),
                    ..Theme::default()
                },
                "Sepia copy is taken.",
            ),
        ] {
            let form = serde_urlencoded::to_string(&theme).unwrap();
            let (status, _, page) =
                themes_post(&shelf.app, "/themes/save?original=Paper+copy", &form).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{problem}");
            assert!(page.contains(problem), "{problem}: {page}");
            assert!(
                page.contains(&format!(r#"value="{}""#, theme.name)),
                "{page}"
            );
        }
        assert_eq!(saved_config(&shelf), before);
    }

    #[tokio::test]
    async fn deleting_the_theme_in_use_goes_back_to_the_default() {
        let shelf = shelf();
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Night")).await;
        choose(&shelf.app, "Night copy", HERE, HERE).await;
        let (status, location, _) =
            themes_post(&shelf.app, "/themes/delete", &name_form("Night copy")).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/themes");
        let config = saved_config(&shelf);
        assert!(config.themes.is_empty());
        assert_eq!(config.theme, "Snow");

        // Built-in themes are not yours to delete or save over.
        themes_post(&shelf.app, "/themes/delete", &name_form("Night")).await;
        let form = serde_urlencoded::to_string(&theme::BUILT_IN[0]).unwrap();
        themes_post(&shelf.app, "/themes/save?original=Snow", &form).await;
        assert_eq!(saved_config(&shelf), config);
    }

    #[tokio::test]
    async fn theme_changes_refuse_other_sites() {
        let shelf = shelf();
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Night")).await;
        let before = saved_config(&shelf);
        let form = serde_urlencoded::to_string(&Theme {
            name: "Evil".to_string(),
            ..Theme::default()
        })
        .unwrap();
        for (uri, body) in [
            ("/themes/duplicate", name_form("Night")),
            ("/themes/delete", name_form("Night copy")),
            ("/themes/save?original=Night+copy", form),
            (
                "/themes/paste",
                serde_urlencoded::to_string([("toml", theme::BUILT_IN[0].to_toml())]).unwrap(),
            ),
        ] {
            let (status, _, _) =
                post_form(&shelf.app, uri, &body, "https://evil.example", HERE).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
        }
        assert_eq!(saved_config(&shelf), before);
    }

    fn paste_form(text: &str) -> String {
        serde_urlencoded::to_string([("toml", text)]).unwrap()
    }

    #[tokio::test]
    async fn a_theme_copied_as_toml_pastes_back_under_a_free_name() {
        let shelf = shelf();
        themes_post(&shelf.app, "/themes/duplicate", &name_form("Night")).await;
        let page = local_get(&shelf.app, "/themes?edit=Night+copy").await;
        assert!(
            page.contains("[[themes]]\nname = &quot;Night copy&quot;\nbg = &quot;#111316&quot;"),
            "{page}"
        );

        let copied = saved_config(&shelf).themes[0].to_toml();
        let (status, location, _) =
            themes_post(&shelf.app, "/themes/paste", &paste_form(&copied)).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/themes?edit=Night+copy+copy");

        let two = "[[themes]]\nname = \"Example\"\n[[themes]]\nname = \"example\"\nindent = 2.0\n";
        themes_post(&shelf.app, "/themes/paste", &paste_form(two)).await;
        let page = local_get(&shelf.app, "/themes").await;
        assert!(page.contains("Added Example, example copy."), "{page}");

        let config = saved_config(&shelf);
        let names: Vec<&str> = config.themes.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(
            names,
            ["Night copy", "Night copy copy", "Example", "example copy"]
        );
        assert_eq!(config.themes[1].bg, theme::find(&[], "Night").bg);
        assert_eq!(config.themes[3].indent, 2.0);
        assert_eq!(config.themes[3].bg, theme::BUILT_IN[0].bg);
    }

    #[tokio::test]
    async fn a_pasted_mistake_comes_back_as_pasted() {
        let shelf = shelf();
        let before = saved_config(&shelf);
        let text = "[[themes]]\nname = \"Mine\"\naccent = \"red\"\n";
        let (status, _, page) = themes_post(&shelf.app, "/themes/paste", &paste_form(text)).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(
            page.contains("Mine: Accent is not a color like #12ab34."),
            "{page}"
        );
        assert!(page.contains(r#"<details class="paste" open>"#), "{page}");
        assert!(page.contains("accent = &quot;red&quot;"), "{page}");
        assert_eq!(saved_config(&shelf), before);
    }

    #[tokio::test]
    async fn a_broken_theme_in_the_config_is_shown_but_not_used() {
        let shelf = shelf();
        let path = shelf.dir.path().join("config.toml");
        let mut config = saved_config(&shelf);
        config.themes.push(Theme {
            name: "Broken".to_string(),
            bg: "red".to_string(),
            ..Theme::default()
        });
        config.theme = "Broken".to_string();
        config.save(&path).unwrap();

        let page = local_get(&shelf.app, "/themes").await;
        assert!(
            page.contains("Not used: Broken. Background is not a color like #12ab34."),
            "{page}"
        );
        let (_, _, css) = get(&shelf.app, "/theme.css").await;
        assert!(css.contains("--bg: #f9fbfd;"), "{css}");
    }

    #[tokio::test]
    async fn a_chosen_theme_is_saved_and_used_on_every_page() {
        let shelf = shelf();
        let (_, headers, css) = get(&shelf.app, "/theme.css").await;
        assert_eq!(headers[header::CONTENT_TYPE], "text/css; charset=utf-8");
        assert_eq!(headers[header::CACHE_CONTROL], "no-cache");
        assert!(css.contains("--bg: #f9fbfd;"), "{css}");

        let here = "http://127.0.0.1:7600";
        let (status, location) =
            choose(&shelf.app, "Night", here, &format!("{here}/works/2")).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/works/2");

        let (_, _, css) = get(&shelf.app, "/theme.css").await;
        assert!(css.contains("color-scheme: dark;"), "{css}");
        assert!(css.contains("--bg: #111316;"), "{css}");
        let (_, _, page) = get(&shelf.app, "/works/2").await;
        assert!(
            page.contains(r#"value="Night" aria-pressed="true""#),
            "{page}"
        );
        let saved = Config::load(&shelf.dir.path().join("config.toml")).unwrap();
        assert_eq!(saved.theme, "Night");
    }

    #[tokio::test]
    async fn choosing_a_theme_refuses_other_sites_and_unknown_themes() {
        let shelf = shelf();
        let here = "http://127.0.0.1:7600";
        let (status, _) = choose(&shelf.app, "Night", "https://evil.example", here).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _) = choose(&shelf.app, "Nope", here, here).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        let (_, _, css) = get(&shelf.app, "/theme.css").await;
        assert!(css.contains("--bg: #f9fbfd;"), "{css}");

        // Back to the page only if it was on this site.
        for referer in [
            "https://evil.example/x",
            "http://127.0.0.1:7600//evil.example",
        ] {
            let (_, location) = choose(&shelf.app, "Sepia", here, referer).await;
            assert_eq!(location, "/", "{referer}");
        }
    }

    #[tokio::test]
    async fn a_one_chapter_work_has_no_chapter_links() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/works/2").await;
        assert!(!body.contains("chapter-nav"), "{body}");
        assert!(!body.contains("Chapters ("), "{body}");
        let (status, _, _) = get(&shelf.app, "/works/2/1").await;
        assert_eq!(status, StatusCode::OK);
    }

    #[tokio::test]
    async fn unknown_works_and_chapters_are_404() {
        let shelf = shelf();
        for uri in [
            "/works/999",
            "/works/999/1",
            "/works/3/0",
            "/works/3/4",
            "/works/2/2",
            "/raw/999",
            "/nothing-here",
        ] {
            let (status, _, _) = get(&shelf.app, uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
    }

    #[tokio::test]
    async fn a_deleted_file_is_still_read_until_the_next_index_but_has_no_raw_page() {
        let shelf = shelf();
        fs::remove_file(shelf.dir.path().join("library").join("basic.html")).unwrap();

        let (status, _, body) = get(&shelf.app, "/works/2").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("Character A made tea"), "{body}");
        let (status, _, _) = get(&shelf.app, "/raw/2").await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }

    #[tokio::test]
    async fn random_redirects_to_a_work() {
        let shelf = shelf();
        let request = Request::get("/random").body(Body::empty()).unwrap();
        let response = shelf.app.clone().oneshot(request).await.unwrap();
        assert_eq!(response.status(), StatusCode::SEE_OTHER);
        let location = response.headers()[header::LOCATION].to_str().unwrap();
        assert!(
            ["/works/1", "/works/2", "/works/3"].contains(&location),
            "{location}"
        );
    }

    #[tokio::test]
    async fn random_on_an_empty_shelf_says_so() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("nook.sqlite");
        let conn = database::open(&db_path).unwrap();
        let app = router(conn, dir.path().join("config.toml"), db_path);
        let (status, _, body) = get(&app, "/random").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("No works yet"), "{body}");
        assert!(body.contains(r#"href="/manage""#), "{body}");
        assert!(!body.contains("ao3-nook index"), "{body}");
    }

    #[tokio::test]
    async fn an_empty_shelf_says_how_to_start() {
        let dir = tempdir().unwrap();
        let db_path = dir.path().join("nook.sqlite");
        let conn = database::open(&db_path).unwrap();
        let app = router(conn, dir.path().join("config.toml"), db_path);
        let (_, _, body) = get(&app, "/").await;
        assert!(body.contains("0 works"), "{body}");
        assert!(
            body.contains(r#"Add folders from <a href="/manage">Manage</a>."#),
            "{body}"
        );
    }

    #[tokio::test]
    async fn serves_the_static_files() {
        let shelf = shelf();
        let (_, headers, body) = get(&shelf.app, "/static/style.css").await;
        assert_eq!(headers[header::CONTENT_TYPE], "text/css; charset=utf-8");
        assert!(body.contains("--bg"));
        let (_, headers, _) = get(&shelf.app, "/static/settings.js").await;
        assert_eq!(
            headers[header::CONTENT_TYPE],
            "text/javascript; charset=utf-8"
        );
    }

    fn manage_request(
        method: &str,
        uri: &str,
        body: &str,
        origin: Option<&str>,
        peer: [u8; 4],
    ) -> Request<Body> {
        let mut builder = Request::builder()
            .method(method)
            .uri(uri)
            .header(header::HOST, "127.0.0.1:7600");
        if method == "POST" {
            builder = builder.header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        }
        if let Some(origin) = origin {
            builder = builder.header(header::ORIGIN, origin);
        }
        let mut request = builder.body(Body::from(body.to_string())).unwrap();
        request
            .extensions_mut()
            .insert(ConnectInfo(SocketAddr::from((peer, 9))));
        request
    }

    async fn manage_call(
        app: &Router,
        method: &str,
        uri: &str,
        body: &str,
        origin: Option<&str>,
        peer: [u8; 4],
    ) -> (StatusCode, String, String) {
        let response = app
            .clone()
            .oneshot(manage_request(method, uri, body, origin, peer))
            .await
            .unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or("")
            .to_string();
        let body = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        (status, location, String::from_utf8(body.to_vec()).unwrap())
    }

    #[tokio::test]
    async fn manage_shows_about_and_saves_a_port() {
        let shelf = shelf();
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains(env!("CARGO_PKG_REPOSITORY")), "{html}");
        assert!(html.contains(r#"value="7600""#), "{html}");

        let (status, location, _) = manage_call(
            &shelf.app,
            "POST",
            "/manage/port",
            "port=9000",
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, "/manage")
        );
        let config_path = shelf.dir.path().join("config.toml");
        assert_eq!(Config::load(&config_path).unwrap().port, 9000);
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("Restart the server to use 9000"), "{html}");
        assert!(html.contains(r#"value="9000""#), "{html}");

        manage_call(
            &shelf.app,
            "POST",
            "/manage/port",
            "port=0",
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(Config::load(&config_path).unwrap().port, 9000);
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("1 to 65535"), "{html}");
    }

    #[tokio::test]
    async fn manage_lists_folders_and_indexes_what_it_adds() {
        let shelf = shelf();
        let (status, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(html.contains("Folders"), "{html}");
        assert!(html.contains(env!("CARGO_PKG_VERSION")), "{html}");
        assert!(
            html.contains(&shelf.library().display().to_string()),
            "{html}"
        );
        assert!(html.contains("3 works"), "{html}");
        assert!(html.contains("ao3-nook reset"), "{html}");

        let extra = shelf.dir.path().join("extra");
        fs::create_dir(&extra).unwrap();
        fs::write(extra.join("more.html"), PSEUD_SERIES).unwrap();
        let body = format!("dir={}", extra.display());
        let (status, location, _) = manage_call(
            &shelf.app,
            "POST",
            "/manage/add",
            &body,
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(location, "/manage");
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("Added"), "{html}");
        assert!(html.contains(&extra.display().to_string()), "{html}");

        let (status, _, _) = manage_call(
            &shelf.app,
            "POST",
            "/manage/index",
            "",
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let (_, _, home) = get(&shelf.app, "/").await;
        assert!(home.contains("4 works"), "{home}");

        let body = format!("dir={}", extra.display());
        manage_call(
            &shelf.app,
            "POST",
            "/manage/remove",
            &body,
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(!html.contains(&extra.display().to_string()), "{html}");
        assert!(html.contains("Removed. Index to take its works"), "{html}");
    }

    #[tokio::test]
    async fn an_index_that_fails_says_why_on_manage_and_can_be_run_again() {
        let shelf = shelf();
        let library = shelf.library();
        let moved = shelf.dir.path().join("moved");
        fs::rename(&library, &moved).unwrap();
        let index = || {
            manage_call(
                &shelf.app,
                "POST",
                "/manage/index",
                "",
                Some("http://127.0.0.1:7600"),
                [127, 0, 0, 1],
            )
        };
        let (status, location, _) = index().await;
        assert_eq!(
            (status, location.as_str()),
            (StatusCode::SEE_OTHER, "/manage")
        );
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("Index failed"), "{html}");
        assert!(html.contains("folder does not exist"), "{html}");
        let (_, _, home) = get(&shelf.app, "/").await;
        assert!(home.contains("3 works"), "{home}");

        fs::rename(&moved, &library).unwrap();
        index().await;
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("Indexed: 0 added"), "{html}");
    }

    #[tokio::test]
    async fn manage_refuses_another_site_and_another_machine() {
        let shelf = shelf();
        let extra = shelf.dir.path().join("nope");
        fs::create_dir(&extra).unwrap();
        let body = format!("dir={}", extra.display());
        let (status, _, _) = manage_call(
            &shelf.app,
            "POST",
            "/manage/add",
            &body,
            Some("https://evil.example"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(!html.contains(&extra.display().to_string()), "{html}");

        let (status, _, _) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [8, 8, 8, 8]).await;
        assert_eq!(status, StatusCode::NOT_FOUND);

        let (status, _, _) = manage_call(
            &shelf.app,
            "POST",
            "/manage/add",
            "dir=extra",
            Some("http://127.0.0.1:7600"),
            [127, 0, 0, 1],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let (_, _, html) =
            manage_call(&shelf.app, "GET", "/manage", "", None, [127, 0, 0, 1]).await;
        assert!(html.contains("full path"), "{html}");
    }

    async fn status_for_host(app: &Router, host: &str) -> StatusCode {
        let request = Request::get("/")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap();
        app.clone().oneshot(request).await.unwrap().status()
    }

    #[tokio::test]
    async fn refuse_pages_that_name_another_host() {
        let shelf = shelf();
        for host in [
            "localhost:7600",
            "LOCALHOST:7600",
            "127.0.0.1",
            "127.0.0.1:7600",
            "[::1]:7600",
        ] {
            assert_eq!(
                status_for_host(&shelf.app, host).await,
                StatusCode::OK,
                "{host}"
            );
        }
        for host in [
            "evil.example:7600",
            "127.0.0.1.evil.example",
            "nook.lan:7600",
            "[::2]:7600",
            "[::1]evil.example",
            "127.0.0.1:80@evil.example",
            "evil@localhost:7600",
            "",
        ] {
            assert_eq!(
                status_for_host(&shelf.app, host).await,
                StatusCode::FORBIDDEN,
                "{host}"
            );
        }
    }
}

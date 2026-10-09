//! The local web server: the shelf pages, the reader, and the original files.

mod pages;

use std::io;
use std::sync::{Arc, Mutex, MutexGuard};

use anyhow::Result;
use axum::Router;
use axum::extract::{Path, Query, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::get;
use maud::Markup;
use rusqlite::Connection;
use serde::Deserialize;
use tracing::{debug, error, info};

use crate::database::{self, Dir, Filter, RatingFilter, StatusFilter, TagSort, WorkSort};
use crate::parser::TagKind;
use crate::reader;

type AppState = Arc<Mutex<Connection>>;

const STYLE_CSS: &str = include_str!("../static/style.css");
const SETTINGS_JS: &str = include_str!("../static/settings.js");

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

#[derive(Deserialize)]
struct WorkListQuery {
    #[serde(default)]
    q: String,
    #[serde(default)]
    sort: WorkSort,
    #[serde(default)]
    dir: Dir,
    #[serde(default)]
    rating: RatingFilter,
    #[serde(default)]
    status: StatusFilter,
}

impl WorkListQuery {
    fn filter(&self) -> Filter {
        Filter {
            rating: self.rating,
            status: self.status,
        }
    }
}

#[derive(Deserialize)]
struct TagListQuery {
    #[serde(default)]
    sort: TagSort,
    #[serde(default)]
    dir: Dir,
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
pub fn run(conn: Connection, host: &str, port: u16) -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let listener = tokio::net::TcpListener::bind((host, port)).await?;
        info!("Serving at http://{host}:{port} (Ctrl-C to stop)");
        axum::serve(listener, router(conn)).await?;
        Ok(())
    })
}

fn router(conn: Connection) -> Router {
    let mut router = Router::new()
        .route("/", get(home))
        .route("/search", get(search))
        .route("/random", get(random))
        .route("/works", get(works))
        .route("/works/{id}", get(work))
        .route("/raw/{id}", get(raw))
        .route(
            "/static/style.css",
            get(|| async { asset("text/css", STYLE_CSS) }),
        )
        .route(
            "/static/settings.js",
            get(|| async { asset("text/javascript", SETTINGS_JS) }),
        );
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
    router
        .fallback(|| async { not_found() })
        .layer(middleware::from_fn(finish))
        .with_state(Arc::new(Mutex::new(conn)))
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

fn db(state: &AppState) -> MutexGuard<'_, Connection> {
    state.lock().expect("database lock poisoned")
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

/// `None` if the file is gone (the work is stale until the next `index`).
async fn read_file(path: &str) -> Result<Option<Vec<u8>>> {
    match tokio::fs::read(path).await {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e.into()),
    }
}

async fn home(State(state): State<AppState>) -> Result<Markup, AppError> {
    let conn = db(&state);
    let count = database::count_works(&conn)?;
    let recent = database::list_works(
        &conn,
        Filter::default(),
        WorkSort::Recent,
        Dir::Desc,
        Some(20),
    )?;
    Ok(pages::home(count, &recent))
}

async fn works(
    State(state): State<AppState>,
    Query(query): Query<WorkListQuery>,
) -> Result<Markup, AppError> {
    let works = database::list_works(&db(&state), query.filter(), query.sort, query.dir, None)?;
    Ok(pages::works(&works, &query))
}

async fn search(
    State(state): State<AppState>,
    Query(query): Query<WorkListQuery>,
) -> Result<Markup, AppError> {
    let text = query.q.trim();
    let works = if text.is_empty() {
        Vec::new()
    } else {
        database::search_works(&db(&state), text, query.filter(), query.sort, query.dir)?
    };
    Ok(pages::search(text, &works, &query))
}

async fn random(State(state): State<AppState>) -> Result<Response, AppError> {
    let id = database::random_work_id(&db(&state))?;
    Ok(match id {
        Some(id) => Redirect::to(&format!("/works/{id}")).into_response(),
        None => pages::message("No works yet. Run `ao3-nook index` first.").into_response(),
    })
}

async fn tag_index(
    State(state): State<AppState>,
    Query(query): Query<TagListQuery>,
    section: Section,
) -> Result<Markup, AppError> {
    let tags = database::tags_of_kind(&db(&state), section.kind, query.sort, query.dir)?;
    Ok(pages::tag_index(section, &tags, query.sort, query.dir))
}

async fn tag_works(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(query): Query<WorkListQuery>,
    section: Section,
) -> Result<Response, AppError> {
    let conn = db(&state);
    let tag = database::get_tag(&conn, id)?.filter(|tag| tag.kind == section.kind.as_str());
    let Some(tag) = tag else {
        return Ok(not_found());
    };
    let works = database::works_for_tag(&conn, id, query.filter(), query.sort, query.dir)?;
    Ok(pages::tag_works(section, &tag, &works, &query).into_response())
}

/// The reader.
async fn work(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Response, AppError> {
    let found = {
        let conn = db(&state);
        match database::get_work(&conn, id)? {
            Some(work) => Some((work, database::work_tags(&conn, id)?)),
            None => None,
        }
    };
    let Some((work, tags)) = found else {
        return Ok(not_found());
    };
    let Some(bytes) = read_file(&work.path).await? else {
        return Ok(not_found());
    };
    let content = reader::extract(&String::from_utf8_lossy(&bytes));
    Ok(pages::work(&work, &tags, &content).into_response())
}

/// The original file, in a sandbox so it cannot run scripts.
async fn raw(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Response, AppError> {
    let path = database::work_path(&db(&state), id)?;
    let Some(path) = path else {
        return Ok(not_found());
    };
    let Some(bytes) = read_file(&path).await? else {
        return Ok(not_found());
    };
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

    struct Shelf {
        dir: TempDir,
        app: Router,
        fandom_id: i64,
        author_id: i64,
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

        let mut conn = database::open(&dir.path().join("nook.sqlite")).unwrap();
        indexer::index(&mut conn, &[library]).unwrap();
        let first_tag =
            |kind| database::tags_of_kind(&conn, kind, TagSort::Name, Dir::Asc).unwrap()[0].id;
        let fandom_id = first_tag(TagKind::Fandom);
        let author_id = first_tag(TagKind::Author);
        Shelf {
            dir,
            app: router(conn),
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
    async fn home_shows_the_count_and_recent_works() {
        let shelf = shelf();
        let (status, _, body) = get(&shelf.app, "/").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("3 works on the shelf"), "{body}");
        assert!(
            body.contains(r#"<a href="/works/2">Example One-Shot</a>"#),
            "{body}"
        );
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

        let (_, _, body) = get(&shelf.app, "/works").await;
        assert!(one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/works?sort=title&dir=desc").await;
        assert!(!one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/works?sort=recent&dir=asc").await;
        assert!(one_is_first(&body));
        let (_, _, body) = get(&shelf.app, "/works?sort=recent&dir=desc").await;
        assert!(!one_is_first(&body));
    }

    /// The work links on a page, such as `[3, 1, 2]`.
    fn work_ids(body: &str) -> Vec<u32> {
        body.split(r#"<a href="/works/"#)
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

        assert_eq!(ids("/works?rating=teen").await, [3]);
        assert_eq!(ids("/works?rating=general").await, [1, 2]);
        assert_eq!(ids("/works?rating=explicit").await, Vec::<u32>::new());
        assert_eq!(ids("/works?status=progress").await, [3]);
        assert_eq!(ids("/works?status=finished").await, [1, 2]);
        assert_eq!(
            ids("/works?status=finished&rating=teen").await,
            Vec::<u32>::new()
        );
        assert_eq!(ids("/works?sort=words&dir=desc").await, [3, 1, 2]);
        assert_eq!(ids("/works?sort=words&dir=asc").await, [2, 1, 3]);
        // The search and the tag page take the same options.
        assert_eq!(ids("/search?q=example&status=progress").await, [3]);
        let fandom = format!("/fandom/{}?status=progress", shelf.fandom_id);
        assert_eq!(ids(&fandom).await, Vec::<u32>::new());
    }

    #[tokio::test]
    async fn the_sort_form_keeps_the_chosen_options() {
        let shelf = shelf();
        let (_, _, body) = get(
            &shelf.app,
            "/search?q=example&rating=teen&sort=words&dir=desc",
        )
        .await;
        assert!(body.contains(r#"<option value="teen" selected>"#), "{body}");
        assert!(
            body.contains(r#"<option value="words" selected>"#),
            "{body}"
        );
        assert!(body.contains(r#"<option value="desc" selected>"#), "{body}");
        assert!(
            body.contains(r#"<input type="hidden" name="q" value="example">"#),
            "{body}"
        );
    }

    #[tokio::test]
    async fn an_unknown_filter_value_is_a_bad_request() {
        let shelf = shelf();
        let (status, _, _) = get(&shelf.app, "/works?rating=bogus").await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn search_finds_works_and_escapes_the_query() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/search?q=one-shot").await;
        assert!(body.contains("1 work"), "{body}");
        assert!(body.contains("/works/2"), "{body}");

        let (_, _, body) = get(&shelf.app, "/search?q=%3Cscript%3Ealert(1)%3C%2Fscript%3E").await;
        assert!(body.contains("0 works"), "{body}");
        assert!(body.contains("&lt;script&gt;alert(1)"), "{body}");
        assert!(!body.contains("<script>alert"), "{body}");
    }

    #[tokio::test]
    async fn empty_search_shows_just_the_form() {
        let shelf = shelf();
        let (status, _, body) = get(&shelf.app, "/search").await;
        assert_eq!(status, StatusCode::OK);
        assert!(!body.contains("class=\"works\""), "{body}");
    }

    #[tokio::test]
    async fn tag_lists_and_tag_pages() {
        let shelf = shelf();
        let (_, _, body) = get(&shelf.app, "/fandoms").await;
        assert!(body.contains("Example Fandom"), "{body}");

        let (status, _, body) = get(&shelf.app, &format!("/fandom/{}", shelf.fandom_id)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("Example One-Shot"), "{body}");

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
        assert!(body.contains("Additional Tags"), "{body}");
        assert!(body.contains(">Fluff</a>"), "{body}");
        assert!(
            body.contains(&format!(r#"href="/fandom/{}""#, shelf.fandom_id)),
            "{body}"
        );
        assert!(body.contains(r#"href="/raw/2""#), "{body}");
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
    async fn unknown_works_and_deleted_files_are_404() {
        let shelf = shelf();
        for uri in ["/works/999", "/raw/999", "/nothing-here"] {
            let (status, _, _) = get(&shelf.app, uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }

        fs::remove_file(shelf.dir.path().join("library").join("basic.html")).unwrap();
        for uri in ["/works/2", "/raw/2"] {
            let (status, _, _) = get(&shelf.app, uri).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        }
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
        let conn = database::open(&dir.path().join("nook.sqlite")).unwrap();
        let (status, _, body) = get(&router(conn), "/random").await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("No works yet"), "{body}");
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
}

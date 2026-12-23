//! The addresses the server answers, and what each does.
//!
//! | Address | Answer |
//! |---|---|
//! | `GET /` | The page for this browser |
//! | `GET /desktop`, `/phone` | That page, remembered from then on |
//! | `GET /page/NAME` | A script or style sheet |
//! | `GET /art.json` | The browser's tile set and pictures |
//! | `GET /api/scene` | The [`Scene`]: what you can see and do |
//! | `GET /api/look?x=1&y=2&z=0` | A closer [`Look`] at a tile |
//! | `POST /api/panel` | The [`Panel`] a [`Show`] asks for: your pockets, crafting… |
//! | `GET /api/overlay/air`, `/heat`, `/power` | That, tile by tile: a [`Shading`] |
//! | `POST /api/request` | Does a [`Request`], and answers with the scene |

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::extract::{Path, Query, Request as HttpRequest, State};
use axum::http::{StatusCode, header};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use nighthawk_api::overlay::{Overlay, Shading};
use nighthawk_api::panel::{Panel, Show};
use nighthawk_api::scene::{Look, Scene};
use nighthawk_api::session::{Answer, Request, Session};
use nighthawk_sim::Pos;
use tower_http::compression::CompressionLayer;

use crate::guard;
use crate::pages::{self, Layout};

/// What every answer needs. Cloning it is cheap: an `Arc` is a counted
/// handle, so all clones share one game, and the `Mutex` lets one request
/// at a time use it.
#[derive(Clone)]
pub struct Shared {
    session: Arc<Mutex<Session>>,
    art: Arc<str>,
}

impl Shared {
    pub fn new(session: Session, art: String) -> Shared {
        Shared {
            session: Arc::new(Mutex::new(session)),
            art: art.into(),
        }
    }

    /// The game, for this request alone until it's let go. A lock is
    /// "poisoned" if something panicked holding it; the game carries on
    /// with what it had.
    pub fn session(&self) -> MutexGuard<'_, Session> {
        self.session.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Runs `work` on the game away from the threads that answer requests,
    /// since a night's sleep takes seconds to work out.
    async fn with<T: Send + 'static>(
        &self,
        work: impl FnOnce(&mut Session) -> T + Send + 'static,
    ) -> Result<T, StatusCode> {
        let shared = self.clone();
        tokio::task::spawn_blocking(move || work(&mut shared.session()))
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)
    }
}

/// Every address, behind the guard, with answers compressed.
pub fn routes(shared: Shared) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/desktop", get(|| choose(Layout::Desktop)))
        .route("/phone", get(|| choose(Layout::Phone)))
        .route("/page/{name}", get(page_file))
        .route("/art.json", get(art))
        .route("/api/scene", get(scene))
        .route("/api/look", get(look))
        .route("/api/panel", post(panel))
        .route("/api/overlay/{of}", get(overlay))
        .route("/api/request", post(request))
        .layer(middleware::from_fn(guarded))
        .layer(CompressionLayer::new())
        .with_state(shared)
}

/// Turns away requests the guard doesn't allow, before anything else.
async fn guarded(request: HttpRequest, next: Next) -> Response {
    if !guard::allows(request.headers()) {
        let why = "Nighthawk only answers to this machine's own name or address.\n";
        return (StatusCode::FORBIDDEN, why).into_response();
    }
    let mut response = next.run(request).await;
    // Always ask again, so a page is never older than the server.
    let fresh = header::HeaderValue::from_static("no-store");
    response.headers_mut().insert(header::CACHE_CONTROL, fresh);
    response
}

async fn home(headers: header::HeaderMap) -> Html<&'static str> {
    Html(Layout::for_browser(&headers).html())
}

/// The switch link: remembers the layout and goes back to the game.
async fn choose(layout: Layout) -> impl IntoResponse {
    ([(header::SET_COOKIE, layout.cookie())], Redirect::to("/"))
}

async fn page_file(Path(name): Path<String>) -> Response {
    match pages::file(&name) {
        Some((kind, text)) => ([(header::CONTENT_TYPE, kind)], text).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

async fn art(State(shared): State<Shared>) -> impl IntoResponse {
    let json = [(header::CONTENT_TYPE, "application/json")];
    (json, shared.art.to_string())
}

async fn scene(State(shared): State<Shared>) -> Result<Json<Scene>, StatusCode> {
    shared.with(|session| session.scene()).await.map(Json)
}

/// An answer about the game, or "not found" on the title menu.
type About<T> = Result<Json<Answer<T>>, StatusCode>;

async fn look(State(shared): State<Shared>, Query(at): Query<Pos>) -> About<Look> {
    let look = shared.with(move |session| session.look(at)).await?;
    look.map(Json).ok_or(StatusCode::NOT_FOUND)
}

/// A `POST`, though it changes nothing: what to show is JSON, as in the
/// choice that opens it.
async fn panel(State(shared): State<Shared>, Json(show): Json<Show>) -> About<Panel> {
    let panel = shared.with(move |session| session.panel(show)).await?;
    panel.map(Json).ok_or(StatusCode::NOT_FOUND)
}

async fn overlay(State(shared): State<Shared>, Path(of): Path<Overlay>) -> About<Shading> {
    let shading = shared.with(move |session| session.overlay(of)).await?;
    shading.map(Json).ok_or(StatusCode::NOT_FOUND)
}

async fn request(
    State(shared): State<Shared>,
    Json(request): Json<Request>,
) -> Result<Json<Scene>, StatusCode> {
    shared
        .with(move |session| session.request(request))
        .await
        .map(Json)
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{Body, to_bytes};
    use nighthawk_api::content::load_start_map;
    use serde_json::{Value, json};
    use tower::ServiceExt;

    fn server() -> Router {
        let map = load_start_map(Some("aft_ring")).unwrap();
        routes(Shared::new(Session::new(map, None, || 7), "{}".into()))
    }

    /// Sends one request and returns the answer.
    async fn ask(server: &Router, method: &str, path: &str, body: Option<Value>) -> Response {
        let mut request = HttpRequest::builder()
            .method(method)
            .uri(path)
            .header(header::HOST, "hydrogen:8080");
        if body.is_some() {
            request = request.header(header::CONTENT_TYPE, "application/json");
        }
        let body = body.map_or_else(Body::empty, |b| Body::from(b.to_string()));
        // `oneshot` hands the request straight to the router: no network.
        server
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap()
    }

    async fn read(response: Response) -> String {
        let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
        String::from_utf8(bytes.to_vec()).unwrap()
    }

    async fn json_of(response: Response) -> Value {
        assert_eq!(response.status(), StatusCode::OK);
        serde_json::from_str(&read(response).await).unwrap()
    }

    #[tokio::test]
    async fn a_game_can_be_started_and_played() {
        let server = server();
        let title = json_of(ask(&server, "GET", "/api/scene", None).await).await;
        assert_eq!(title["screen"]["is"], "title");
        assert_eq!(
            ask(&server, "GET", "/api/look?x=1&y=1&z=0", None)
                .await
                .status(),
            404
        );

        let new = json!({ "revision": 0, "act": { "new_game": { "replace": false } } });
        let game = json_of(ask(&server, "POST", "/api/request", Some(new.clone())).await).await;
        assert_eq!(game["screen"]["is"], "playing");
        assert_eq!(game["revision"], 1);

        // A choice's command goes back just as it came.
        let wait = &game["screen"]["choices"][0]["does"]["commands"];
        let go = json!({ "revision": 1, "act": { "commands": wait } });
        let after = json_of(ask(&server, "POST", "/api/request", Some(go)).await).await;
        let log = after["screen"]["log"].as_array().unwrap();
        assert!(log.contains(&json!("You wait.")));
        let old = json_of(ask(&server, "POST", "/api/request", Some(new)).await).await;
        assert_eq!(old["stale"], true);

        let at = &game["screen"]["player"];
        let path = format!("/api/look?x={}&y={}&z={}", at["x"], at["y"], at["z"]);
        let look = json_of(ask(&server, "GET", &path, None).await).await;
        assert_eq!(look["way"], "here");
    }

    #[tokio::test]
    async fn panels_and_overlays_are_answered_while_playing() {
        let server = server();
        let around = json!({ "around": { "into": null } });
        for path in ["/api/overlay/air", "/api/overlay/smell"] {
            let answer = ask(&server, "GET", path, None).await;
            assert!(answer.status().is_client_error(), "{path}");
        }
        let early = ask(&server, "POST", "/api/panel", Some(around.clone())).await;
        assert_eq!(early.status(), StatusCode::NOT_FOUND);

        let new = json!({ "revision": 0, "act": { "new_game": { "replace": false } } });
        ask(&server, "POST", "/api/request", Some(new)).await;
        for (show, title) in [(json!("inventory"), "Inventory"), (around, "Move things")] {
            let panel = json_of(ask(&server, "POST", "/api/panel", Some(show)).await).await;
            assert_eq!(panel["title"], title);
            assert_eq!(panel["revision"], 1);
        }
        for of in ["air", "heat", "power"] {
            let path = format!("/api/overlay/{of}");
            let shading = json_of(ask(&server, "GET", &path, None).await).await;
            assert_eq!(shading["of"], of);
            assert!(shading["tiles"].is_array());
        }
    }

    #[tokio::test]
    async fn the_pages_and_their_files_are_served() {
        let server = server();
        for (path, says) in [
            ("/", "desktop.js"),
            ("/page/api.js", "/api/scene"),
            ("/art.json", "{}"),
        ] {
            let answer = ask(&server, "GET", path, None).await;
            assert_eq!(answer.headers()[header::CACHE_CONTROL], "no-store");
            assert!(read(answer).await.contains(says), "{path}");
        }
        assert_eq!(
            ask(&server, "GET", "/page/nothing", None).await.status(),
            404
        );
    }

    #[tokio::test]
    async fn the_switch_link_remembers_the_layout() {
        let server = server();
        for (path, cookie) in [("/phone", "layout=phone"), ("/desktop", "layout=desktop")] {
            let answer = ask(&server, "GET", path, None).await;
            assert_eq!(answer.headers()[header::LOCATION], "/");
            let set = answer.headers()[header::SET_COOKIE].to_str().unwrap();
            assert!(set.starts_with(cookie));
        }
    }

    #[tokio::test]
    async fn other_websites_are_turned_away() {
        let request = HttpRequest::builder()
            .uri("/api/scene")
            .header(header::HOST, "evil.example")
            .body(Body::empty());
        let answer = server().oneshot(request.unwrap()).await.unwrap();
        assert_eq!(answer.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn nonsense_requests_are_refused() {
        let bad = json!({ "revision": 0, "act": "explode" });
        let answer = ask(&server(), "POST", "/api/request", Some(bad)).await;
        assert!(answer.status().is_client_error());
    }
}

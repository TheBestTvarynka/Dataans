//! Sign-in window tests.

use common::error::CommandError;
use serde_json::json;
use tauri::Manager;
use tauri::async_runtime::block_on;
use url::Url;

use super::server::TestServer;
use super::{TestApp, invoke_from};
use crate::window::{CF_WINDOW_TITLE, cf_auth};

impl TestApp {
    fn open_sign_in_window(&self, url: &str) -> Result<(), CommandError> {
        block_on(cf_auth(self._app.handle().clone(), url.parse().unwrap()))
    }

    /// Sends the `sign_in` command from the page with the given URL opened in the sign-in window.
    fn sign_in_from(&self, page_url: &str, server: &TestServer) -> Result<(), String> {
        let window = self._app.get_webview_window(CF_WINDOW_TITLE).unwrap();
        let args = json!({ "token": server.auth_token(), "url": server.url });

        invoke_from(&window, page_url, "sign_in", args)
            .map(|_| ())
            .map_err(|error| error.to_string())
    }
}

#[test]
fn opened_sync_server_is_allowed_to_sign_in() {
    let server = TestServer::spawn();
    let app = TestApp::new();

    app.open_sign_in_window("https://sync.example.com:8443/").unwrap();
    app.sign_in_from("https://sync.example.com:8443/health/authorize.html", &server)
        .unwrap();

    let profile = app.state().web_service.user_profile().unwrap();
    assert_eq!(*profile.sync_config.url.as_ref(), server.url);
}

#[test]
fn other_sites_are_not_allowed_to_sign_in() {
    let server = TestServer::spawn();
    let app = TestApp::new();

    app.open_sign_in_window("https://sync.example.com/").unwrap();

    for url in [
        "https://example.com/",
        "https://sync.example.com.evil.com/",
        "https://sync.example.com:8443/",
        "http://sync.example.com/",
        "http://localhost:8000/",
        "https://backup.dataans.com/",
    ] {
        let error = app.sign_in_from(url, &server).unwrap_err();
        assert!(error.contains("not allowed"), "{url}: {error}");
    }

    assert!(app.state().web_service.user_profile().is_none());
}

#[test]
fn opened_sign_in_window_loads_new_sync_server() {
    let app = TestApp::new();

    app.open_sign_in_window("https://mistyped.example.com/").unwrap();
    app.open_sign_in_window("https://sync.example.com/").unwrap();

    let window = app._app.get_webview_window(CF_WINDOW_TITLE).unwrap();
    let expected: Url = "https://sync.example.com/health/authorize.html".parse().unwrap();
    assert_eq!(window.url().unwrap(), expected);
}

#[test]
fn unsupported_sync_server_url_is_rejected() {
    let app = TestApp::new();

    for url in [
        "sync.example.com:8443",
        "mailto:me@example.com",
        "ftp://sync.example.com/",
        // Tauri URL patterns do not support IPv6 addresses.
        "http://[::1]:8000/",
    ] {
        let error = app.open_sign_in_window(url).unwrap_err();
        assert!(matches!(error, CommandError::InvalidData(_)), "{url}: {error}");
    }

    assert!(app._app.get_webview_window(CF_WINDOW_TITLE).is_none());
}

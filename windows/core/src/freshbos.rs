//! Freshbos REST API client. Matches `Sources/Freshbos.swift`.

use crate::http::{HttpClient, Request};
use crate::json::{Json, obj};
use crate::math::started_at;
use crate::model::{Catalog, FbClient, FbProject, FbService, TimerDraft};
use crate::time::LocalClock;
use std::fmt;
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FbError {
    NotLoggedIn,
    Unauthorized,
    Http(u16, String),
    Decode(String),
    Message(String),
    SubmissionUncertain(String),
}

impl FbError {
    pub fn tidy(body: &str) -> String {
        if let Ok(json) = Json::parse(body) {
            for key in ["message", "error"] {
                if let Some(s) = json.get(key).as_str() {
                    return s.to_owned();
                }
            }
        }
        body.chars().take(200).collect()
    }
}

impl fmt::Display for FbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotLoggedIn => write!(f, "Connect to Freshbos in Settings."),
            Self::Unauthorized => write!(
                f,
                "Freshbos didn't accept the access token. Connect again in Settings."
            ),
            Self::Http(code, body) => write!(f, "Freshbos {code}: {}", Self::tidy(body)),
            Self::Decode(s) => write!(f, "Could not read Freshbos response: {s}"),
            Self::Message(s) => write!(f, "{s}"),
            Self::SubmissionUncertain(detail) => write!(
                f,
                "Freshbos may already have saved this entry. Check Freshbos before pushing again; your clock has been kept. {detail}"
            ),
        }
    }
}

impl std::error::Error for FbError {}

/// Strip whitespace and accidental surrounding double quotes from pasted values.
pub fn scrub(raw: &str) -> String {
    let s = raw.trim();
    let s = if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        &s[1..s.len() - 1]
    } else {
        s
    };
    s.trim().to_owned()
}

/// Canonical Freshbos origin ("https://books.example.com" or "http://localhost:5174").
/// Plain HTTP is allowed ONLY for `localhost`, so tokens never cross a network unencrypted.
pub fn server_url(raw: &str) -> Option<String> {
    let mut s = scrub(raw);
    if s.is_empty() {
        return None;
    }
    if !s.contains("://") {
        s = format!("https://{s}");
    }
    let (scheme_raw, rest) = s.split_once("://")?;
    let scheme = scheme_raw.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return None;
    }
    // Strip path, query, fragment.
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty()
        || authority
            .bytes()
            .any(|b| b.is_ascii_whitespace() || b < 0x21)
    {
        return None;
    }
    // Strip userinfo if present.
    let hostport = authority.rsplit_once('@').map_or(authority, |(_, hp)| hp);
    if hostport.is_empty() {
        return None;
    }
    let (host_raw, port) = if hostport.starts_with('[') {
        // IPv6 literal — reject for http (not "localhost"), allow for https if valid bracketed.
        let end = hostport.find(']')?;
        let host = &hostport[..=end];
        let after = &hostport[end + 1..];
        if after.is_empty() {
            (host, None)
        } else {
            let p = after.strip_prefix(':')?;
            let port_num: u16 = p.parse().ok()?;
            (host, Some(port_num))
        }
    } else if let Some((h, p)) = hostport.rsplit_once(':') {
        if h.contains(':') {
            return None;
        }
        let port_num: u16 = p.parse().ok()?;
        (h, Some(port_num))
    } else {
        (hostport, None)
    };
    let host = host_raw.to_ascii_lowercase();
    if host.is_empty() {
        return None;
    }
    if scheme == "http" && host != "localhost" {
        return None;
    }
    match port {
        Some(p) => Some(format!("{scheme}://{host}:{p}")),
        None => Some(format!("{scheme}://{host}")),
    }
}

/// Build the FreshBooks-shaped `{"time_entry": {...}}` JSON body for `POST /api/resources/timeEntries`.
pub fn build_time_entry_body(
    draft: &TimerDraft,
    duration_secs: i64,
    now: SystemTime,
    clock: &dyn LocalClock,
) -> Result<Json, FbError> {
    let (Some(client_id), Some(project_id)) = (draft.client_id, draft.project_id) else {
        return Err(FbError::Message("Pick a client and project.".into()));
    };
    if duration_secs < 1 {
        return Err(FbError::Message("Nothing to push.".into()));
    }
    let started =
        started_at(draft.entry_date, duration_secs as f64, now, clock).format_wall_clock();
    let mut entry = obj([
        ("is_logged", true.into()),
        ("duration", duration_secs.into()),
        ("started_at", started.into()),
        ("client_id", client_id.into()),
        ("project_id", project_id.into()),
        ("note", draft.note.clone().into()),
        ("billable", draft.billable.into()),
    ]);
    if let Some(sid) = draft.service_id {
        entry.set("service_id", sid.into());
    }
    Ok(obj([("time_entry", entry)]))
}

pub struct FreshbosClient {
    http: Arc<dyn HttpClient>,
}

impl FreshbosClient {
    pub fn new(http: Arc<dyn HttpClient>) -> Self {
        Self { http }
    }

    /// Validates the address and token against `/api/auth/session`.
    /// Returns `(canonical_origin, scrubbed_token, business_name)`.
    pub fn connect(
        &self,
        server: &str,
        raw_token: &str,
    ) -> Result<(String, String, String), FbError> {
        let Some(base) = server_url(server) else {
            return Err(FbError::Message(
                "Enter your Freshbos address, like https://books.example.com.".into(),
            ));
        };
        let token = scrub(raw_token);
        if !token.starts_with("fbos_") {
            return Err(FbError::Message(
                "Paste a personal access token from Freshbos. It starts with fbos_.".into(),
            ));
        }
        let session = self.get_json(&base, &token, "/api/auth/session")?;
        if session.get("authenticated").as_bool() != Some(true) {
            return Err(FbError::Message(
                "Freshbos didn't accept that token. Create a new one under Settings > AI Assistants & MCP > Personal Access Tokens.".into(),
            ));
        }
        let business = session
            .get("business")
            .get("name")
            .as_str()
            .unwrap_or("")
            .to_owned();
        Ok((base, token, business))
    }

    pub fn pull_catalog(
        &self,
        base: &str,
        token: &str,
        now: SystemTime,
    ) -> Result<Catalog, FbError> {
        let clients_raw = self.list(base, token, "clients")?;
        let clients: Vec<FbClient> = clients_raw
            .iter()
            .filter_map(|c| {
                let id = c.get("sourceId").as_i64()?;
                let vis_state = c.get("visibilityState").as_i64();
                Some(FbClient {
                    id,
                    organization: c.get("organization").as_str().map(str::to_owned),
                    fname: c.get("firstName").as_str().map(str::to_owned),
                    lname: c.get("lastName").as_str().map(str::to_owned),
                    vis_state,
                })
            })
            .filter(|c| c.vis_state != Some(1))
            .collect();

        let projects_raw = self.list(base, token, "projects")?;
        let projects: Vec<FbProject> = projects_raw
            .iter()
            .filter_map(|p| {
                let id = p.get("sourceId").as_i64()?;
                let title = p.get("title").as_str()?.to_owned();
                Some(FbProject {
                    id,
                    title,
                    client_id: p.get("clientSourceId").as_i64(),
                    complete: p.get("complete").as_bool(),
                    active: p.get("active").as_bool(),
                })
            })
            .filter(|p| p.complete != Some(true) && p.active != Some(false))
            .collect();

        let services_raw = self.list(base, token, "services")?;
        let services: Vec<FbService> = services_raw
            .iter()
            .filter_map(|s| {
                let id = s.get("sourceId").as_i64()?;
                let name = s.get("name").as_str()?.to_owned();
                Some(FbService {
                    id,
                    name,
                    vis_state: s.get("visibilityState").as_i64(),
                })
            })
            .filter(|s| s.vis_state != Some(1))
            .collect();

        Ok(Catalog {
            clients,
            projects,
            services,
            pulled_at: Some(now),
        })
    }

    /// Pushes a pre-rounded `draft` (whose `elapsed(now)` is the requested duration).
    /// Returns `(entry_id, saved_seconds)`.
    pub fn push(
        &self,
        base: &str,
        token: &str,
        draft: &TimerDraft,
        now: SystemTime,
        clock: &dyn LocalClock,
    ) -> Result<(i64, f64), FbError> {
        let duration = draft.elapsed(now).trunc() as i64;
        let body = build_time_entry_body(draft, duration, now, clock)?;
        let json = self.post_json(base, token, "/api/resources/timeEntries", &body)?;
        let saved = json.get("data");
        let id = saved.get("sourceId").as_i64();
        let seconds = saved.get("duration").as_i64();
        match (id, seconds) {
            (Some(id), Some(secs)) if secs >= 0 => Ok((id, secs as f64)),
            _ => Err(FbError::SubmissionUncertain(
                "Freshbos didn't confirm the saved time.".into(),
            )),
        }
    }

    fn list(&self, base: &str, token: &str, resource: &str) -> Result<Vec<Json>, FbError> {
        let json = self.get_json(base, token, &format!("/api/resources/{resource}"))?;
        match json.get("data") {
            Json::Array(rows) => Ok(rows.clone()),
            _ => Err(FbError::Decode(format!("{resource} list"))),
        }
    }

    fn get_json(&self, base: &str, token: &str, path: &str) -> Result<Json, FbError> {
        let req = Request::get(format!("{base}{path}"))
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json");
        let bytes = self.send(req)?;
        parse_json_object(&bytes)
    }

    fn post_json(&self, base: &str, token: &str, path: &str, body: &Json) -> Result<Json, FbError> {
        let req = Request::post_json(format!("{base}{path}"), body.to_compact().into_bytes())
            .header("Authorization", format!("Bearer {token}"))
            .header("Accept", "application/json");
        let bytes = self.send(req)?;
        if bytes.is_empty() {
            return Ok(Json::Object(Vec::new()));
        }
        Ok(parse_json_object(&bytes).unwrap_or_else(|_| Json::Object(Vec::new())))
    }

    fn send(&self, req: Request) -> Result<Vec<u8>, FbError> {
        let is_post = req.method == "POST";
        let resp = match self.http.send(&req) {
            Ok(resp) => resp,
            Err(err) => {
                if is_post {
                    return Err(FbError::SubmissionUncertain(err));
                }
                return Err(FbError::Message(err));
            }
        };
        if (200..300).contains(&resp.status) {
            return Ok(resp.body);
        }
        if resp.status == 401 {
            return Err(FbError::Unauthorized);
        }
        if is_post && (resp.status >= 500 || resp.status == 408) {
            return Err(FbError::SubmissionUncertain(format!(
                "Freshbos returned HTTP {}.",
                resp.status
            )));
        }
        let text = String::from_utf8_lossy(&resp.body).into_owned();
        Err(FbError::Http(resp.status, text))
    }
}

fn parse_json_object(bytes: &[u8]) -> Result<Json, FbError> {
    let val = Json::parse_bytes(bytes)
        .map_err(|_| FbError::Decode(String::from_utf8_lossy(bytes).chars().take(200).collect()))?;
    if val.members().is_some() {
        Ok(val)
    } else {
        Err(FbError::Decode("expected JSON object".into()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::Response;
    use crate::time::{CivilDate, FixedClock, parse_iso8601};
    use std::sync::Mutex;

    type Handler = Box<dyn Fn(&Request) -> Result<Response, String> + Send + Sync>;

    struct FakeHttp {
        handler: Handler,
        seen: Mutex<Vec<Request>>,
    }

    impl FakeHttp {
        fn new(
            f: impl Fn(&Request) -> Result<Response, String> + Send + Sync + 'static,
        ) -> Arc<Self> {
            Arc::new(Self {
                handler: Box::new(f),
                seen: Mutex::new(Vec::new()),
            })
        }
    }

    impl HttpClient for FakeHttp {
        fn send(&self, req: &Request) -> Result<Response, String> {
            self.seen.lock().unwrap().push(req.clone());
            (self.handler)(req)
        }
    }

    #[test]
    fn server_url_enforces_https_or_localhost() {
        for (typed, expected) in [
            ("books.example.com", "https://books.example.com"),
            (
                " \"https://Books.Example.com/invoices?x=1#y\" ",
                "https://books.example.com",
            ),
            (
                "https://user:pw@books.example.com:8443/a",
                "https://books.example.com:8443",
            ),
            ("http://localhost:5174/settings", "http://localhost:5174"),
        ] {
            assert_eq!(server_url(typed).as_deref(), Some(expected), "{typed}");
        }
        for bad in [
            "",
            "http://books.example.com",
            "http://127.0.0.1:5173",
            "ftp://books.example.com",
            "https://",
        ] {
            assert_eq!(server_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn tidy_extracts_message_or_error() {
        assert_eq!(FbError::tidy(r#"{"message":"boom"}"#), "boom");
        assert_eq!(
            FbError::tidy(r#"{"ok":false,"error":"read-only"}"#),
            "read-only"
        );
        assert_eq!(FbError::tidy("plain text"), "plain text");
    }

    #[test]
    fn time_entry_body_matches_freshbooks_shape_and_wall_clock() {
        let est = FixedClock {
            offset_secs: -5 * 3600,
        };
        let now = parse_iso8601("2026-12-18T19:30:00Z").unwrap(); // 14:30 EST
        let mut draft = TimerDraft::new(now, &est);
        draft.entry_date = CivilDate::new(2026, 12, 18).unwrap();
        draft.client_id = Some(42);
        draft.project_id = Some(99);
        draft.service_id = Some(7);
        draft.note = "Homepage hero".into();
        draft.billable = true;

        let body = build_time_entry_body(&draft, 1800, now, &est).unwrap();
        let entry = body.get("time_entry");
        assert_eq!(entry.get("is_logged").as_bool(), Some(true));
        assert_eq!(entry.get("duration").as_i64(), Some(1800));
        assert_eq!(
            entry.get("started_at").as_str(),
            Some("2026-12-18T14:00:00")
        );
        assert_eq!(entry.get("client_id").as_i64(), Some(42));
        assert_eq!(entry.get("project_id").as_i64(), Some(99));
        assert_eq!(entry.get("service_id").as_i64(), Some(7));
        assert_eq!(entry.get("note").as_str(), Some("Homepage hero"));
        assert_eq!(entry.get("billable").as_bool(), Some(true));

        // Optional service_id omitted when None.
        draft.service_id = None;
        let body_no_service = build_time_entry_body(&draft, 900, now, &est).unwrap();
        assert!(
            body_no_service
                .get("time_entry")
                .get("service_id")
                .is_null()
        );
    }

    #[test]
    fn push_handles_success_uncertain_and_unauthorized() {
        let est = FixedClock {
            offset_secs: -5 * 3600,
        };
        let now = parse_iso8601("2026-12-18T19:30:00Z").unwrap();
        let mut draft = TimerDraft::new(now, &est);
        draft.client_id = Some(1);
        draft.project_id = Some(2);
        draft.accumulated = 900.0;

        let http = FakeHttp::new(|_| {
            Ok(Response {
                status: 201,
                body: br#"{"data":{"sourceId":55,"duration":900}}"#.to_vec(),
            })
        });
        let fb = FreshbosClient::new(http.clone());
        assert_eq!(
            fb.push("http://localhost:5174", "fbos_test", &draft, now, &est)
                .unwrap(),
            (55, 900.0)
        );
        let sent = http.seen.lock().unwrap();
        assert_eq!(
            sent[0].url,
            "http://localhost:5174/api/resources/timeEntries"
        );

        let http500 = FakeHttp::new(|_| {
            Ok(Response {
                status: 502,
                body: b"bad gateway".to_vec(),
            })
        });
        let err = FreshbosClient::new(http500)
            .push("http://localhost:5174", "fbos_test", &draft, now, &est)
            .unwrap_err();
        assert!(matches!(err, FbError::SubmissionUncertain(_)));

        let http401 = FakeHttp::new(|_| {
            Ok(Response {
                status: 401,
                body: b"unauthorized".to_vec(),
            })
        });
        let err = FreshbosClient::new(http401)
            .push("http://localhost:5174", "fbos_test", &draft, now, &est)
            .unwrap_err();
        assert_eq!(err, FbError::Unauthorized);
    }
}

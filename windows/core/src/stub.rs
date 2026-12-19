//! Made-up data fixtures for `MEANTIME_STUB` previews on macOS and Windows.

use crate::engine::AppEngine;
use crate::model::{Catalog, FbClient, FbProject, FbService, IdlePrompt, PushRecord, TimerDraft};
use crate::secrets::{AuthData, Secrets};
use crate::time::{LocalClock, try_add_secs};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StubScenario {
    Typical,
    Idle,
    Empty,
    Disconnected,
}

impl StubScenario {
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "typical" | "1" | "true" => Some(Self::Typical),
            "idle" => Some(Self::Idle),
            "empty" => Some(Self::Empty),
            "disconnected" => Some(Self::Disconnected),
            _ => None,
        }
    }

    pub fn build_engine(self, now: SystemTime, clock: &dyn LocalClock) -> AppEngine {
        let catalog = stub_catalog(now);
        if self == Self::Disconnected {
            let secrets = Secrets::in_memory(AuthData::default());
            return AppEngine::from_parts(
                None,
                secrets,
                None,
                None,
                Catalog::default(),
                now,
                clock,
            );
        }
        let secrets = Secrets::in_memory(AuthData {
            server: Some("https://books.example.com".into()),
            token: Some("fbos_preview_stub_token".into()),
            business_name: Some("Northwind Studio".into()),
            catalog_ready: true,
        });
        let mut engine = AppEngine::from_parts(None, secrets, None, None, catalog, now, clock);
        if self == Self::Empty {
            return engine;
        }
        let today = clock.local_date(now);
        // Timer 1: running Website refresh (1:12:54)
        let mut t1 = TimerDraft::new(now, clock);
        t1.client_id = Some(1);
        t1.project_id = Some(101);
        t1.service_id = Some(10);
        t1.note = "Homepage hero and navigation".into();
        t1.billable = true;
        t1.accumulated = 4374.0; // 1:12:54
        t1.running_since = Some(now);

        // Timer 2: paused Spring campaign (0:45:00)
        let mut t2 = TimerDraft::new(now, clock);
        t2.client_id = Some(2);
        t2.project_id = Some(201);
        t2.service_id = Some(11);
        t2.note = "Social posts, week 2".into();
        t2.billable = true;
        t2.accumulated = 2700.0;

        // Timer 3: paused Menu redesign (1:31:00)
        let mut t3 = TimerDraft::new(now, clock);
        t3.client_id = Some(3);
        t3.project_id = Some(301);
        t3.service_id = Some(11);
        t3.note = "Seasonal menu layout\nConfirm print margins with bakery".into();
        t3.billable = true;
        t3.accumulated = 5460.0;

        engine.current_id = t1.id.clone();
        engine.timers = vec![t1, t2, t3];
        engine.push_log = vec![PushRecord {
            at: try_add_secs(now, -3600.0).unwrap_or(now),
            seconds: 5400.0, // 1:30 pushed today
            client_id: Some(1),
            project_id: Some(101),
            entry_id: Some(401),
            requested: Some(5400.0),
            service_id: Some(10),
            note: Some("Initial layout pass".into()),
            billable: Some(true),
            entry_date: Some(today),
            error: None,
        }];
        engine.last_pushed = Some({
            let mut d = TimerDraft::new(now, clock);
            d.client_id = Some(1);
            d.project_id = Some(101);
            d.service_id = Some(10);
            d.note = "Initial layout pass".into();
            d.billable = true;
            d.accumulated = 5400.0;
            d
        });
        if self == Self::Idle {
            engine.idle_prompt = Some(IdlePrompt {
                elapsed_before_idle: 3954.0,
                idle_minutes: 7,
            });
        }
        engine.sync_edit_from_live();
        engine
    }
}

pub fn stub_catalog(now: SystemTime) -> Catalog {
    Catalog {
        clients: vec![
            FbClient {
                id: 1,
                organization: Some("Northwind Studio".into()),
                fname: None,
                lname: None,
                vis_state: Some(0),
            },
            FbClient {
                id: 2,
                organization: Some("Juniper & Co.".into()),
                fname: None,
                lname: None,
                vis_state: Some(0),
            },
            FbClient {
                id: 3,
                organization: Some("Harbor Bakery".into()),
                fname: None,
                lname: None,
                vis_state: Some(0),
            },
        ],
        projects: vec![
            FbProject {
                id: 101,
                title: "Website refresh".into(),
                client_id: Some(1),
                complete: Some(false),
                active: Some(true),
            },
            FbProject {
                id: 102,
                title: "Brand guidelines".into(),
                client_id: Some(1),
                complete: Some(false),
                active: Some(true),
            },
            FbProject {
                id: 201,
                title: "Spring campaign".into(),
                client_id: Some(2),
                complete: Some(false),
                active: Some(true),
            },
            FbProject {
                id: 301,
                title: "Menu redesign".into(),
                client_id: Some(3),
                complete: Some(false),
                active: Some(true),
            },
        ],
        services: vec![
            FbService {
                id: 10,
                name: "Development".into(),
                vis_state: Some(0),
            },
            FbService {
                id: 11,
                name: "Design".into(),
                vis_state: Some(0),
            },
            FbService {
                id: 12,
                name: "Consulting".into(),
                vis_state: Some(0),
            },
        ],
        pulled_at: Some(now),
    }
}

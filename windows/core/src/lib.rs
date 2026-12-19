//! Meantime for Windows core: timer models, rounding, idle rollback, Freshbos client, secrets,
//! persistence, and stub fixtures.

pub mod engine;
pub mod freshbos;
pub mod http;
pub mod json;
pub mod math;
pub mod model;
pub mod secrets;
pub mod storage;
pub mod stub;
pub mod time;

pub use engine::AppEngine;
pub use freshbos::{FbError, FreshbosClient};
pub use http::{HttpClient, Request, Response, UreqClient};
pub use model::{
    Catalog, ColorMode, FbClient, FbProject, FbService, IdlePrompt, KeyCombo, PersistedState,
    ProjectCompletion, PushRecord, RoundDirection, ShortcutAction, TimerDraft,
};
pub use secrets::Secrets;
pub use storage::{RunningGuard, data_dir};
pub use stub::StubScenario;
pub use time::{CivilDate, FixedClock, LocalClock, SystemClock};

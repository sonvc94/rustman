//! Rustman core: request model, `{{variable}}` resolution, HTTP execution,
//! Postman v2.1 / cURL import-export and local JSON storage.
//!
//! This crate has no UI dependencies so that other front-ends (for example
//! a load-test runner) can reuse the same request model and engine.

pub mod curl;
pub mod dynamic;
pub mod http;
pub mod load;
pub mod model;
pub mod postman;
pub mod storage;
pub mod test_server;
pub mod urlparams;
pub mod vars;

pub use http::{
    EngineOptions, HttpEngine, HttpError, PreparedRequest, RequestSettings, Response, prepare,
};
pub use model::*;
pub use vars::VarContext;

//! End-to-end tests of the web application, including the security controls. One module for each subject.

#[path = "../common/mod.rs"]
mod common;

mod auth;
mod flows;
mod security;
mod theme;

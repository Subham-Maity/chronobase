//! Core domain logic, persistence, backup/restore engine, and scheduler for ChronoBase.
//!
//! This crate is completely UI-free so it can be shared between the native Slint
//! desktop application, the headless scheduler daemon, and the CLI.

pub mod alerts;
pub mod backup;
pub mod bridge;
pub mod connection;
pub mod constant;
pub mod drill;
pub mod error;
pub mod offsite;
pub mod ops;
pub mod platform;
pub mod retention;
pub mod schedule;
pub mod secret;
pub mod security;
pub mod slug;
pub mod store;
pub mod system;
pub mod tools;
pub mod updater;
pub mod web;

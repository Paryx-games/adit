//! Adit's server manager. The background service owns the servers, the interface only talks to it.

#[macro_use]
mod devlog;
pub mod api;
pub mod autostart;
pub mod client;
pub mod config;
pub mod events;
pub mod paths;
pub mod protocol;
pub mod service;
pub mod update;
pub mod util;

mod assets;
mod awake;
mod backups;
mod bedrock;
mod content;
mod core;
mod curseforge;
mod detect;
mod diagnose;
mod discover;
mod download;
mod files;
mod icons;
mod inspect;
mod java;
mod job;
mod logs;
mod manage;
mod motd;
mod nbt;
mod net;
mod parse;
mod players;
mod playit;
mod props;
mod providers;
mod rcon;
mod recovery;
mod runtime;
mod schedule;
mod skins;
mod srv;
mod sync;
mod worlds;

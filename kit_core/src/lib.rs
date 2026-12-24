//! Automations of the KIT: what a row says ([`row`]), the time ([`time`]) and what to do about it now ([`engine`]).
//! And what to tell the user's server, if there is one ([`report`]).
#![cfg_attr(not(test), no_std)]

pub mod engine;
pub mod report;
pub mod row;
pub mod time;

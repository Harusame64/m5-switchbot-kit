//! Hardware-independent parts of the heater (the second app on the base). `no_std`, no allocation, no `unsafe`.
//! AWS (the main Lambda) decides. This is only the body to send, reading the reply, and how to carry out an order.
//! The body and reply formats follow an earlier Arduino version and its server.
#![cfg_attr(not(test), no_std)]

pub mod follow;
pub mod hand;
pub mod idle;
pub mod json;
pub mod wire;

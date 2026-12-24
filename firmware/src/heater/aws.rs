//! What the heater and AWS (the main Lambda) say to each other. The connection itself is sbl_base::cloud.
use std::fmt::Write as _;

use anyhow::Context as _;
use heater_core::wire::{parse_status, write_reading, Meter, PlugNow, Status};
use sbl_base::cloud;
use sbl_core::Mac;

pub fn send_reading(
    meter: Mac,
    m: Option<&Meter>,
    p: Option<&PlugNow>,
    seq: u32,
    uptime_s: u32,
) -> anyhow::Result<Status> {
    let mut body = String::with_capacity(320);
    write_reading(&mut body, meter, m, p, seq, uptime_s)?;
    cloud::post(cloud::url()?, &body, parse_status)
}

/// Switches home mode (POST /override)
pub fn set_home(home: bool) -> anyhow::Result<Status> {
    let url = cloud::url()?.strip_suffix("/reading").context("the address does not end with /reading")?;
    let mut to = String::with_capacity(url.len() + 9);
    write!(to, "{url}/override")?;
    cloud::post(&to, if home { r#"{"value":true}"# } else { r#"{"value":false}"# }, parse_status)
}

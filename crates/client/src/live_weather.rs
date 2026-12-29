//! Opt-in Real-World Local Time & Live Weather Sync (`Settings -> Environment`).
//!
//! Privacy & safety guarantees:
//! - Disabled by default (`live_sync = false`, `live_weather_consent = false`).
//! - ZERO network requests are EVER made unless the user explicitly consents via the
//!   in-game permission dialog AND chooses either a manual City/ZIP or approximate IP geo.
//! - Local-clock-only mode reads the offline system clock (`GetLocalTime`) with zero network calls.
//! - All HTTPS fetches (Open-Meteo geocoding & forecast + optional opt-in coarse IP geo) run on
//!   a detached background thread with a 4 s timeout and 15-minute cache so frames never hitch.
//! - Offline / timeout / malformed responses fall back gracefully to local clock only.

use crate::args::Args;
use crate::room::{self, Room};
use crate::session::Session;
use crate::settings::{Environment, Settings};
use bevy::prelude::*;
use shared::climate::{Choice, Weather, map_wmo_weather};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

/// Cache live weather responses for 15 minutes.
pub const CACHE_SECS: u64 = 900;
/// Network timeout (milliseconds) for background HTTPS fetches.
#[cfg(windows)]
const TIMEOUT_MS: i32 = 4000;

/// Strict consent gate: returns `true` ONLY when live sync is enabled, explicit user
/// consent was granted, AND the user supplied a city query / coordinates OR explicitly
/// opted in to approximate IP geolocation.
pub fn may_fetch_network(env: &Environment) -> bool {
    env.live_sync
        && env.live_weather_consent
        && (env.live_ip_geo
            || !env.live_city_query.trim().is_empty()
            || (env.live_lat.is_some() && env.live_lon.is_some()))
}

#[derive(Clone, Debug, Default, PartialEq)]
pub enum LiveStatus {
    #[default]
    Off,
    LocalClockOnly,
    Fetching,
    Synced {
        label: String,
        weather: Weather,
        temp_c: f32,
        lat: f32,
        lon: f32,
    },
    OfflineFallback {
        reason: String,
    },
}

struct FetchResult {
    label: String,
    weather: Weather,
    temp_c: f32,
    lat: f32,
    lon: f32,
}

#[derive(Resource, Default)]
pub struct LiveWeather {
    pub status: LiveStatus,
    pub local_hour: f32,
    pub day_of_year: u16,
    pub geo: Option<(f32, u16)>,
    rx: Option<std::sync::Mutex<Receiver<Result<FetchResult, String>>>>,
    last_fetch: Option<Instant>,
    last_key: String,
    last_clock_sync: Option<Instant>,
    last_applied_hour: Option<f32>,
    last_applied_weather: Option<Weather>,
    force_refresh: bool,
}

impl LiveWeather {
    pub fn request_refresh(&mut self) {
        self.force_refresh = true;
    }

    /// Geographic `(lat_deg, day_of_year)` for authentic solar elevation in `sky.rs`.
    pub fn active_geo(&self, settings: &Settings) -> Option<(f32, u16)> {
        settings.environment.live_sync.then_some(self.geo).flatten()
    }

    /// Human-readable status readout shown in `Settings -> Environment`.
    pub fn readout(&self) -> String {
        let h = self.local_hour.rem_euclid(24.0);
        let hh = h.floor() as u32;
        let mm = (h.fract() * 60.0).floor() as u32;
        match &self.status {
            LiveStatus::Off => "Off".into(),
            LiveStatus::LocalClockOnly => format!("Offline Local Clock  {hh:02}:{mm:02}"),
            LiveStatus::Fetching => format!("Syncing weather...  {hh:02}:{mm:02}"),
            LiveStatus::Synced { label, weather, temp_c, .. } => {
                let place = if label.is_empty() { "Local" } else { label.as_str() };
                format!("Synced: {place} | {} {temp_c:.0} C | {hh:02}:{mm:02}", weather.label())
            }
            LiveStatus::OfflineFallback { reason } => {
                format!("Local Clock {hh:02}:{mm:02} ({reason})")
            }
        }
    }
}

/// Read the device's offline local clock as `(hour_0_to_24, day_of_year_1_to_366)`.
pub fn local_clock() -> (f32, u16) {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Foundation::SYSTEMTIME;
        use windows_sys::Win32::System::SystemInformation::GetLocalTime;
        let mut st = SYSTEMTIME {
            wYear: 0,
            wMonth: 0,
            wDayOfWeek: 0,
            wDay: 0,
            wHour: 0,
            wMinute: 0,
            wSecond: 0,
            wMilliseconds: 0,
        };
        // SAFETY: `st` is a valid stack-allocated `SYSTEMTIME` written by Windows.
        unsafe { GetLocalTime(&mut st) };
        let hour = st.wHour as f32 + st.wMinute as f32 / 60.0 + st.wSecond as f32 / 3600.0;
        let leap = (st.wYear.is_multiple_of(4) && !st.wYear.is_multiple_of(100)) || st.wYear.is_multiple_of(400);
        let days = [31u16, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        let m = (st.wMonth as usize).clamp(1, 12);
        let doy: u16 = days[..m - 1].iter().sum::<u16>() + st.wDay.max(1);
        (hour.rem_euclid(24.0), doy.clamp(1, 366))
    }
    #[cfg(not(windows))]
    {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let tod = (secs % 86_400) as f32 / 3600.0;
        let doy = (((secs / 86_400) % 365) + 1) as u16;
        (tod, doy)
    }
}

/// Parse an Open-Meteo current forecast JSON payload into `(Weather, temp_c)`.
pub fn parse_open_meteo_current(body: &str) -> Result<(Weather, f32), String> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|_| "invalid weather json".to_string())?;
    let current = val.get("current").ok_or_else(|| "missing current weather".to_string())?;
    let code = current
        .get("weather_code")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "missing weather_code".to_string())?;
    let temp = current
        .get("temperature_2m")
        .and_then(|v| v.as_f64())
        .unwrap_or(18.0) as f32;
    Ok((map_wmo_weather(code as u16), temp))
}

/// Parse an Open-Meteo geocoding JSON response into `(lat, lon, display_label)`.
pub fn parse_geocoding(body: &str) -> Result<(f32, f32, String), String> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|_| "invalid city json".to_string())?;
    let first = val
        .get("results")
        .and_then(|v| v.as_array())
        .and_then(|a| a.first())
        .ok_or_else(|| "city not found".to_string())?;
    let lat = first.get("latitude").and_then(|v| v.as_f64()).ok_or_else(|| "missing lat".to_string())? as f32;
    let lon = first.get("longitude").and_then(|v| v.as_f64()).ok_or_else(|| "missing lon".to_string())? as f32;
    let name = first.get("name").and_then(|v| v.as_str()).unwrap_or("City");
    let cc = first.get("country_code").and_then(|v| v.as_str()).unwrap_or("");
    let label = if cc.is_empty() { name.to_string() } else { format!("{name}, {cc}") };
    Ok((lat, lon, label))
}

/// Parse coarse IP geolocation JSON (`get.geojs.io/v1/ip/geo.json`).
pub fn parse_ip_geo(body: &str) -> Result<(f32, f32, String), String> {
    let val: serde_json::Value = serde_json::from_str(body).map_err(|_| "invalid ip json".to_string())?;
    let lat = val
        .get("latitude")
        .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()))
        .ok_or_else(|| "missing ip lat".to_string())? as f32;
    let lon = val
        .get("longitude")
        .and_then(|v| v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()))
        .ok_or_else(|| "missing ip lon".to_string())? as f32;
    let city = val.get("city").and_then(|v| v.as_str()).unwrap_or("Local");
    let cc = val.get("country_code").and_then(|v| v.as_str()).unwrap_or("");
    let label = if cc.is_empty() { city.to_string() } else { format!("{city}, {cc}") };
    Ok((lat, lon, label))
}

fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

#[cfg(windows)]
fn https_get(host: &str, path_and_query: &str) -> Result<String, String> {
    use windows_sys::Win32::Networking::WinHttp::*;
    let to_wide = |s: &str| -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() };
    let agent = to_wide("SkylineParkour/0.9");
    let host_w = to_wide(host);
    let verb_w = to_wide("GET");
    let path_w = to_wide(path_and_query);

    // SAFETY: Standard WinHTTP handle lifecycle with explicit timeout and guaranteed close.
    unsafe {
        let session = WinHttpOpen(agent.as_ptr(), WINHTTP_ACCESS_TYPE_DEFAULT_PROXY, std::ptr::null(), std::ptr::null(), 0);
        if session.is_null() {
            return Err("offline".into());
        }
        WinHttpSetTimeouts(session, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS);
        let conn = WinHttpConnect(session, host_w.as_ptr(), 443, 0);
        if conn.is_null() {
            WinHttpCloseHandle(session);
            return Err("offline".into());
        }
        let req = WinHttpOpenRequest(conn, verb_w.as_ptr(), path_w.as_ptr(), std::ptr::null(), std::ptr::null(), std::ptr::null(), WINHTTP_FLAG_SECURE);
        if req.is_null() {
            WinHttpCloseHandle(conn);
            WinHttpCloseHandle(session);
            return Err("offline".into());
        }
        let ok = WinHttpSendRequest(req, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) != 0
            && WinHttpReceiveResponse(req, std::ptr::null_mut()) != 0;
        let mut bytes = Vec::new();
        if ok {
            loop {
                let mut avail: u32 = 0;
                if WinHttpQueryDataAvailable(req, &mut avail) == 0 || avail == 0 {
                    break;
                }
                let mut chunk = vec![0u8; avail.min(16_384) as usize];
                let mut read: u32 = 0;
                if WinHttpReadData(req, chunk.as_mut_ptr().cast(), chunk.len() as u32, &mut read) == 0 || read == 0 {
                    break;
                }
                bytes.extend_from_slice(&chunk[..read as usize]);
                if bytes.len() > 262_144 {
                    break;
                }
            }
        }
        WinHttpCloseHandle(req);
        WinHttpCloseHandle(conn);
        WinHttpCloseHandle(session);
        if !ok || bytes.is_empty() {
            return Err("offline".into());
        }
        String::from_utf8(bytes).map_err(|_| "bad encoding".into())
    }
}

#[cfg(not(windows))]
fn https_get(_host: &str, _path_and_query: &str) -> Result<String, String> {
    Err("offline".into())
}

fn fetch_live(city_query: String, allow_ip_geo: bool, cached_coords: Option<(f32, f32, String)>) -> Result<FetchResult, String> {
    let (lat, lon, label) = if !city_query.trim().is_empty() {
        let q = url_encode(city_query.trim());
        let body = https_get("geocoding-api.open-meteo.com", &format!("/v1/search?name={q}&count=1&format=json"))?;
        parse_geocoding(&body)?
    } else if let Some(c) = cached_coords {
        c
    } else if allow_ip_geo {
        let body = https_get("get.geojs.io", "/v1/ip/geo.json")?;
        parse_ip_geo(&body)?
    } else {
        return Err("no location".into());
    };
    let weather_body = https_get(
        "api.open-meteo.com",
        &format!("/v1/forecast?latitude={lat:.4}&longitude={lon:.4}&current=weather_code,temperature_2m&timezone=auto"),
    )?;
    let (weather, temp_c) = parse_open_meteo_current(&weather_body)?;
    Ok(FetchResult { label, weather, temp_c, lat, lon })
}

/// Non-blocking live clock & weather sync system.
pub fn tick(
    mut live: ResMut<LiveWeather>,
    mut settings: ResMut<Settings>,
    mut room: ResMut<Room>,
    mut session: ResMut<Session>,
    args: Res<Args>,
) {
    // Automated runs, screenshots, benchmarks, and tests never hit external networks or override sky.
    if args.automated() || cfg!(test) {
        return;
    }

    let env = &settings.environment;
    if !env.live_sync {
        live.status = LiveStatus::Off;
        live.geo = None;
        live.rx = None;
        live.last_applied_hour = None;
        live.last_applied_weather = None;
        return;
    }

    let now = Instant::now();
    // 1. Poll any completed background fetch non-blockingly.
    let recv = live.rx.as_ref().and_then(|m| m.lock().ok().map(|r| r.try_recv()));
    if let Some(got) = recv {
        match got {
            Ok(Ok(res)) => {
                live.rx = None;
                live.geo = Some((res.lat, live.day_of_year));
                settings.environment.live_lat = Some(res.lat);
                settings.environment.live_lon = Some(res.lon);
                settings.environment.live_label = res.label.clone();
                crate::menu::save(&settings, &args);
                live.status = LiveStatus::Synced {
                    label: res.label,
                    weather: res.weather,
                    temp_c: res.temp_c,
                    lat: res.lat,
                    lon: res.lon,
                };
                room::choose(&mut room, &mut session, Choice { hour: live.local_hour, cycle: None, weather: res.weather });
                live.last_applied_hour = Some(live.local_hour);
                live.last_applied_weather = Some(res.weather);
            }
            Ok(Err(reason)) => {
                live.rx = None;
                live.status = LiveStatus::OfflineFallback { reason };
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                live.rx = None;
                live.status = LiveStatus::OfflineFallback { reason: "offline".into() };
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    // 2. Refresh local system clock every 5 seconds (100% offline).
    if live.last_clock_sync.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(5)) {
        live.last_clock_sync = Some(now);
        let (hour, doy) = local_clock();
        live.local_hour = hour;
        live.day_of_year = doy;
        if let Some((lat, _)) = live.geo {
            live.geo = Some((lat, doy));
        } else if let Some(lat) = settings.environment.live_lat {
            live.geo = Some((lat, doy));
        }
        let room_drifted = ((room.hour - hour + 12.0).rem_euclid(24.0) - 12.0).abs() > 0.08;
        let weather_drifted = matches!(&live.status, LiveStatus::Synced { weather, .. } if *weather != room.climate.now.weather);
        let hour_moved = live.last_applied_hour.is_none_or(|h| (h - hour).abs() > 0.02);
        if hour_moved || room_drifted || weather_drifted {
            let weather = match &live.status {
                LiveStatus::Synced { weather, .. } => *weather,
                _ => room.climate.now.weather,
            };
            room::choose(&mut room, &mut session, Choice { hour, cycle: None, weather });
            live.last_applied_hour = Some(hour);
            live.last_applied_weather = Some(weather);
        }
    }

    // 3. Enforce strict consent gate before launching ANY background HTTPS request.
    if !may_fetch_network(&settings.environment) {
        live.rx = None;
        if !matches!(live.status, LiveStatus::LocalClockOnly) {
            live.status = LiveStatus::LocalClockOnly;
        }
        return;
    }

    let key = format!("{}|{}|{:?}|{:?}", settings.environment.live_city_query.trim(), settings.environment.live_ip_geo, settings.environment.live_lat, settings.environment.live_lon);
    let cache_expired = live.last_fetch.is_none_or(|t| now.duration_since(t) >= Duration::from_secs(CACHE_SECS));
    let key_changed = live.last_key != key;
    if live.rx.is_none() && (live.force_refresh || cache_expired || key_changed) {
        live.force_refresh = false;
        live.last_fetch = Some(now);
        live.last_key = key;
        live.status = LiveStatus::Fetching;
        let query = settings.environment.live_city_query.clone();
        let allow_ip = settings.environment.live_ip_geo;
        let cached = match (settings.environment.live_lat, settings.environment.live_lon) {
            (Some(lat), Some(lon)) => Some((lat, lon, settings.environment.live_label.clone())),
            _ => None,
        };
        let (tx, rx) = channel();
        live.rx = Some(std::sync::Mutex::new(rx));
        std::thread::spawn(move || {
            let _ = tx.send(fetch_live(query, allow_ip, cached));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consent_gate_blocks_all_network_calls_without_explicit_permission() {
        let mut env = Environment::default();
        assert!(!may_fetch_network(&env));
        env.live_sync = true;
        env.live_ip_geo = true;
        env.live_city_query = "Seattle".into();
        env.live_lat = Some(47.6);
        env.live_lon = Some(-122.3);
        // Without explicit consent, ZERO network calls may ever happen!
        assert!(!may_fetch_network(&env));

        // Consent with neither city nor IP geo -> still false!
        env.live_weather_consent = true;
        env.live_ip_geo = false;
        env.live_city_query.clear();
        env.live_lat = None;
        env.live_lon = None;
        assert!(!may_fetch_network(&env));

        // Consent + manual city -> allowed!
        env.live_city_query = "Tokyo".into();
        assert!(may_fetch_network(&env));

        // Consent + explicit IP geo opt-in -> allowed!
        env.live_city_query.clear();
        env.live_ip_geo = true;
        assert!(may_fetch_network(&env));
    }

    #[test]
    fn parses_open_meteo_and_handles_malformed_json_gracefully() {
        let ok = r#"{"current":{"temperature_2m":14.5,"weather_code":63}}"#;
        let (w, t) = parse_open_meteo_current(ok).unwrap();
        assert_eq!(w, Weather::Rain);
        assert!((t - 14.5).abs() < 0.01);

        let geo = r#"{"results":[{"name":"Seattle","country_code":"US","latitude":47.6062,"longitude":-122.3321}]}"#;
        let (lat, lon, label) = parse_geocoding(geo).unwrap();
        assert!((lat - 47.6062).abs() < 0.01 && (lon + 122.3321).abs() < 0.01);
        assert_eq!(label, "Seattle, US");

        let ip = r#"{"city":"Vancouver","country_code":"CA","latitude":"49.2827","longitude":"-123.1207"}"#;
        let (ilat, ilon, ilabel) = parse_ip_geo(ip).unwrap();
        assert!((ilat - 49.2827).abs() < 0.01 && (ilon + 123.1207).abs() < 0.01);
        assert_eq!(ilabel, "Vancouver, CA");

        assert!(parse_open_meteo_current("not json").is_err());
        assert!(parse_geocoding(r#"{"results":[]}"#).is_err());
        assert!(parse_ip_geo("{}").is_err());
    }
}

//! V9 Milestone 2 verification tests for WMO weather code mapping and geographic sun elevation.

use shared::climate::{Weather, map_wmo_weather, sun_at_geo};

#[test]
fn wmo_weather_codes_map_accurately_to_skyline_states() {
    for c in [0, 1] {
        assert_eq!(map_wmo_weather(c), Weather::Clear, "code {c}");
    }
    for c in [2, 3, 45, 48] {
        assert_eq!(map_wmo_weather(c), Weather::Overcast, "code {c}");
    }
    for c in [51, 53, 55, 56, 57, 61, 63, 65, 66, 67, 80, 81, 82] {
        assert_eq!(map_wmo_weather(c), Weather::Rain, "code {c}");
    }
    for c in [71, 73, 75, 77, 85, 86] {
        assert_eq!(map_wmo_weather(c), Weather::Snow, "code {c}");
    }
    for c in [95, 96, 99] {
        assert_eq!(map_wmo_weather(c), Weather::Storm, "code {c}");
    }
    assert_eq!(map_wmo_weather(999), Weather::Clear);
}

#[test]
fn sun_at_geo_is_continuous_finite_and_tracks_latitude_and_season() {
    for lat in [-60.0f32, 0.0, 47.6, 89.0] {
        for doy in [1u16, 172, 265, 355] {
            let mut prev = sun_at_geo(0.0, lat, doy).0;
            for step in 1..=240 {
                let h = step as f32 * 0.1;
                let (alt, az) = sun_at_geo(h, lat, doy);
                assert!(alt.is_finite() && az.is_finite(), "NaN at lat={lat} doy={doy} h={h}");
                assert!((alt - prev).abs() < 0.08, "jump at lat={lat} doy={doy} h={h}");
                prev = alt;
            }
        }
    }
    // Mid-latitude summer noon is much higher than winter noon, and midnight is below horizon.
    let summer_noon = sun_at_geo(12.0, 47.6, 172).0.to_degrees();
    let winter_noon = sun_at_geo(12.0, 47.6, 355).0.to_degrees();
    let midnight = sun_at_geo(0.0, 47.6, 172).0.to_degrees();
    assert!(summer_noon > winter_noon + 35.0, "summer={summer_noon}° winter={winter_noon}°");
    assert!(midnight < 0.0, "midnight={midnight}°");
}

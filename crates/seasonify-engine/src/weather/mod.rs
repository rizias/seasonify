mod http;
mod parsers;
mod worker;
use http::{WeatherFetchResult, fetch_live_weather_once};
#[cfg(test)]
use http::{build_open_meteo_forecast_path, build_openweather_request_path};
pub use parsers::*;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
pub use worker::BackgroundWeatherWorker;

use seasonify_core::{
    LiveWeatherState, LiveWeatherStatus, LocaleCatalog, WeatherConfig, WeatherProviderKind,
    WeatherStyle,
};

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedWeather {
    pub temperature_c: i32,
    pub wind_kmh: u16,
    pub weather_code: u16,
    pub condition_label: String,
    pub mapped_style: WeatherStyle,
}

#[derive(Debug, Clone, Copy)]
pub struct CountryDefault {
    pub code: &'static str,
    pub default_city: &'static str,
    pub lat: f64,
    pub lon: f64,
}

pub const COUNTRY_DEFAULTS: &[CountryDefault] = &[
    CountryDefault {
        code: "RU",
        default_city: "Moscow",
        lat: 55.7558,
        lon: 37.6173,
    },
    CountryDefault {
        code: "US",
        default_city: "New York",
        lat: 40.7128,
        lon: -74.0060,
    },
    CountryDefault {
        code: "GB",
        default_city: "London",
        lat: 51.5074,
        lon: -0.1278,
    },
    CountryDefault {
        code: "DE",
        default_city: "Berlin",
        lat: 52.5200,
        lon: 13.4050,
    },
    CountryDefault {
        code: "FR",
        default_city: "Paris",
        lat: 48.8566,
        lon: 2.3522,
    },
    CountryDefault {
        code: "CA",
        default_city: "Toronto",
        lat: 43.6532,
        lon: -79.3832,
    },
    CountryDefault {
        code: "KZ",
        default_city: "Almaty",
        lat: 43.2389,
        lon: 76.8897,
    },
    CountryDefault {
        code: "BY",
        default_city: "Minsk",
        lat: 53.9006,
        lon: 27.5590,
    },
    CountryDefault {
        code: "UA",
        default_city: "Kyiv",
        lat: 50.4501,
        lon: 30.5234,
    },
    CountryDefault {
        code: "PL",
        default_city: "Warsaw",
        lat: 52.2297,
        lon: 21.0122,
    },
    CountryDefault {
        code: "NL",
        default_city: "Amsterdam",
        lat: 52.3676,
        lon: 4.9041,
    },
    CountryDefault {
        code: "SE",
        default_city: "Stockholm",
        lat: 59.3293,
        lon: 18.0686,
    },
    CountryDefault {
        code: "FI",
        default_city: "Helsinki",
        lat: 60.1699,
        lon: 24.9384,
    },
    CountryDefault {
        code: "NO",
        default_city: "Oslo",
        lat: 59.9139,
        lon: 10.7522,
    },
    CountryDefault {
        code: "JP",
        default_city: "Tokyo",
        lat: 35.6762,
        lon: 139.6503,
    },
    CountryDefault {
        code: "KR",
        default_city: "Seoul",
        lat: 37.5665,
        lon: 126.9780,
    },
    CountryDefault {
        code: "CN",
        default_city: "Beijing",
        lat: 39.9042,
        lon: 116.4074,
    },
    CountryDefault {
        code: "TR",
        default_city: "Istanbul",
        lat: 41.0082,
        lon: 28.9784,
    },
    CountryDefault {
        code: "AM",
        default_city: "Yerevan",
        lat: 40.1792,
        lon: 44.4991,
    },
    CountryDefault {
        code: "GE",
        default_city: "Tbilisi",
        lat: 41.7151,
        lon: 44.8271,
    },
    CountryDefault {
        code: "RS",
        default_city: "Belgrade",
        lat: 44.7866,
        lon: 20.4489,
    },
    CountryDefault {
        code: "ES",
        default_city: "Madrid",
        lat: 40.4168,
        lon: -3.7038,
    },
    CountryDefault {
        code: "IT",
        default_city: "Rome",
        lat: 41.9028,
        lon: 12.4964,
    },
    CountryDefault {
        code: "AU",
        default_city: "Sydney",
        lat: -33.8688,
        lon: 151.2093,
    },
    CountryDefault {
        code: "BR",
        default_city: "Sao Paulo",
        lat: -23.5505,
        lon: -46.6333,
    },
];

pub fn lookup_country_default_opt(country_code: &str) -> Option<CountryDefault> {
    let up = country_code.trim().to_ascii_uppercase();
    COUNTRY_DEFAULTS.iter().copied().find(|c| c.code == up)
}

pub fn lookup_country_default(country_code: &str) -> CountryDefault {
    lookup_country_default_opt(country_code).unwrap_or(COUNTRY_DEFAULTS[0])
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn detect_windows_locale_and_country() -> (String, String) {
    use windows::Win32::Globalization::{
        GEO_ISO2, GEOCLASS_NATION, GetGeoInfoW, GetUserDefaultLocaleName, GetUserGeoID,
    };

    let mut loc_buf = [0u16; 85];
    // SAFETY: `loc_buf` is an 85-`u16` (`LOCALE_NAME_MAX_LENGTH`) stack slice written by `GetUserDefaultLocaleName`.
    let loc_len = unsafe { GetUserDefaultLocaleName(&mut loc_buf) };
    let locale = if loc_len > 1 {
        let take = ((loc_len as usize) - 1).min(loc_buf.len());
        String::from_utf16_lossy(&loc_buf[..take])
    } else {
        "en-US".to_string()
    };

    let mut country = String::new();
    // SAFETY: `GetUserGeoID(GEOCLASS_NATION)` is a pure thread-safe Win32 query with no pointer inputs.
    let geo_id = unsafe { GetUserGeoID(GEOCLASS_NATION) };
    if geo_id != -1 {
        let mut iso_buf = [0u16; 16];
        // SAFETY: `iso_buf` is a writable 16-`u16` stack slice for the 2-letter `GEO_ISO2` country code.
        let iso_len = unsafe { GetGeoInfoW(geo_id, GEO_ISO2, Some(&mut iso_buf), 0) };
        if iso_len > 1 {
            let take = ((iso_len as usize) - 1).min(iso_buf.len());
            let s = String::from_utf16_lossy(&iso_buf[..take]);
            let trimmed = s.trim().to_ascii_uppercase();
            if trimmed.len() == 2 && trimmed.bytes().all(|b| b.is_ascii_alphabetic()) {
                country = trimmed;
            }
        }
    }

    if country.is_empty() {
        country = extract_country_from_locale(&locale).unwrap_or_else(|| "US".to_string());
    }

    (locale, country)
}

#[cfg(not(windows))]
pub fn detect_windows_locale_and_country() -> (String, String) {
    ("en-US".to_string(), "US".to_string())
}

#[cfg(test)]
mod tests;

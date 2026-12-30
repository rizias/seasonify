use super::*;

pub fn extract_country_from_locale(locale: &str) -> Option<String> {
    locale.split(['-', '_']).skip(1).find_map(|part| {
        if part.len() == 2 && part.bytes().all(|b| b.is_ascii_alphabetic()) {
            Some(part.to_ascii_uppercase())
        } else {
            None
        }
    })
}

pub fn map_wmo_to_style(temp_c: f64, wind_kmh: f64, wmo_code: u16) -> WeatherStyle {
    if wind_kmh >= 30.0 || matches!(wmo_code, 75 | 86 | 95 | 96 | 99) {
        WeatherStyle::Blizzard
    } else if temp_c >= 1.5
        || matches!(
            wmo_code,
            51 | 53 | 55 | 56 | 57 | 61 | 63 | 65 | 66 | 67 | 80 | 81 | 82
        )
    {
        WeatherStyle::Thaw
    } else {
        WeatherStyle::Calm
    }
}

pub fn wmo_condition_label<'a>(wmo_code: u16, lang: &str, locales: &'a LocaleCatalog) -> &'a str {
    match wmo_code {
        0 => locales.ui_string(lang, "weather.cond.clear"),
        1..=3 => locales.ui_string(lang, "weather.cond.cloudy"),
        45 | 48 => locales.ui_string(lang, "weather.cond.fog"),
        51..=67 | 80..=82 => locales.ui_string(lang, "weather.cond.rain"),
        71 | 73 | 77 | 85 => locales.ui_string(lang, "weather.cond.snow"),
        75 | 86 => locales.ui_string(lang, "weather.cond.blizzard"),
        95..=99 => locales.ui_string(lang, "weather.cond.storm"),
        _ => locales.ui_string(lang, "weather.cond.winter"),
    }
}

pub fn parse_open_meteo_response(
    json: &str,
    lang: &str,
    locales: &LocaleCatalog,
) -> Result<ParsedWeather, String> {
    let invalid = || {
        locales
            .ui_string(lang, "weather.err.invalidResponse")
            .to_owned()
    };
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| invalid())?;
    let cur = v.get("current").ok_or_else(invalid)?;
    let temp = cur
        .get("temperature_2m")
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(invalid)?;
    let wind = cur
        .get("wind_speed_10m")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0);
    let code = cur
        .get("weather_code")
        .and_then(|x| {
            x.as_u64().or_else(|| {
                x.as_f64()
                    .filter(|f| f.is_finite() && *f >= 0.0)
                    .map(|f| f.round() as u64)
            })
        })
        .unwrap_or(0)
        .min(u64::from(u16::MAX)) as u16;
    if !temp.is_finite() || !wind.is_finite() {
        return Err(invalid());
    }
    let mapped_style = map_wmo_to_style(temp, wind, code);
    Ok(ParsedWeather {
        temperature_c: temp.round() as i32,
        wind_kmh: wind.round().clamp(0.0, 400.0) as u16,
        weather_code: code,
        condition_label: wmo_condition_label(code, lang, locales).to_string(),
        mapped_style,
    })
}

pub fn parse_openweather_response(
    json: &str,
    lang: &str,
    locales: &LocaleCatalog,
) -> Result<ParsedWeather, String> {
    let invalid = || {
        locales
            .ui_string(lang, "weather.err.invalidResponse")
            .to_owned()
    };
    let v: serde_json::Value = serde_json::from_str(json).map_err(|_| invalid())?;
    let temp = v
        .get("main")
        .and_then(|m| m.get("temp"))
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(invalid)?;
    let wind_ms = v
        .get("wind")
        .and_then(|w| w.get("speed"))
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0)
        .max(0.0);
    let wind_kmh = wind_ms * 3.6;
    let first_weather = v
        .get("weather")
        .and_then(|w| w.as_array())
        .and_then(|arr| arr.first());
    let owm_id = first_weather
        .and_then(|item| item.get("id"))
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(800)
        .min(u64::from(u16::MAX)) as u16;
    let desc: String = first_weather
        .and_then(|item| item.get("description"))
        .and_then(|s| s.as_str())
        .unwrap_or("")
        .trim()
        .chars()
        .take(96)
        .collect();

    if !temp.is_finite() || !wind_kmh.is_finite() {
        return Err(invalid());
    }

    let mapped_style = if wind_kmh >= 30.0 || matches!(owm_id, 602 | 622 | 200..=232 | 771 | 781) {
        WeatherStyle::Blizzard
    } else if temp >= 1.5 || matches!(owm_id, 300..=321 | 500..=531) {
        WeatherStyle::Thaw
    } else {
        WeatherStyle::Calm
    };

    let label = if desc.is_empty() {
        fallback_style_label(mapped_style, lang, locales).to_string()
    } else {
        desc
    };

    Ok(ParsedWeather {
        temperature_c: temp.round() as i32,
        wind_kmh: wind_kmh.round().clamp(0.0, 400.0) as u16,
        weather_code: owm_id,
        condition_label: label,
        mapped_style,
    })
}

pub(super) fn fallback_style_label<'a>(
    style: WeatherStyle,
    lang: &str,
    locales: &'a LocaleCatalog,
) -> &'a str {
    match style {
        WeatherStyle::Blizzard => locales.ui_string(lang, "weather.style.blizzard"),
        WeatherStyle::Thaw => locales.ui_string(lang, "weather.style.thaw"),
        WeatherStyle::Calm => locales.ui_string(lang, "weather.style.calm"),
    }
}

pub(super) fn parse_open_meteo_geocode(json: &str) -> Option<(f64, f64, String, String)> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let first = v.get("results")?.as_array()?.first()?;
    let lat = first.get("latitude")?.as_f64()?;
    let lon = first.get("longitude")?.as_f64()?;
    if !lat.is_finite() || !lon.is_finite() {
        return None;
    }
    let name = first
        .get("name")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    let cc = first
        .get("country_code")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_ascii_uppercase();
    Some((lat, lon, name, cc))
}

pub(super) fn url_encode_component(s: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

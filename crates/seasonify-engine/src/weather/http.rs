use super::*;

#[cfg(windows)]
struct WinHttpHandle(*mut core::ffi::c_void);

#[cfg(windows)]
#[allow(unsafe_code)]
impl Drop for WinHttpHandle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an owned non-null `HINTERNET` handle closed once on drop.
            unsafe {
                let _ = windows::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
            }
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum HttpFetchError {
    NetworkFailed,
    Timeout,
    ResponseTooLarge,
}

fn format_http_error(err: HttpFetchError, lang: &str, locales: &LocaleCatalog) -> String {
    match err {
        HttpFetchError::NetworkFailed => locales.ui_string(lang, "weather.err.networkFailed"),
        HttpFetchError::Timeout => locales.ui_string(lang, "weather.err.networkTimeout"),
        HttpFetchError::ResponseTooLarge => locales.ui_string(lang, "weather.err.responseTooLarge"),
    }
    .to_owned()
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn read_winhttp_body(req_raw: *mut core::ffi::c_void) -> Result<Vec<u8>, HttpFetchError> {
    use windows::Win32::Networking::WinHttp::{WinHttpQueryDataAvailable, WinHttpReadData};

    const MAX_BODY_BYTES: usize = 64 * 1024;
    let mut body = Vec::with_capacity(2048);
    loop {
        let mut avail: u32 = 0;
        // SAFETY: `req_raw` is an open WinHTTP request after `WinHttpReceiveResponse` and `avail` is a valid `u32` out-pointer.
        unsafe {
            WinHttpQueryDataAvailable(req_raw, &raw mut avail)
                .map_err(|_| HttpFetchError::NetworkFailed)?;
        }
        if avail == 0 {
            break;
        }
        let rem = MAX_BODY_BYTES.saturating_sub(body.len());
        if rem == 0 {
            return Err(HttpFetchError::ResponseTooLarge);
        }
        let to_read = (avail as usize).min(rem);
        let start = body.len();
        body.resize(start + to_read, 0);
        let mut read_now: u32 = 0;
        // SAFETY: `body[start..]` has at least `to_read` writable bytes allocated above, and `read_now` is a valid `u32` out-pointer.
        let read_ok = unsafe {
            WinHttpReadData(
                req_raw,
                body[start..].as_mut_ptr().cast(),
                to_read as u32,
                &raw mut read_now,
            )
            .is_ok()
        };
        if !read_ok {
            return Err(HttpFetchError::NetworkFailed);
        }
        body.truncate(start + read_now as usize);
        if read_now == 0 {
            break;
        }
    }
    Ok(body)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn https_get_json(host: &str, path: &str) -> Result<(u16, String), HttpFetchError> {
    use windows::Win32::Networking::WinHttp::{
        WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER,
        WINHTTP_QUERY_STATUS_CODE, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
        WinHttpQueryHeaders, WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };
    use windows::core::{HSTRING, PCWSTR};

    let ua = HSTRING::from(concat!("Seasonify/", env!("CARGO_PKG_VERSION")));
    // SAFETY: `ua` is a null-terminated `HSTRING` alive across `WinHttpOpen`.
    let session_raw = unsafe {
        WinHttpOpen(
            PCWSTR(ua.as_ptr()),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        )
    };
    if session_raw.is_null() {
        return Err(HttpFetchError::NetworkFailed);
    }
    let _session = WinHttpHandle(session_raw);
    // SAFETY: `session_raw` is a valid open WinHTTP session handle.
    let _ = unsafe { WinHttpSetTimeouts(session_raw, 4_000, 4_000, 6_000, 6_000) };

    let host_w = HSTRING::from(host);
    // SAFETY: `session_raw` is open and `host_w` is a null-terminated UTF-16 host name.
    let conn_raw = unsafe { WinHttpConnect(session_raw, PCWSTR(host_w.as_ptr()), 443, 0) };
    if conn_raw.is_null() {
        return Err(HttpFetchError::NetworkFailed);
    }
    let _conn = WinHttpHandle(conn_raw);

    let verb_w = HSTRING::from("GET");
    let path_w = HSTRING::from(path);
    // SAFETY: `conn_raw` is open and `verb_w`/`path_w` are null-terminated UTF-16 `HSTRING`s.
    let req_raw = unsafe {
        WinHttpOpenRequest(
            conn_raw,
            PCWSTR(verb_w.as_ptr()),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        )
    };
    if req_raw.is_null() {
        return Err(HttpFetchError::NetworkFailed);
    }
    let _req = WinHttpHandle(req_raw);

    let mut status_code: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    // SAFETY: `req_raw` is a live synchronous TLS request; `status_code` is a stack `u32` matching `status_len`.
    unsafe {
        WinHttpSendRequest(req_raw, None, None, 0, 0, 0)
            .map_err(|_| HttpFetchError::NetworkFailed)?;
        WinHttpReceiveResponse(req_raw, std::ptr::null_mut())
            .map_err(|_| HttpFetchError::Timeout)?;
        WinHttpQueryHeaders(
            req_raw,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status_code).cast()),
            &raw mut status_len,
            std::ptr::null_mut(),
        )
        .map_err(|_| HttpFetchError::NetworkFailed)?;
    }

    let body = read_winhttp_body(req_raw)?;
    Ok((
        status_code as u16,
        String::from_utf8_lossy(&body).into_owned(),
    ))
}

#[cfg(not(windows))]
fn https_get_json(_host: &str, _path: &str) -> Result<(u16, String), HttpFetchError> {
    Err(HttpFetchError::NetworkFailed)
}

pub(super) fn build_openweather_request_path(
    city_query: &str,
    effective_cc: &str,
    pinned_coords: Option<(f64, f64)>,
    lang: &str,
    api_key: &str,
) -> String {
    let lang_q = url_encode_component(lang.split_once('-').map_or(lang, |(primary, _)| primary));
    let key_q = url_encode_component(api_key);
    if let Some((lat, lon)) = pinned_coords {
        format!(
            "/data/2.5/weather?lat={lat:.5}&lon={lon:.5}&units=metric&lang={lang_q}&appid={key_q}"
        )
    } else {
        let q = url_encode_component(&format!("{city_query},{effective_cc}"));
        format!("/data/2.5/weather?q={q}&units=metric&lang={lang_q}&appid={key_q}")
    }
}

pub(super) fn build_open_meteo_forecast_path(lat: f64, lon: f64) -> String {
    format!(
        "/v1/forecast?latitude={lat:.5}&longitude={lon:.5}&current=temperature_2m,weather_code,wind_speed_10m&wind_speed_unit=kmh"
    )
}

type WeatherFetchError = (LiveWeatherState, String, bool);
pub(super) type WeatherFetchResult = Result<(String, String, ParsedWeather), WeatherFetchError>;

struct ResolvedGeoCoords {
    lat: f64,
    lon: f64,
    city: String,
    country_code: String,
}

struct ResolvedWeatherQuery {
    effective_cc: String,
    known_country: Option<CountryDefault>,
    pinned_coords: Option<(f64, f64)>,
    city_query: String,
}

fn resolve_weather_query_target(
    cfg: &WeatherConfig,
    detected_country: &str,
) -> ResolvedWeatherQuery {
    let raw_country = if cfg.auto_detect_region || cfg.country_code.trim().is_empty() {
        detected_country
    } else {
        cfg.country_code.as_str()
    };
    let clean_cc: String = raw_country
        .trim()
        .chars()
        .filter(char::is_ascii_alphabetic)
        .take(2)
        .collect::<String>()
        .to_ascii_uppercase();
    let effective_cc = if clean_cc.len() == 2 {
        clean_cc
    } else {
        "US".to_string()
    };
    let known_country = lookup_country_default_opt(&effective_cc);
    let pinned_coords = if cfg.auto_detect_region {
        None
    } else {
        cfg.pinned_coords_deg()
    };
    let default_city =
        || known_country.map_or_else(|| effective_cc.clone(), |c| c.default_city.to_string());
    let city_query = if cfg.auto_detect_region {
        default_city()
    } else if !cfg.city.trim().is_empty() {
        cfg.city.trim().to_string()
    } else if let Some((lat, lon)) = pinned_coords {
        format!("{lat:.3}°, {lon:.3}°")
    } else {
        default_city()
    };
    ResolvedWeatherQuery {
        effective_cc,
        known_country,
        pinned_coords,
        city_query,
    }
}

fn fetch_openweather_once(
    cfg: &WeatherConfig,
    target: &ResolvedWeatherQuery,
    lang: &str,
    locales: &LocaleCatalog,
) -> WeatherFetchResult {
    let api_key = cfg.openweather_api_key.trim();
    if api_key.is_empty() {
        let msg = locales.ui_string(lang, "weather.err.missingKey").to_owned();
        return Err((LiveWeatherState::MissingKey, msg, true));
    }
    let path = build_openweather_request_path(
        &target.city_query,
        &target.effective_cc,
        target.pinned_coords,
        lang,
        api_key,
    );
    let (code, body) = https_get_json("api.openweathermap.org", &path).map_err(|e| {
        (
            LiveWeatherState::BackoffCache,
            format_http_error(e, lang, locales),
            false,
        )
    })?;
    match code {
        200 => {
            let parsed = parse_openweather_response(&body, lang, locales)
                .map_err(|e| (LiveWeatherState::BackoffCache, e, false))?;
            Ok((
                target.effective_cc.clone(),
                target.city_query.clone(),
                parsed,
            ))
        }
        401 => Err((
            LiveWeatherState::BackoffCache,
            locales.ui_string(lang, "weather.err.invalidKey").to_owned(),
            true,
        )),
        404 => Err((
            LiveWeatherState::BackoffCache,
            locales.ui_format(lang, "weather.err.cityNotFound", &[&target.city_query]),
            true,
        )),
        429 => Err((
            LiveWeatherState::BackoffCache,
            locales
                .ui_string(lang, "weather.err.owmRateLimit")
                .to_owned(),
            false,
        )),
        _ => Err((
            LiveWeatherState::BackoffCache,
            locales.ui_format(lang, "weather.err.httpStatus", &[&code.to_string()]),
            false,
        )),
    }
}

fn resolve_open_meteo_coords(
    target: &ResolvedWeatherQuery,
    lang: &str,
    locales: &LocaleCatalog,
) -> Result<ResolvedGeoCoords, WeatherFetchError> {
    if let Some((plat, plon)) = target.pinned_coords {
        return Ok(ResolvedGeoCoords {
            lat: plat,
            lon: plon,
            city: target.city_query.clone(),
            country_code: target.effective_cc.clone(),
        });
    }
    if let Some(def) = target.known_country
        && target.city_query.eq_ignore_ascii_case(def.default_city)
    {
        return Ok(ResolvedGeoCoords {
            lat: def.lat,
            lon: def.lon,
            city: def.default_city.to_string(),
            country_code: def.code.to_string(),
        });
    }
    let name_q = url_encode_component(&target.city_query);
    let geo_lang = url_encode_component(lang.split_once('-').map_or(lang, |(primary, _)| primary));
    let cc = &target.effective_cc;
    let geo_path = format!(
        "/v1/search?name={name_q}&count=1&language={geo_lang}&format=json&countryCode={cc}"
    );
    let (gcode, geo_body) =
        https_get_json("geocoding-api.open-meteo.com", &geo_path).map_err(|e| {
            (
                LiveWeatherState::BackoffCache,
                format_http_error(e, lang, locales),
                false,
            )
        })?;
    if gcode != 200 {
        return Err((
            LiveWeatherState::BackoffCache,
            locales.ui_format(lang, "weather.err.httpStatus", &[&gcode.to_string()]),
            false,
        ));
    }
    let Some((glat, glon, gname, gcc)) = parse_open_meteo_geocode(&geo_body) else {
        let msg = locales.ui_format(
            lang,
            "weather.err.cityCountryNotFound",
            &[&target.city_query, cc],
        );
        return Err((LiveWeatherState::BackoffCache, msg, true));
    };
    let city = if gname.is_empty() {
        target.city_query.clone()
    } else {
        gname
    };
    let country_code = if gcc.is_empty() {
        target.effective_cc.clone()
    } else {
        gcc
    };
    Ok(ResolvedGeoCoords {
        lat: glat,
        lon: glon,
        city,
        country_code,
    })
}

fn fetch_open_meteo_once(
    target: &ResolvedWeatherQuery,
    lang: &str,
    locales: &LocaleCatalog,
) -> WeatherFetchResult {
    let coords = resolve_open_meteo_coords(target, lang, locales)?;
    let path = build_open_meteo_forecast_path(coords.lat, coords.lon);
    let (code, body) = https_get_json("api.open-meteo.com", &path).map_err(|e| {
        (
            LiveWeatherState::BackoffCache,
            format_http_error(e, lang, locales),
            false,
        )
    })?;
    if code == 429 {
        return Err((
            LiveWeatherState::BackoffCache,
            locales
                .ui_string(lang, "weather.err.openMeteoRateLimit")
                .to_owned(),
            false,
        ));
    }
    if code != 200 {
        return Err((
            LiveWeatherState::BackoffCache,
            locales.ui_format(lang, "weather.err.httpStatus", &[&code.to_string()]),
            false,
        ));
    }
    let parsed = parse_open_meteo_response(&body, lang, locales)
        .map_err(|e| (LiveWeatherState::BackoffCache, e, false))?;
    Ok((coords.country_code, coords.city, parsed))
}

pub(super) fn fetch_live_weather_once(
    cfg: &WeatherConfig,
    detected_country: &str,
    lang: &str,
    locales: &LocaleCatalog,
) -> WeatherFetchResult {
    let target = resolve_weather_query_target(cfg, detected_country);
    match cfg.provider {
        WeatherProviderKind::OpenWeatherMap => fetch_openweather_once(cfg, &target, lang, locales),
        WeatherProviderKind::OpenMeteo => fetch_open_meteo_once(&target, lang, locales),
    }
}

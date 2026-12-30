use super::*;

#[test]
fn parses_open_meteo_and_maps_calm_thaw_blizzard_cleanly() {
    let locales = LocaleCatalog::builtin();
    let blizzard_json =
        r#"{"current":{"temperature_2m":-8.4,"wind_speed_10m":38.2,"weather_code":75}}"#;
    let b = parse_open_meteo_response(blizzard_json, "ru", &locales).unwrap();
    assert_eq!(b.mapped_style, WeatherStyle::Blizzard);
    assert_eq!(b.temperature_c, -8);
    assert_eq!(b.wind_kmh, 38);

    let thaw_json = r#"{"current":{"temperature_2m":3.1,"wind_speed_10m":9.0,"weather_code":61}}"#;
    let t = parse_open_meteo_response(thaw_json, "en", &locales).unwrap();
    assert_eq!(t.mapped_style, WeatherStyle::Thaw);
    assert_eq!(t.temperature_c, 3);

    let calm_json =
        r#"{"current":{"temperature_2m":-4.0,"wind_speed_10m":11.5,"weather_code":71}}"#;
    let c = parse_open_meteo_response(calm_json, "ru", &locales).unwrap();
    assert_eq!(c.mapped_style, WeatherStyle::Calm);

    let fallback = parse_open_meteo_response(calm_json, "de", &locales).unwrap();
    assert_eq!(fallback.condition_label, "Snowfall");

    assert!(parse_open_meteo_response("{broken", "en", &locales).is_err());
    assert!(parse_open_meteo_response("{}", "en", &locales).is_err());
    let ru_err = parse_open_meteo_response("{broken", "ru", &locales).unwrap_err();
    assert_eq!(ru_err, "Сервис погоды вернул некорректный ответ.");
}

#[test]
fn parses_openweather_response_and_rejects_missing_key_without_network() {
    let locales = LocaleCatalog::builtin();
    let owm_json = r#"{"main":{"temp":-12.3},"wind":{"speed":10.5},"weather":[{"id":602,"description":"heavy snow"}]}"#;
    let parsed = parse_openweather_response(owm_json, "en", &locales).unwrap();
    assert_eq!(parsed.mapped_style, WeatherStyle::Blizzard);
    assert_eq!(parsed.temperature_c, -12);
    assert_eq!(parsed.wind_kmh, 38);

    let cfg = WeatherConfig {
        enabled: true,
        provider: WeatherProviderKind::OpenWeatherMap,
        auto_detect_region: true,
        country_code: "RU".into(),
        city: "Moscow".into(),
        openweather_api_key: String::new(),
        ..Default::default()
    };
    let err = fetch_live_weather_once(&cfg, "RU", "ru", &locales).unwrap_err();
    assert_eq!(err.0, LiveWeatherState::MissingKey);
    assert!(err.1.contains("OpenWeatherMap"));
}

#[test]
fn direct_coord_routing_uses_pinned_lat_lon_for_both_providers_and_rejects_out_of_bounds() {
    let valid = WeatherConfig {
        enabled: true,
        provider: WeatherProviderKind::OpenMeteo,
        auto_detect_region: false,
        country_code: "RU".into(),
        city: "Казань".into(),
        latitude_micro: Some(55_788_740),
        longitude_micro: Some(49_122_140),
        openweather_api_key: "secret".into(),
    };
    let Some((lat, lon)) = valid.pinned_coords_deg() else {
        panic!("valid microdegrees must decode to degrees");
    };
    assert!((lat - 55.78874).abs() < 1e-6);
    assert!((lon - 49.12214).abs() < 1e-6);

    let om_path = build_open_meteo_forecast_path(lat, lon);
    assert!(om_path.contains("latitude=55.78874"));
    assert!(om_path.contains("longitude=49.12214"));

    let owm_pinned = build_openweather_request_path("Казань", "RU", Some((lat, lon)), "ru", "k1");
    assert!(owm_pinned.contains("lat=55.78874&lon=49.12214"));
    assert!(!owm_pinned.contains("?q="));

    let owm_fallback = build_openweather_request_path("Kazan", "RU", None, "en", "k1");
    assert!(owm_fallback.contains("?q=Kazan%2CRU"));
    let german = build_openweather_request_path("Berlin", "DE", None, "de-at", "k1");
    assert!(german.contains("&lang=de&"));

    let oob = WeatherConfig {
        latitude_micro: Some(95_000_000),
        longitude_micro: Some(49_122_140),
        ..valid.clone()
    };
    assert!(oob.pinned_coords_deg().is_none());

    let half = WeatherConfig {
        latitude_micro: Some(55_788_740),
        longitude_micro: None,
        ..valid
    };
    assert!(half.pinned_coords_deg().is_none());
}

#[test]
fn extracts_country_from_locale_and_falls_back_cleanly() {
    assert_eq!(extract_country_from_locale("ru-RU").as_deref(), Some("RU"));
    assert_eq!(extract_country_from_locale("en-US").as_deref(), Some("US"));
    assert_eq!(
        extract_country_from_locale("sr-Cyrl-RS").as_deref(),
        Some("RS")
    );
    assert_eq!(lookup_country_default("RU").default_city, "Moscow");
    assert_eq!(lookup_country_default("DE").default_city, "Berlin");
    assert_eq!(lookup_country_default("ZZ").code, "RU");
}

use super::*;

struct WeatherShared {
    config: WeatherConfig,
    lang: String,
    config_gen: u64,
    shutdown: bool,
    status: LiveWeatherStatus,
}

struct WorkerLoopVars {
    last_gen: u64,
    backoff_sec: u64,
    deterministic_err: bool,
}

fn compute_worker_wait(g: &WeatherShared, vars: &WorkerLoopVars) -> Duration {
    if !g.config.enabled || g.status.state == LiveWeatherState::MissingKey || vars.deterministic_err
    {
        Duration::from_secs(3600)
    } else if g.status.state == LiveWeatherState::BackoffCache {
        Duration::from_secs(vars.backoff_sec)
    } else {
        Duration::from_secs(15 * 60)
    }
}

fn wait_for_next_weather_cycle(
    lock: &Mutex<WeatherShared>,
    cv: &Condvar,
    vars: &mut WorkerLoopVars,
) -> Option<(WeatherConfig, String, u64)> {
    let mut g = lock.lock().ok()?;
    let deadline = Instant::now() + compute_worker_wait(&g, vars);
    while !g.shutdown && g.config_gen == vars.last_gen {
        let rem = deadline.saturating_duration_since(Instant::now());
        if rem.is_zero() {
            break;
        }
        let (guard, timeout) = cv.wait_timeout(g, rem).ok()?;
        g = guard;
        if timeout.timed_out() && g.config.enabled && !vars.deterministic_err {
            break;
        }
    }
    if g.shutdown {
        return None;
    }
    if g.config_gen != vars.last_gen {
        vars.deterministic_err = false;
        vars.backoff_sec = 60;
    }
    vars.last_gen = g.config_gen;
    Some((g.config.clone(), g.lang.clone(), g.config_gen))
}

fn apply_fetched_weather_result(
    g: &mut WeatherShared,
    provider: WeatherProviderKind,
    cur_gen: u64,
    now_unix: u64,
    res: WeatherFetchResult,
    vars: &mut WorkerLoopVars,
) {
    if g.config_gen != cur_gen || !g.config.enabled {
        return;
    }
    match res {
        Ok((cc, city, parsed)) => {
            vars.backoff_sec = 60;
            g.status = LiveWeatherStatus {
                state: LiveWeatherState::LiveActive,
                provider,
                resolved_country: cc,
                resolved_city: city,
                temperature_c: Some(parsed.temperature_c),
                wind_kmh: Some(parsed.wind_kmh),
                weather_code: Some(parsed.weather_code),
                condition_label: parsed.condition_label,
                mapped_style: Some(parsed.mapped_style),
                error_message: None,
                updated_unix_sec: Some(now_unix),
            };
        }
        Err((err_state, msg, is_config_err)) => {
            vars.deterministic_err = is_config_err;
            vars.backoff_sec = (vars.backoff_sec * 2).min(600);
            g.status.state = err_state;
            g.status.provider = provider;
            g.status.error_message = Some(msg);
            if err_state == LiveWeatherState::MissingKey || is_config_err {
                g.status.mapped_style = None;
                g.status.temperature_c = None;
                g.status.wind_kmh = None;
                g.status.condition_label.clear();
            }
        }
    }
}

fn run_weather_worker_loop(
    bg: &(Mutex<WeatherShared>, Condvar),
    detected_country: &str,
    locales: &LocaleCatalog,
) {
    let (lock, cv) = bg;
    let mut vars = WorkerLoopVars {
        last_gen: 0,
        backoff_sec: 60,
        deterministic_err: false,
    };

    while let Some((cfg, lang, cur_gen)) = wait_for_next_weather_cycle(lock, cv, &mut vars) {
        if !cfg.enabled {
            if let Ok(mut g) = lock.lock() {
                g.status.state = LiveWeatherState::ManualOnly;
                g.status.error_message = None;
                g.status.mapped_style = None;
            }
            vars.backoff_sec = 60;
            continue;
        }

        if cfg.provider == WeatherProviderKind::OpenWeatherMap
            && cfg.openweather_api_key.trim().is_empty()
        {
            if let Ok(mut g) = lock.lock() {
                g.status.state = LiveWeatherState::MissingKey;
                g.status.provider = cfg.provider;
                g.status.mapped_style = None;
                g.status.error_message = Some(
                    locales
                        .ui_string(&lang, "weather.err.missingKey")
                        .to_owned(),
                );
            }
            continue;
        }

        if let Ok(mut g) = lock.lock() {
            g.status.state = LiveWeatherState::Fetching;
            g.status.provider = cfg.provider;
            g.status.error_message = None;
        }

        let res = fetch_live_weather_once(&cfg, detected_country, &lang, locales);
        let now_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());

        if let Ok(mut g) = lock.lock() {
            apply_fetched_weather_result(&mut g, cfg.provider, cur_gen, now_unix, res, &mut vars);
        }
    }
}

pub struct BackgroundWeatherWorker {
    shared: Arc<(Mutex<WeatherShared>, Condvar)>,
    thread: Option<JoinHandle<()>>,
}

impl BackgroundWeatherWorker {
    pub fn start(
        initial_cfg: WeatherConfig,
        initial_lang: &str,
        detected_country: String,
        locales: LocaleCatalog,
    ) -> Self {
        let initial_status = LiveWeatherStatus {
            state: if initial_cfg.enabled {
                LiveWeatherState::DetectingRegion
            } else {
                LiveWeatherState::ManualOnly
            },
            provider: initial_cfg.provider,
            resolved_country: detected_country.clone(),
            resolved_city: lookup_country_default(&detected_country)
                .default_city
                .to_string(),
            ..Default::default()
        };
        let shared = Arc::new((
            Mutex::new(WeatherShared {
                config: initial_cfg,
                lang: initial_lang.to_owned(),
                config_gen: 1,
                shutdown: false,
                status: initial_status,
            }),
            Condvar::new(),
        ));
        let bg = Arc::clone(&shared);
        let handle = thread::Builder::new()
            .name("seasonify-weather".into())
            .spawn(move || run_weather_worker_loop(&bg, &detected_country, &locales))
            .ok();

        Self {
            shared,
            thread: handle,
        }
    }

    pub fn update_config(&self, cfg: &WeatherConfig, lang: &str) {
        let (lock, cv) = &*self.shared;
        if let Ok(mut g) = lock.lock()
            && (g.config != *cfg || g.lang != lang)
        {
            let location_or_provider_changed = g.config.provider != cfg.provider
                || g.config.auto_detect_region != cfg.auto_detect_region
                || g.config.country_code != cfg.country_code
                || g.config.city != cfg.city
                || g.config.latitude_micro != cfg.latitude_micro
                || g.config.longitude_micro != cfg.longitude_micro
                || g.config.openweather_api_key != cfg.openweather_api_key;
            if location_or_provider_changed {
                g.status.mapped_style = None;
                g.status.temperature_c = None;
                g.status.wind_kmh = None;
                g.status.condition_label.clear();
                g.status.error_message = None;
            }
            g.config = cfg.clone();
            lang.clone_into(&mut g.lang);
            g.config_gen = g.config_gen.saturating_add(1);
            cv.notify_all();
        }
    }

    pub fn status(&self) -> LiveWeatherStatus {
        let (lock, _) = &*self.shared;
        lock.lock().map(|g| g.status.clone()).unwrap_or_default()
    }

    pub fn shutdown(&mut self) {
        let (lock, cv) = &*self.shared;
        if let Ok(mut g) = lock.lock() {
            g.shutdown = true;
            cv.notify_all();
        }
        let _ = self.thread.take();
    }
}

impl Drop for BackgroundWeatherWorker {
    fn drop(&mut self) {
        self.shutdown();
    }
}

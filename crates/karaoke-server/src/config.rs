//! Server configuration and endpoint validation.

use std::{
    env, fs, io,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
};

use axum::http::Uri;
use karaoke_core::Volume;
use karaoke_player::{MpvOptions, MpvOutput};
use thiserror::Error;

#[derive(Clone, Debug)]
pub(crate) struct Endpoint {
    pub(crate) bind: SocketAddr,
    pub(crate) origin: String,
    pub(crate) authority: String,
}

#[derive(Debug)]
pub(crate) struct Config {
    pub(crate) guest: Endpoint,
    pub(crate) host: Endpoint,
    pub(crate) debug_state: bool,
    pub(crate) startup_qr: bool,
    pub(crate) library_root: Option<String>,
    pub(crate) mpv: MpvOptions,
    pub(crate) volume: Volume,
    pub(crate) separator: Option<SeparatorConfig>,
    pub(crate) yt_dlp: Option<String>,
}

#[derive(Debug)]
pub(crate) struct SeparatorConfig {
    pub(crate) executable: PathBuf,
    pub(crate) persistent: Option<(PathBuf, String)>,
    pub(crate) budget: u64,
}

#[derive(Debug, Error)]
pub(crate) enum ConfigError {
    #[error("cannot read configuration {path}")]
    Read { path: PathBuf, source: io::Error },
    #[error("malformed or unknown configuration entry on line {0}")]
    Entry(usize),
    #[error("{0} must be valid UTF-8")]
    Encoding(&'static str),
    #[error("{0} must be a socket address")]
    Address(&'static str),
    #[error("{0} must be a canonical HTTP origin with no path")]
    Origin(&'static str),
    #[error("the host endpoint must bind to loopback and use a loopback origin")]
    HostAuthority,
    #[error("an explicit origin is required for a wildcard listen address")]
    WildcardOrigin,
    #[error("KARAOKE_DEBUG_STATE must be true or false")]
    DebugFlag,
    #[error("KARAOKE_STARTUP_QR must be true or false")]
    StartupQr,
    #[error("KARAOKE_LIBRARY_ROOT must be a nonempty path")]
    LibraryRoot,
    #[error("KARAOKE_MPV_BIN must be a nonempty executable name or path")]
    MpvExecutable,
    #[error("KARAOKE_MPV_HEADLESS must be true or false")]
    MpvHeadless,
    #[error("KARAOKE_MPV_SCREEN must be a nonempty display name")]
    MpvScreen,
    #[error("KARAOKE_YT_DLP_BIN must be a nonempty executable name or path")]
    DownloadExecutable,
    #[error("KARAOKE_SEPARATOR_BIN must be an absolute executable path")]
    SeparatorExecutable,
    #[error(
        "a persistent separator cache requires an absolute KARAOKE_SEPARATOR_CACHE_DIR and a KARAOKE_SEPARATOR_CACHE_KEY of 1–64 letters, digits or underscores"
    )]
    SeparatorCache,
    #[error("KARAOKE_SEPARATOR_CACHE_BYTES must be a positive whole number of bytes")]
    SeparatorBudget,
    #[error("KARAOKE_VOLUME must be a whole percentage from zero to 100")]
    Volume,
}

#[derive(Default)]
struct Raw {
    guest_bind: Option<String>,
    host_bind: Option<String>,
    guest_origin: Option<String>,
    host_origin: Option<String>,
    debug_state: Option<String>,
    startup_qr: Option<String>,
    library_root: Option<String>,
    mpv_executable: Option<String>,
    mpv_headless: Option<String>,
    mpv_screen: Option<String>,
    volume: Option<String>,
    yt_dlp: Option<String>,
    separator: Option<String>,
    separator_cache_dir: Option<String>,
    separator_cache_key: Option<String>,
    separator_cache_bytes: Option<String>,
}

impl Config {
    pub(crate) fn load() -> Result<Self, ConfigError> {
        let mut raw = if let Some(path) = env::var_os("KARAOKE_CONFIG") {
            let path = PathBuf::from(path);
            let text =
                fs::read_to_string(&path).map_err(|source| ConfigError::Read { path, source })?;
            Raw::parse(&text)?
        } else {
            Raw::default()
        };
        raw.apply_environment()?;
        raw.validate()
    }
}

impl Raw {
    fn parse(text: &str) -> Result<Self, ConfigError> {
        let mut raw = Self::default();
        for (offset, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let number = offset.saturating_add(1);
            let (key, value) = line.split_once('=').ok_or(ConfigError::Entry(number))?;
            let slot = raw.slot(key.trim()).ok_or(ConfigError::Entry(number))?;
            if slot.is_some() {
                return Err(ConfigError::Entry(number));
            }
            *slot = Some(value.trim().to_owned());
        }
        Ok(raw)
    }

    fn slot(&mut self, key: &str) -> Option<&mut Option<String>> {
        match key {
            "KARAOKE_GUEST_BIND" => Some(&mut self.guest_bind),
            "KARAOKE_HOST_BIND" => Some(&mut self.host_bind),
            "KARAOKE_GUEST_ORIGIN" => Some(&mut self.guest_origin),
            "KARAOKE_HOST_ORIGIN" => Some(&mut self.host_origin),
            "KARAOKE_DEBUG_STATE" => Some(&mut self.debug_state),
            "KARAOKE_STARTUP_QR" => Some(&mut self.startup_qr),
            "KARAOKE_LIBRARY_ROOT" => Some(&mut self.library_root),
            "KARAOKE_MPV_BIN" => Some(&mut self.mpv_executable),
            "KARAOKE_MPV_HEADLESS" => Some(&mut self.mpv_headless),
            "KARAOKE_MPV_SCREEN" => Some(&mut self.mpv_screen),
            "KARAOKE_SEPARATOR_BIN" => Some(&mut self.separator),
            "KARAOKE_SEPARATOR_CACHE_DIR" => Some(&mut self.separator_cache_dir),
            "KARAOKE_SEPARATOR_CACHE_KEY" => Some(&mut self.separator_cache_key),
            "KARAOKE_SEPARATOR_CACHE_BYTES" => Some(&mut self.separator_cache_bytes),
            "KARAOKE_YT_DLP_BIN" => Some(&mut self.yt_dlp),
            "KARAOKE_VOLUME" => Some(&mut self.volume),
            _ => None,
        }
    }

    fn apply_environment(&mut self) -> Result<(), ConfigError> {
        for key in [
            "KARAOKE_GUEST_BIND",
            "KARAOKE_HOST_BIND",
            "KARAOKE_GUEST_ORIGIN",
            "KARAOKE_HOST_ORIGIN",
            "KARAOKE_DEBUG_STATE",
            "KARAOKE_STARTUP_QR",
            "KARAOKE_LIBRARY_ROOT",
            "KARAOKE_MPV_BIN",
            "KARAOKE_MPV_HEADLESS",
            "KARAOKE_MPV_SCREEN",
            "KARAOKE_VOLUME",
            "KARAOKE_YT_DLP_BIN",
            "KARAOKE_SEPARATOR_BIN",
            "KARAOKE_SEPARATOR_CACHE_DIR",
            "KARAOKE_SEPARATOR_CACHE_KEY",
            "KARAOKE_SEPARATOR_CACHE_BYTES",
        ] {
            if let (Some(value), Some(slot)) = (env::var_os(key), self.slot(key)) {
                *slot = Some(
                    value
                        .into_string()
                        .map_err(|_value| ConfigError::Encoding(key))?,
                );
            }
        }
        Ok(())
    }

    fn validate(self) -> Result<Config, ConfigError> {
        let guest = endpoint(
            self.guest_bind,
            self.guest_origin,
            8787,
            "guest address",
            "guest origin",
        )?;
        let host = endpoint(
            self.host_bind,
            self.host_origin,
            8788,
            "host address",
            "host origin",
        )?;
        validate_host(&host)?;
        let debug_state = match self.debug_state.as_deref() {
            None | Some("false") => false,
            Some("true") => cfg!(debug_assertions),
            Some(_) => return Err(ConfigError::DebugFlag),
        };
        let startup_qr = match self.startup_qr.as_deref() {
            None | Some("false") => false,
            Some("true") => true,
            Some(_) => return Err(ConfigError::StartupQr),
        };
        if self.library_root.as_ref().is_some_and(String::is_empty) {
            return Err(ConfigError::LibraryRoot);
        }
        let volume = match self.volume {
            Some(value) => value
                .parse()
                .ok()
                .and_then(Volume::new)
                .ok_or(ConfigError::Volume)?,
            None => Volume::MAX,
        };
        if self.yt_dlp.as_ref().is_some_and(String::is_empty) {
            return Err(ConfigError::DownloadExecutable);
        }
        let separator = separator_config(
            self.separator,
            self.separator_cache_dir,
            self.separator_cache_key,
            self.separator_cache_bytes,
        )?;
        Ok(Config {
            guest,
            host,
            debug_state,
            startup_qr,
            library_root: self.library_root,
            yt_dlp: self.yt_dlp,
            separator,
            mpv: mpv_options(
                self.mpv_executable,
                self.mpv_headless.as_deref(),
                self.mpv_screen,
            )?,
            volume,
        })
    }
}

fn separator_config(
    executable: Option<String>,
    directory: Option<String>,
    key: Option<String>,
    bytes: Option<String>,
) -> Result<Option<SeparatorConfig>, ConfigError> {
    let Some(executable) = executable.map(PathBuf::from) else {
        return Ok(None);
    };
    if !executable.is_absolute() {
        return Err(ConfigError::SeparatorExecutable);
    }
    let persistent = match (directory.map(PathBuf::from), key) {
        (None, None) => None,
        (Some(path), Some(key))
            if path.is_absolute()
                && (1..=64).contains(&key.len())
                && key
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_') =>
        {
            Some((path, key))
        }
        _ => return Err(ConfigError::SeparatorCache),
    };
    let budget = bytes.map_or(Ok(2_u64 << 30_u32), |bytes| {
        bytes
            .parse()
            .ok()
            .filter(|&size| size > 0)
            .ok_or(ConfigError::SeparatorBudget)
    })?;
    Ok(Some(SeparatorConfig {
        executable,
        persistent,
        budget,
    }))
}

fn validate_host(host: &Endpoint) -> Result<(), ConfigError> {
    let origin: Uri = host
        .origin
        .parse()
        .map_err(|_error| ConfigError::HostAuthority)?;
    let loopback_origin = origin.host().is_some_and(|name| {
        name == "localhost"
            || name
                .trim_matches(['[', ']'])
                .parse::<std::net::IpAddr>()
                .is_ok_and(|address| address.is_loopback())
    });
    if !host.bind.ip().is_loopback() || !loopback_origin {
        return Err(ConfigError::HostAuthority);
    }
    Ok(())
}

fn mpv_options(
    executable: Option<String>,
    headless: Option<&str>,
    screen: Option<String>,
) -> Result<MpvOptions, ConfigError> {
    let executable = match executable {
        Some(value) if value.is_empty() => return Err(ConfigError::MpvExecutable),
        Some(value) => PathBuf::from(value),
        None => PathBuf::from("mpv"),
    };
    let output = match headless {
        None | Some("false") => MpvOutput::Fullscreen,
        Some("true") => MpvOutput::Headless,
        Some(_) => return Err(ConfigError::MpvHeadless),
    };
    if screen.as_ref().is_some_and(String::is_empty) {
        return Err(ConfigError::MpvScreen);
    }
    Ok(MpvOptions {
        executable,
        output,
        fullscreen_screen: screen,
    })
}

fn endpoint(
    bind: Option<String>,
    origin: Option<String>,
    port: u16,
    bind_label: &'static str,
    origin_label: &'static str,
) -> Result<Endpoint, ConfigError> {
    let bind = bind.map_or_else(
        || Ok(SocketAddr::from((Ipv4Addr::LOCALHOST, port))),
        |value| {
            value
                .parse()
                .map_err(|_error| ConfigError::Address(bind_label))
        },
    )?;
    let origin = match origin {
        Some(origin) => origin,
        None if bind.ip().is_unspecified() => return Err(ConfigError::WildcardOrigin),
        None => format!("http://{bind}"),
    };
    let uri: Uri = origin
        .parse()
        .map_err(|_error| ConfigError::Origin(origin_label))?;
    let authority = uri.authority().ok_or(ConfigError::Origin(origin_label))?;
    if uri.scheme_str() != Some("http")
        || authority.as_str().contains('@')
        || origin != format!("http://{authority}")
    {
        return Err(ConfigError::Origin(origin_label));
    }
    Ok(Endpoint {
        bind,
        origin,
        authority: authority.as_str().to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::{ConfigError, Raw};

    #[test]
    fn startup_qr_is_opt_in_and_rejects_invalid_values() {
        assert!(
            !Raw::default()
                .validate()
                .expect("default config")
                .startup_qr
        );
        let enabled = Raw::parse("KARAOKE_STARTUP_QR=true").expect("startup QR entry");
        assert!(
            enabled
                .validate()
                .expect("valid startup QR flag")
                .startup_qr
        );
        let invalid = Raw::parse("KARAOKE_STARTUP_QR=yes").expect("startup QR entry");
        assert!(matches!(invalid.validate(), Err(ConfigError::StartupQr)));
    }

    #[test]
    fn mpv_config_applies_screen_volume_and_headless_mode() {
        let raw =
            Raw::parse("KARAOKE_MPV_SCREEN=HDMI-A-1\nKARAOKE_VOLUME=42\nKARAOKE_MPV_HEADLESS=true")
                .expect("valid config entries");
        let config = raw.validate().expect("valid player settings");
        assert_eq!(
            config.volume.get(),
            42,
            "startup volume comes from configuration"
        );
        assert_eq!(
            config.mpv.fullscreen_screen.as_deref(),
            Some("HDMI-A-1"),
            "screen spelling is preserved"
        );
        assert_eq!(
            config.mpv.output,
            karaoke_player::MpvOutput::Headless,
            "headless mode selects null outputs"
        );
        let invalid = Raw::parse("KARAOKE_VOLUME=101").expect("valid entry syntax");
        assert!(
            matches!(invalid.validate(), Err(ConfigError::Volume)),
            "out-of-range startup volume is rejected"
        );
    }

    #[test]
    fn host_configuration_requires_loopback_and_guest_wildcard_requires_origin() {
        let host =
            Raw::parse("KARAOKE_HOST_BIND=0.0.0.0:8788\nKARAOKE_HOST_ORIGIN=http://127.0.0.1:8788")
                .expect("valid entries");
        assert!(
            matches!(host.validate(), Err(ConfigError::HostAuthority)),
            "host cannot bind publicly"
        );
        let guest = Raw::parse("KARAOKE_GUEST_BIND=0.0.0.0:8787").expect("valid entry");
        assert!(
            matches!(guest.validate(), Err(ConfigError::WildcardOrigin)),
            "wildcard binding needs a browser origin"
        );
        assert!(
            Raw::default().validate().is_ok(),
            "loopback defaults are usable"
        );
    }
}

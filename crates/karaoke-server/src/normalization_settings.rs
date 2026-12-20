//! Persists approved normalization parameters separately from session bypass.

use std::io;

use karaoke_core::NormalizationSettings;
use karaoke_library::FileMediaStore;
use tokio::{sync::watch, task::JoinSet};

pub(crate) type Persistence = (NormalizationSettings, watch::Sender<NormalizationSettings>);

fn encode(settings: NormalizationSettings) -> String {
    format!(
        "{} {} {} {} {} {}\n",
        settings.target,
        settings.boost,
        settings.reduction,
        settings.quiet,
        settings.peak,
        settings.smoothing
    )
}

fn decode(bytes: &[u8]) -> io::Result<NormalizationSettings> {
    if bytes.is_empty() {
        return Ok(NormalizationSettings::default());
    }
    let text = std::str::from_utf8(bytes).map_err(io::Error::other)?;
    let values = text
        .split_ascii_whitespace()
        .map(str::parse::<i32>)
        .collect::<Result<Vec<_>, _>>()
        .map_err(io::Error::other)?;
    let [target, boost, reduction, quiet, peak, smoothing] = values.as_slice() else {
        return Err(io::ErrorKind::InvalidData.into());
    };
    let settings = NormalizationSettings {
        target: *target,
        boost: *boost,
        reduction: *reduction,
        quiet: *quiet,
        peak: *peak,
        smoothing: *smoothing,
    };
    if !settings.valid() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(settings)
}

fn load(store: &FileMediaStore) -> NormalizationSettings {
    match store
        .read_normalization_settings()
        .and_then(|bytes| decode(&bytes))
    {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(%error, "could not read normalization settings");
            NormalizationSettings::default()
        }
    }
}

pub(crate) async fn start(
    workers: &mut JoinSet<io::Result<()>>,
    store: &FileMediaStore,
) -> Option<Persistence> {
    let source = store.clone();
    let settings = match tokio::task::spawn_blocking(move || load(&source)).await {
        Ok(settings) => settings,
        Err(error) => {
            tracing::warn!(%error, "could not load normalization settings");
            return None;
        }
    };
    let (sender, mut receiver) = watch::channel(settings);
    let store = store.clone();
    let runtime = tokio::runtime::Handle::current();
    workers.spawn_blocking(move || {
        while runtime.block_on(receiver.changed()).is_ok() {
            let settings = *receiver.borrow_and_update();
            if let Err(error) = store.write_normalization_settings(encode(settings).as_bytes()) {
                tracing::warn!(%error, "could not save normalization settings");
            }
        }
        Ok(())
    });
    Some((settings, sender))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_restore_from_private_file_and_invalid_values_fall_back() {
        let root = tempfile::tempdir().unwrap();
        let store = FileMediaStore::new(root.path().to_str().unwrap().into());
        let settings = NormalizationSettings {
            peak: -55,
            smoothing: 21,
            ..NormalizationSettings::default()
        };
        assert_eq!(load(&store), NormalizationSettings::default());
        store
            .write_normalization_settings(encode(settings).as_bytes())
            .unwrap();
        assert_eq!(load(&store), settings);
        store
            .write_normalization_settings(b"-180 60 120 -450 -20 2")
            .unwrap();
        assert_eq!(load(&store), NormalizationSettings::default());
    }
}

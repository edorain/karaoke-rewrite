use karaoke_core::{NormalizationParameter, NormalizationSettings};
use serde::{Deserialize, Serialize};

/// Wire representation of the adjustable settings.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(remote = "NormalizationSettings", deny_unknown_fields)]
pub struct WireNormalizationSettings {
    target: i32,
    boost: i32,
    reduction: i32,
    quiet: i32,
    peak: i32,
    smoothing: i32,
}

/// Wire representation of a single normalization parameter.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(remote = "NormalizationParameter", rename_all = "snake_case")]
pub enum WireNormalizationParameter {
    /// Target parameter.
    Target,
    /// Boost parameter.
    Boost,
    /// Reduction parameter.
    Reduction,
    /// Quiet parameter.
    Quiet,
    /// Peak parameter.
    Peak,
    /// Smoothing parameter.
    Smoothing,
}

#[cfg(test)]
mod tests {
    use crate::{
        ClientMessage, Intent, ServerMessage, VERSION, decode_client, encode_client, encode_server,
    };
    use karaoke_core::{Command, NormalizationSettings};

    #[test]
    fn advanced_settings_wire_frames_are_strict_and_ranges_checked() {
        let json = r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"set_normalization_parameter","parameter":"peak","value":-55}}"#;
        let frame = decode_client(json).unwrap();
        assert!(
            matches!(&frame, ClientMessage::Command { command, .. } if command.requires_host() && Command::try_from(command.clone()).is_ok())
        );
        insta::assert_snapshot!(encode_client(&frame).unwrap(), @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"set_normalization_parameter","parameter":"peak","value":-55}}"#);
        let bad = decode_client(&json.replace("-55", "-54")).unwrap();
        assert!(
            matches!(bad, ClientMessage::Command { command, .. } if Command::try_from(command.clone()).is_err())
        );
        assert!(decode_client(&json.replace("-55", "-55,\"extra\":true")).is_err());
        let reset = json.replace(
            r#"{"type":"set_normalization_parameter","parameter":"peak","value":-55}"#,
            r#"{"type":"reset_normalization"}"#,
        );
        let frame = decode_client(&reset).unwrap();
        assert!(matches!(
            &frame,
            ClientMessage::Command {
                command: Intent::ResetNormalization,
                ..
            }
        ));
        insta::assert_snapshot!(encode_client(&frame).unwrap(), @r#"{"type":"command","protocol_version":1,"command_id":1,"expected_revision":null,"command":{"type":"reset_normalization"}}"#);
        assert!(
            decode_client(&reset.replace(
                "reset_normalization\"",
                "reset_normalization\",\"extra\":true"
            ))
            .is_err()
        );
        let state = ServerMessage::NormalizationSettings {
            protocol_version: VERSION,
            settings: NormalizationSettings::default(),
        };
        insta::assert_snapshot!(encode_server(&state).unwrap(), @r#"{"type":"normalization_settings","protocol_version":1,"settings":{"target":-180,"boost":60,"reduction":120,"quiet":-450,"peak":-20,"smoothing":7}}"#);
    }
}

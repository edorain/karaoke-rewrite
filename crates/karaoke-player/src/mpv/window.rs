use std::io;

use serde_json::{Value, json};

use super::Engine;

const BUTTON: &str = "{\\an7\\pos(520,632)\\p1\\bord0\\shad0\\1c&H55436D&}m 0 0 l 240 0 240 56 0 56\n{\\an5\\pos(640,660)\\fs28\\bord0\\shad0}Exit  ·  Esc";
const PROMPT: &str = "{\\an7\\pos(340,265)\\p1\\bord0\\shad0\\1c&H211314&}m 0 0 l 600 0 600 190 0 190\n{\\an5\\pos(640,320)\\fs42\\bord0\\shad0}End karaoke session?\n{\\an5\\pos(640,396)\\fs30\\bord0\\shad0}Y — Exit    Esc / N — Cancel";

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Input {
    Escape,
    Confirm,
    Cancel,
    Click(f64, f64),
}

#[derive(Clone, Copy, Debug)]
pub(super) enum Message {
    Key(Input),
    Mouse,
}

impl Message {
    pub(super) fn decode(value: &Value) -> Option<Self> {
        let args = value.get("args")?.as_array()?;
        let [message] = args.as_slice() else {
            return None;
        };
        match message.as_str()? {
            "karaoke-exit" => Some(Self::Key(Input::Escape)),
            "karaoke-exit-yes" => Some(Self::Key(Input::Confirm)),
            "karaoke-exit-no" => Some(Self::Key(Input::Cancel)),
            "karaoke-exit-click" => Some(Self::Mouse),
            _ => None,
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    ShowPrompt,
    HidePrompt,
    Exit,
}

#[derive(Debug)]
pub(super) enum Controls {
    Idle,
    Playing,
    Confirming,
}

impl Controls {
    pub(super) fn apply(&mut self, input: Input) -> Action {
        match (&*self, input) {
            (Self::Idle, Input::Escape) | (Self::Confirming, Input::Confirm) => Action::Exit,
            (Self::Idle, Input::Click(x, y))
                if (520.0..=760.0).contains(&x) && (632.0..=688.0).contains(&y) =>
            {
                Action::Exit
            }
            (Self::Playing, Input::Escape) => {
                *self = Self::Confirming;
                Action::ShowPrompt
            }
            (Self::Confirming, Input::Escape | Input::Cancel) => {
                *self = Self::Playing;
                Action::HidePrompt
            }
            (Self::Idle | Self::Playing, Input::Confirm | Input::Cancel | Input::Click(..))
            | (Self::Confirming, Input::Click(..)) => Action::None,
        }
    }
}

impl Engine {
    pub(super) async fn bind_exit(&mut self) -> io::Result<()> {
        self.bind("ESC", "karaoke-exit").await?;
        match self.window {
            Controls::Idle => self.bind("MBTN_LEFT", "karaoke-exit-click").await,
            Controls::Playing | Controls::Confirming => {
                self.bind("y", "karaoke-exit-yes").await?;
                self.bind("Y", "karaoke-exit-yes").await?;
                self.bind("n", "karaoke-exit-no").await?;
                self.bind("N", "karaoke-exit-no").await
            }
        }
    }

    async fn bind(&mut self, key: &str, message: &str) -> io::Result<()> {
        self.exchange(json!([
            "keybind",
            key,
            format!("nonrepeatable script-message {message}")
        ]))
        .await?;
        Ok(())
    }

    pub(super) async fn service_exit(&mut self) -> io::Result<bool> {
        while let Some(message) = self.events.window_input.pop_front() {
            let input = match message {
                Message::Key(input) => input,
                Message::Mouse => {
                    let Some(input) = self.click().await? else {
                        continue;
                    };
                    input
                }
            };
            match self.window.apply(input) {
                Action::None => {}
                Action::Exit => return Ok(true),
                Action::ShowPrompt => {
                    self.exchange(json!(["keybind", "ENTER", "ignore"])).await?;
                    self.exchange(overlay(PROMPT)).await?;
                }
                Action::HidePrompt => {
                    self.bind("ENTER", super::SKIP_MESSAGE).await?;
                    self.exchange(json!(["osd-overlay", 43_i32, "none", ""]))
                        .await?;
                }
            }
        }
        Ok(false)
    }

    async fn click(&mut self) -> io::Result<Option<Input>> {
        let mouse = self.exchange(json!(["get_property", "mouse-pos"])).await?;
        let osd = self
            .exchange(json!(["get_property", "osd-dimensions"]))
            .await?;
        Ok(click_position(&mouse, &osd))
    }

    pub(super) async fn draw_exit_button(&mut self) -> io::Result<()> {
        self.exchange(overlay(BUTTON)).await?;
        Ok(())
    }
}

fn click_position(mouse: &Value, osd: &Value) -> Option<Input> {
    let x = mouse.get("x")?.as_f64()?;
    let y = mouse.get("y")?.as_f64()?;
    let width = osd.get("w")?.as_f64()?;
    let height = osd.get("h")?.as_f64()?;
    if width <= 0.0_f64 || height <= 0.0_f64 {
        return None;
    }
    Some(Input::Click(x * 1280.0 / width, y * 720.0 / height))
}

fn overlay(drawing: &str) -> Value {
    json!(["osd-overlay", 43, "ass-events", drawing, 1280, 720, 2])
}

#[cfg(test)]
mod tests {
    use super::{Input, click_position};
    use serde_json::json;

    #[test]
    fn mouse_click_is_scaled_to_the_overlay_resolution() {
        assert_eq!(
            click_position(
                &json!({"x":960_i32,"y":990_i32}),
                &json!({"w":1920_i32,"h":1080_i32})
            ),
            Some(Input::Click(640.0, 660.0))
        );
        assert_eq!(
            click_position(&json!({"x":0_i32,"y":0_i32}), &json!({"w":0_i32,"h":0_i32})),
            None
        );
    }
}

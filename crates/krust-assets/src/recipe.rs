use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    Nearest,
    Linear,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    TopLeft,
    Center,
    BottomCenter,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Size2 {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameSize {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnimationRecipe {
    pub name: String,
    pub fps: f32,
    #[serde(rename = "loop")]
    pub looped: bool,
    pub frames: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssetRecipe {
    pub schema: String,
    pub kind: String,
    pub name: String,
    pub canvas: Size2,
    pub frame: FrameSize,
    pub origin: Origin,
    pub filter: FilterMode,
    #[serde(default)]
    pub palette: Vec<String>,
    #[serde(default)]
    pub animations: Vec<AnimationRecipe>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RecipeError {
    UnsupportedSchema(String),
    EmptyName,
    InvalidCanvas,
    InvalidFrame,
    FrameDoesNotDivideCanvas,
    TooManyFrames,
    InvalidAnimationName,
    InvalidAnimationFps,
    EmptyAnimation,
    DuplicateAnimation(String),
    FrameOutOfRange { animation: String, frame: u32 },
    InvalidPaletteColor(String),
}

impl std::fmt::Display for RecipeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::UnsupportedSchema(v) => write!(f, "unsupported asset schema: {v}"),
            Self::EmptyName => write!(f, "asset name cannot be empty"),
            Self::InvalidCanvas => {
                write!(f, "canvas dimensions must be positive and within limits")
            }
            Self::InvalidFrame => write!(f, "frame dimensions must be positive"),
            Self::FrameDoesNotDivideCanvas => {
                write!(f, "frame size must divide canvas dimensions exactly")
            }
            Self::TooManyFrames => write!(f, "sprite sheet exceeds the maximum frame count"),
            Self::InvalidAnimationName => write!(f, "animation names cannot be empty"),
            Self::InvalidAnimationFps => {
                write!(f, "animation FPS must be finite and greater than zero")
            }
            Self::EmptyAnimation => write!(f, "animations must contain at least one frame"),
            Self::DuplicateAnimation(name) => write!(f, "duplicate animation name: {name}"),
            Self::FrameOutOfRange { animation, frame } => write!(
                f,
                "frame {frame} is outside the sheet for animation {animation}"
            ),
            Self::InvalidPaletteColor(color) => write!(f, "invalid palette color: {color}"),
        }
    }
}
impl std::error::Error for RecipeError {}

impl AssetRecipe {
    pub const SCHEMA: &'static str = "krust.asset.v1";
    pub const MAX_FRAMES: u32 = 4096;
    pub const MAX_DIMENSION: u32 = 8192;

    pub fn validate(&self) -> Result<(), RecipeError> {
        if self.schema != Self::SCHEMA {
            return Err(RecipeError::UnsupportedSchema(self.schema.clone()));
        }
        if self.name.trim().is_empty() || self.kind.trim().is_empty() {
            return Err(RecipeError::EmptyName);
        }
        let canvas = self.canvas;
        if canvas.width == 0
            || canvas.height == 0
            || canvas.width > Self::MAX_DIMENSION
            || canvas.height > Self::MAX_DIMENSION
        {
            return Err(RecipeError::InvalidCanvas);
        }
        if self.frame.width == 0 || self.frame.height == 0 {
            return Err(RecipeError::InvalidFrame);
        }
        if !canvas.width.is_multiple_of(self.frame.width)
            || !canvas.height.is_multiple_of(self.frame.height)
        {
            return Err(RecipeError::FrameDoesNotDivideCanvas);
        }
        let columns = canvas.width / self.frame.width;
        let rows = canvas.height / self.frame.height;
        let frame_count = columns
            .checked_mul(rows)
            .ok_or(RecipeError::TooManyFrames)?;
        if frame_count > Self::MAX_FRAMES {
            return Err(RecipeError::TooManyFrames);
        }

        let mut names = BTreeSet::new();
        for animation in &self.animations {
            if animation.name.trim().is_empty() {
                return Err(RecipeError::InvalidAnimationName);
            }
            if !names.insert(animation.name.as_str()) {
                return Err(RecipeError::DuplicateAnimation(animation.name.clone()));
            }
            if !animation.fps.is_finite() || animation.fps <= 0.0 {
                return Err(RecipeError::InvalidAnimationFps);
            }
            if animation.frames.is_empty() {
                return Err(RecipeError::EmptyAnimation);
            }
            for &frame in &animation.frames {
                if frame >= frame_count {
                    return Err(RecipeError::FrameOutOfRange {
                        animation: animation.name.clone(),
                        frame,
                    });
                }
            }
        }
        for color in &self.palette {
            let valid = color.len() == 7
                && color.starts_with('#')
                && color[1..].bytes().all(|byte| byte.is_ascii_hexdigit());
            if !valid {
                return Err(RecipeError::InvalidPaletteColor(color.clone()));
            }
        }
        Ok(())
    }

    pub fn from_json(json: &str) -> Result<Self, RecipeLoadError> {
        let recipe: Self = serde_json::from_str(json).map_err(RecipeLoadError::InvalidJson)?;
        recipe.validate().map_err(RecipeLoadError::InvalidRecipe)?;
        Ok(recipe)
    }

    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }
}

#[derive(Debug)]
pub enum RecipeLoadError {
    InvalidJson(serde_json::Error),
    InvalidRecipe(RecipeError),
}
impl std::fmt::Display for RecipeLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidJson(error) => write!(f, "invalid recipe JSON: {error}"),
            Self::InvalidRecipe(error) => write!(f, "invalid recipe: {error}"),
        }
    }
}
impl std::error::Error for RecipeLoadError {}

#[cfg(test)]
mod tests {
    use super::*;

    fn recipe() -> AssetRecipe {
        AssetRecipe {
            schema: AssetRecipe::SCHEMA.into(),
            kind: "sprite_character".into(),
            name: "hero".into(),
            canvas: Size2 {
                width: 128,
                height: 64,
            },
            frame: FrameSize {
                width: 64,
                height: 64,
            },
            origin: Origin::BottomCenter,
            filter: FilterMode::Nearest,
            palette: vec!["#FFFFFF".into()],
            animations: vec![AnimationRecipe {
                name: "idle".into(),
                fps: 4.0,
                looped: true,
                frames: vec![0, 1],
            }],
        }
    }

    #[test]
    fn accepts_valid_recipe_and_round_trips() {
        let recipe = recipe();
        recipe.validate().expect("valid recipe");
        let json = recipe.to_json().expect("serialize");
        assert_eq!(AssetRecipe::from_json(&json).expect("load"), recipe);
    }

    #[test]
    fn rejects_frames_outside_sheet() {
        let mut recipe = recipe();
        recipe.animations[0].frames.push(2);
        assert!(matches!(
            recipe.validate(),
            Err(RecipeError::FrameOutOfRange { .. })
        ));
    }

    #[test]
    fn rejects_unknown_schema() {
        let mut recipe = recipe();
        recipe.schema = "krust.asset.v99".into();
        assert!(matches!(
            recipe.validate(),
            Err(RecipeError::UnsupportedSchema(_))
        ));
    }
}

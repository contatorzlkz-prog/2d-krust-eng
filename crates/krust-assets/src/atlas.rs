use crate::ImportedTexture;

#[derive(Clone, Debug)]
pub struct AtlasSource {
    pub name: String,
    pub texture: ImportedTexture,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AtlasRegion {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Atlas {
    pub width: u32,
    pub height: u32,
    pub rgba8: Vec<u8>,
    pub regions: Vec<(String, AtlasRegion)>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AtlasError {
    EmptySources,
    InvalidMaximumWidth,
    DuplicateName(String),
    InvalidTexture(String),
    TooLarge,
}
impl std::fmt::Display for AtlasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::EmptySources => write!(f, "atlas requires at least one source texture"),
            Self::InvalidMaximumWidth => write!(f, "atlas maximum width must be positive"),
            Self::DuplicateName(name) => write!(f, "duplicate atlas source name: {name}"),
            Self::InvalidTexture(name) => write!(f, "invalid texture data for source: {name}"),
            Self::TooLarge => write!(
                f,
                "packed atlas exceeds supported dimensions or memory limits"
            ),
        }
    }
}
impl std::error::Error for AtlasError {}

/// Packs textures in input order using deterministic shelf packing.
pub fn build_atlas(
    sources: &[AtlasSource],
    max_width: u32,
    padding: u32,
) -> Result<Atlas, AtlasError> {
    if sources.is_empty() {
        return Err(AtlasError::EmptySources);
    }
    if max_width == 0 {
        return Err(AtlasError::InvalidMaximumWidth);
    }

    let mut names = std::collections::BTreeSet::new();
    let mut x = 0_u32;
    let mut y = 0_u32;
    let mut shelf_height = 0_u32;
    let mut placements = Vec::with_capacity(sources.len());
    let mut used_width = 0_u32;

    for source in sources {
        if source.name.trim().is_empty() || !names.insert(source.name.as_str()) {
            return Err(AtlasError::DuplicateName(source.name.clone()));
        }
        let texture = &source.texture;
        let expected = (texture.width as usize)
            .checked_mul(texture.height as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or(AtlasError::TooLarge)?;
        if texture.width == 0 || texture.height == 0 || expected != texture.rgba8.len() {
            return Err(AtlasError::InvalidTexture(source.name.clone()));
        }
        let padded_width = texture
            .width
            .checked_add(padding)
            .ok_or(AtlasError::TooLarge)?;
        let padded_height = texture
            .height
            .checked_add(padding)
            .ok_or(AtlasError::TooLarge)?;
        if padded_width > max_width {
            return Err(AtlasError::TooLarge);
        }
        if x.checked_add(padded_width).ok_or(AtlasError::TooLarge)? > max_width {
            x = 0;
            y = y.checked_add(shelf_height).ok_or(AtlasError::TooLarge)?;
            shelf_height = 0;
        }
        placements.push((
            source.name.clone(),
            AtlasRegion {
                x,
                y,
                width: texture.width,
                height: texture.height,
            },
        ));
        x = x.checked_add(padded_width).ok_or(AtlasError::TooLarge)?;
        shelf_height = shelf_height.max(padded_height);
        used_width = used_width.max(x);
    }

    let height = y.checked_add(shelf_height).ok_or(AtlasError::TooLarge)?;
    let byte_len = (used_width as usize)
        .checked_mul(height as usize)
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(AtlasError::TooLarge)?;
    if used_width == 0
        || height == 0
        || used_width > 8192
        || height > 8192
        || byte_len > 256 * 1024 * 1024
    {
        return Err(AtlasError::TooLarge);
    }
    let mut rgba8 = vec![0; byte_len];
    for (source, (_, region)) in sources.iter().zip(placements.iter()) {
        for row in 0..region.height as usize {
            let src_start = row * region.width as usize * 4;
            let dst_start =
                ((region.y as usize + row) * used_width as usize + region.x as usize) * 4;
            let count = region.width as usize * 4;
            rgba8[dst_start..dst_start + count]
                .copy_from_slice(&source.texture.rgba8[src_start..src_start + count]);
        }
    }
    Ok(Atlas {
        width: used_width,
        height,
        rgba8,
        regions: placements,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(width: u32, height: u32, pixel: [u8; 4]) -> ImportedTexture {
        ImportedTexture {
            width,
            height,
            rgba8: pixel.repeat((width * height) as usize),
            content_hash: [0; 32],
        }
    }

    #[test]
    fn packs_sources_in_stable_order() {
        let sources = vec![
            AtlasSource {
                name: "a".into(),
                texture: texture(2, 2, [1, 2, 3, 4]),
            },
            AtlasSource {
                name: "b".into(),
                texture: texture(2, 1, [5, 6, 7, 8]),
            },
        ];
        let atlas = build_atlas(&sources, 8, 1).expect("pack");
        assert_eq!(atlas.width, 6);
        assert_eq!(atlas.height, 3);
        assert_eq!(atlas.regions[0].0, "a");
        assert_eq!(atlas.regions[1].0, "b");
        assert_eq!(&atlas.rgba8[0..4], &[1, 2, 3, 4]);
    }
}

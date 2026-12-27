//! Validated project manifests, confined paths and scene persistence.

use std::{
    fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use krust_core::Scene;
use serde::{Deserialize, Serialize};

pub const MANIFEST_FILE: &str = "krust.toml";
pub const SCENE_LIMIT_BYTES: u64 = 8 * 1024 * 1024;
pub const PROJECT_FORMAT_VERSION: u32 = 1;
static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub project: ProjectSettings,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ProjectSettings {
    pub name: String,
    #[serde(default = "default_format_version")]
    pub format_version: u32,
    #[serde(default = "default_start_scene")]
    pub start_scene: PathBuf,
}

fn default_format_version() -> u32 {
    PROJECT_FORMAT_VERSION
}
fn default_start_scene() -> PathBuf {
    PathBuf::from("scenes/main.kscene")
}

impl ProjectManifest {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            project: ProjectSettings {
                name: name.into(),
                format_version: PROJECT_FORMAT_VERSION,
                start_scene: default_start_scene(),
            },
        }
    }

    pub fn parse(source: &str) -> Result<Self, ProjectError> {
        let manifest: Self = toml::from_str(source)
            .map_err(|error| ProjectError::InvalidManifest(error.to_string()))?;
        if manifest.project.format_version != PROJECT_FORMAT_VERSION {
            return Err(ProjectError::UnsupportedProjectFormat(
                manifest.project.format_version,
            ));
        }
        validate_scene_path(&manifest.project.start_scene)?;
        if manifest.project.name.trim().is_empty() {
            return Err(ProjectError::InvalidManifest(
                "project name cannot be empty".into(),
            ));
        }
        Ok(manifest)
    }

    pub fn to_toml(&self) -> Result<String, ProjectError> {
        toml::to_string_pretty(self)
            .map_err(|error| ProjectError::InvalidManifest(error.to_string()))
    }
}

#[derive(Clone, Debug)]
pub struct ProjectRoot {
    root: PathBuf,
    manifest: ProjectManifest,
}

impl ProjectRoot {
    pub fn create(path: impl AsRef<Path>, name: impl Into<String>) -> Result<Self, ProjectError> {
        let root = path.as_ref();
        fs::create_dir(root).map_err(ProjectError::Io)?;
        let result = (|| {
            fs::create_dir(root.join("scenes")).map_err(ProjectError::Io)?;
            let manifest = ProjectManifest::new(name.into());
            write_new_file(&root.join(MANIFEST_FILE), manifest.to_toml()?.as_bytes())?;
            let scene = Scene::new();
            let source = scene
                .to_json()
                .map_err(|error| ProjectError::InvalidScene(error.to_string()))?;
            write_new_file(&root.join("scenes/main.kscene"), source.as_bytes())?;
            Self::open(root)
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(root);
        }
        result
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let root = fs::canonicalize(path.as_ref()).map_err(ProjectError::Io)?;
        if !root.is_dir() {
            return Err(ProjectError::NotDirectory);
        }
        let manifest_path = root.join(MANIFEST_FILE);
        reject_symlink(&manifest_path)?;
        let metadata = fs::metadata(&manifest_path).map_err(ProjectError::Io)?;
        if metadata.len() > 1024 * 1024 {
            return Err(ProjectError::ManifestTooLarge);
        }
        let source = fs::read_to_string(&manifest_path).map_err(ProjectError::Io)?;
        let manifest = ProjectManifest::parse(&source)?;
        let project = Self { root, manifest };
        project.resolve_existing_file(&project.manifest.project.start_scene)?;
        Ok(project)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn manifest(&self) -> &ProjectManifest {
        &self.manifest
    }

    pub fn resolve_existing_file(
        &self,
        relative: impl AsRef<Path>,
    ) -> Result<PathBuf, ProjectError> {
        let relative = relative.as_ref();
        validate_relative_path(relative)?;
        let mut current = self.root.clone();
        for component in relative.components() {
            let Component::Normal(part) = component else {
                return Err(ProjectError::InvalidPath);
            };
            current.push(part);
            reject_symlink(&current)?;
        }
        let canonical = fs::canonicalize(&current).map_err(ProjectError::Io)?;
        if !canonical.starts_with(&self.root) || !canonical.is_file() {
            return Err(ProjectError::PathOutsideProject);
        }
        Ok(canonical)
    }

    pub fn load_scene(&self, relative: impl AsRef<Path>) -> Result<Scene, ProjectError> {
        validate_scene_path(relative.as_ref())?;
        let path = self.resolve_existing_file(relative)?;
        let metadata = fs::metadata(&path).map_err(ProjectError::Io)?;
        if metadata.len() > SCENE_LIMIT_BYTES {
            return Err(ProjectError::SceneTooLarge);
        }
        let mut source = String::with_capacity(metadata.len() as usize);
        fs::File::open(path)
            .map_err(ProjectError::Io)?
            .take(SCENE_LIMIT_BYTES + 1)
            .read_to_string(&mut source)
            .map_err(ProjectError::Io)?;
        if source.len() as u64 > SCENE_LIMIT_BYTES {
            return Err(ProjectError::SceneTooLarge);
        }
        Scene::from_json(&source).map_err(|error| ProjectError::InvalidScene(error.to_string()))
    }

    pub fn save_scene(
        &self,
        relative: impl AsRef<Path>,
        scene: &Scene,
    ) -> Result<(), ProjectError> {
        let relative = relative.as_ref();
        validate_scene_path(relative)?;
        let mut destination = self.root.clone();
        for component in relative.components() {
            let Component::Normal(part) = component else {
                return Err(ProjectError::InvalidPath);
            };
            destination.push(part);
            reject_symlink(&destination)?;
        }
        let parent = destination.parent().ok_or(ProjectError::InvalidPath)?;
        let canonical_parent = fs::canonicalize(parent).map_err(ProjectError::Io)?;
        if !canonical_parent.starts_with(&self.root) {
            return Err(ProjectError::PathOutsideProject);
        }
        if destination.exists() && !destination.is_file() {
            return Err(ProjectError::InvalidPath);
        }

        let contents = scene
            .to_json()
            .map_err(|error| ProjectError::InvalidScene(error.to_string()))?;
        if contents.len() as u64 > SCENE_LIMIT_BYTES {
            return Err(ProjectError::SceneTooLarge);
        }
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".krust-scene-{}-{id}.tmp", std::process::id()));
        let result = (|| {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)
                .map_err(ProjectError::Io)?;
            file.write_all(contents.as_bytes())
                .map_err(ProjectError::Io)?;
            file.sync_all().map_err(ProjectError::Io)?;
            let check = fs::read_to_string(&temp).map_err(ProjectError::Io)?;
            Scene::from_json(&check)
                .map_err(|error| ProjectError::InvalidScene(error.to_string()))?;
            replace_file(&temp, &destination).map_err(ProjectError::Io)?;
            Ok(())
        })();
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

fn write_new_file(path: &Path, contents: &[u8]) -> Result<(), ProjectError> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(ProjectError::Io)?;
    file.write_all(contents).map_err(ProjectError::Io)?;
    file.sync_all().map_err(ProjectError::Io)
}

fn validate_scene_path(path: &Path) -> Result<(), ProjectError> {
    validate_relative_path(path)?;
    if path.extension().and_then(|extension| extension.to_str()) != Some("kscene") {
        return Err(ProjectError::InvalidPath);
    }
    Ok(())
}

fn validate_relative_path(path: &Path) -> Result<(), ProjectError> {
    if path.as_os_str().is_empty()
        || path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, Component::Normal(_)))
    {
        return Err(ProjectError::InvalidPath);
    }
    Ok(())
}

fn reject_symlink(path: &Path) -> Result<(), ProjectError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => Err(ProjectError::SymlinkRejected),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(ProjectError::Io(error)),
    }
}

#[cfg(unix)]
fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    fs::rename(source, destination)
}

#[cfg(windows)]
fn replace_file(source: &Path, destination: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{
        MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
    };
    let source: Vec<u16> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let destination: Vec<u16> = destination
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let result = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if result == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[derive(Debug)]
pub enum ProjectError {
    Io(io::Error),
    NotDirectory,
    InvalidPath,
    PathOutsideProject,
    SymlinkRejected,
    ManifestTooLarge,
    SceneTooLarge,
    UnsupportedProjectFormat(u32),
    InvalidManifest(String),
    InvalidScene(String),
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(e) => write!(f, "project I/O error: {e}"),
            Self::NotDirectory => write!(f, "project root is not a directory"),
            Self::InvalidPath => write!(
                f,
                "path must be a non-empty relative path without traversal"
            ),
            Self::PathOutsideProject => write!(f, "path resolves outside the project"),
            Self::SymlinkRejected => write!(f, "symbolic links are not allowed in project paths"),
            Self::ManifestTooLarge => write!(f, "project manifest exceeds 1 MiB"),
            Self::SceneTooLarge => write!(f, "scene exceeds the 8 MiB limit"),
            Self::UnsupportedProjectFormat(v) => {
                write!(f, "unsupported project format version: {v}")
            }
            Self::InvalidManifest(e) => write!(f, "invalid project manifest: {e}"),
            Self::InvalidScene(e) => write!(f, "invalid scene: {e}"),
        }
    }
}
impl std::error::Error for ProjectError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        if let Self::Io(error) = self {
            Some(error)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "krust-project-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(path.join("scenes")).expect("create fixture");
            let manifest = ProjectManifest::new("Fixture").to_toml().expect("manifest");
            fs::write(path.join(MANIFEST_FILE), manifest).expect("write manifest");
            fs::write(
                path.join("scenes/main.kscene"),
                Scene::new().to_json().expect("scene"),
            )
            .expect("write scene");
            Self(path)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn creates_minimal_project_without_overwriting_existing_files() {
        let path = std::env::temp_dir().join(format!(
            "krust-project-create-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let project = ProjectRoot::create(&path, "Created").expect("create project");
        assert_eq!(project.manifest().project.name, "Created");
        assert!(path.join("krust.toml").is_file());
        assert!(path.join("scenes/main.kscene").is_file());
        fs::remove_dir_all(&path).expect("remove created project");

        let occupied = std::env::temp_dir().join(format!(
            "krust-project-occupied-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&occupied).expect("create occupied directory");
        fs::write(occupied.join("keep.txt"), "keep").expect("write existing file");
        assert!(ProjectRoot::create(&occupied, "Must not overwrite").is_err());
        assert_eq!(
            fs::read_to_string(occupied.join("keep.txt")).expect("read preserved file"),
            "keep"
        );
        fs::remove_dir_all(occupied).expect("remove occupied directory");
    }

    #[test]
    fn manifest_round_trip_and_version_validation() {
        let manifest = ProjectManifest::new("Demo");
        let parsed =
            ProjectManifest::parse(&manifest.to_toml().expect("serialize")).expect("parse");
        assert_eq!(parsed, manifest);
        assert!(matches!(
            ProjectManifest::parse("[project]\nname='x'\nformat_version=99"),
            Err(ProjectError::UnsupportedProjectFormat(99))
        ));
    }

    #[test]
    fn opens_project_and_round_trips_scene() {
        let fixture = Fixture::new();
        let project = ProjectRoot::open(&fixture.0).expect("open");
        let mut scene = project.load_scene("scenes/main.kscene").expect("load");
        scene.create_entity("Player");
        project
            .save_scene("scenes/main.kscene", &scene)
            .expect("save");
        assert_eq!(
            project.load_scene("scenes/main.kscene").expect("reload"),
            scene
        );
    }

    #[test]
    fn rejects_traversal_absolute_paths_and_missing_manifest() {
        let fixture = Fixture::new();
        let project = ProjectRoot::open(&fixture.0).expect("open");
        assert!(matches!(
            project.load_scene("../outside.kscene"),
            Err(ProjectError::InvalidPath)
        ));
        assert!(matches!(
            project.load_scene(fixture.0.join("scenes/main.kscene")),
            Err(ProjectError::InvalidPath)
        ));
        assert!(matches!(
            ProjectRoot::open(fixture.0.join("missing")),
            Err(ProjectError::Io(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn rejects_symlink_scene() {
        use std::os::unix::fs::symlink;
        let fixture = Fixture::new();
        let outside = fixture.0.join("outside.kscene");
        fs::write(&outside, Scene::new().to_json().expect("scene")).expect("outside");
        symlink(&outside, fixture.0.join("scenes/link.kscene")).expect("symlink");
        let project = ProjectRoot::open(&fixture.0).expect("open");
        assert!(matches!(
            project.load_scene("scenes/link.kscene"),
            Err(ProjectError::SymlinkRejected)
        ));
    }
}

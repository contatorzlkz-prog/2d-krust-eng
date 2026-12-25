use std::{
    fs,
    io,
    path::{Component, Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
};

use krust_core::{Entity, Scene};
use rmcp::{
    handler::server::wrapper::Parameters, schemars, tool, tool_router, ServiceExt,
    transport::stdio,
};
use serde::Deserialize;
use serde_json::{json, Value};

const MANIFEST_LIMIT: u64 = 1024 * 1024;
const SCENE_LIMIT: u64 = 8 * 1024 * 1024;
const TREE_ENTRY_LIMIT: usize = 1_000;
const TREE_DEPTH_LIMIT: u8 = 8;
const SCENE_FILE_LIMIT: usize = 1_000;

#[derive(Clone)]
struct ProjectContext {
    root: Arc<PathBuf>,
}

impl ProjectContext {
    fn open(root: impl AsRef<Path>) -> Result<Self, String> {
        let root = fs::canonicalize(root.as_ref())
            .map_err(|error| format!("não foi possível abrir a raiz do projeto: {error}"))?;
        if !root.is_dir() {
            return Err("a raiz informada não é um diretório".to_owned());
        }
        Ok(Self {
            root: Arc::new(root),
        })
    }

    fn project_get_info(&self) -> Value {
        let manifest_text = match self
            .resolve_file("krust.toml")
            .and_then(|path| read_limited(&path, MANIFEST_LIMIT))
        {
            Ok(text) => text,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let manifest: toml::Value = match toml::from_str(&manifest_text) {
            Ok(value) => value,
            Err(error) => {
                return json!({"ok": false, "error": format!("krust.toml inválido: {error}")})
            }
        };
        let project = manifest.get("project").unwrap_or(&manifest);
        let name = project
            .get("name")
            .and_then(toml::Value::as_str)
            .unwrap_or_else(|| {
                self.root
                    .file_name()
                    .and_then(|value| value.to_str())
                    .unwrap_or("Projeto")
            });
        let version = project
            .get("version")
            .and_then(toml::Value::as_str)
            .map(str::to_owned);
        let scene_count = self.count_scene_files();

        json!({
            "ok": true,
            "name": name,
            "version": version,
            "manifest": "krust.toml",
            "scene_count": scene_count,
            "root_name": self.root.file_name().and_then(|value| value.to_str()),
            "engine": "Krust 2D",
            "mcp_read_only": true
        })
    }

    fn project_tree(&self, path: Option<&str>, max_depth: Option<u8>, max_entries: Option<usize>) -> Value {
        let relative = path.unwrap_or("");
        let directory = match self.resolve_directory(relative) {
            Ok(path) => path,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let depth = max_depth.unwrap_or(3).clamp(1, TREE_DEPTH_LIMIT);
        let limit = max_entries
            .unwrap_or(200)
            .clamp(1, TREE_ENTRY_LIMIT);
        let mut collector = TreeCollector {
            max_depth: depth,
            max_entries: limit,
            entries: Vec::new(),
            truncated: false,
        };
        if let Err(error) = collector.collect(&directory, relative.trim_matches('/'), 0) {
            return json!({"ok": false, "error": error});
        }
        let entry_count = collector.entries.len();
        json!({
            "ok": true,
            "path": relative,
            "max_depth": depth,
            "entries": collector.entries,
            "entry_count": entry_count,
            "truncated": collector.truncated
        })
    }

    fn scene_inspect(&self, relative: &str) -> Value {
        if !relative.ends_with(".kscene") {
            return json!({"ok": false, "error": "o caminho precisa apontar para um arquivo .kscene"});
        }
        let path = match self.resolve_file(relative) {
            Ok(path) => path,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let source = match read_limited(&path, SCENE_LIMIT) {
            Ok(source) => source,
            Err(error) => return json!({"ok": false, "error": error}),
        };
        let scene = match Scene::from_json(&source) {
            Ok(scene) => scene,
            Err(error) => return json!({"ok": false, "error": format!("cena inválida: {error}")}),
        };
        let entities: Vec<Value> = scene.entities().map(entity_to_json).collect();
        json!({
            "ok": true,
            "path": relative,
            "schema_version": scene.schema_version,
            "entity_count": entities.len(),
            "entities": entities
        })
    }

    fn read_diagnostics(&self) -> Value {
        let mut diagnostics = Vec::new();
        match self
            .resolve_file("krust.toml")
            .and_then(|path| read_limited(&path, MANIFEST_LIMIT))
        {
            Ok(source) => {
                if let Err(error) = toml::from_str::<toml::Value>(&source) {
                    diagnostics.push(json!({
                        "severity": "error",
                        "code": "manifest.invalid",
                        "path": "krust.toml",
                        "message": error.to_string()
                    }));
                }
            }
            Err(error) => diagnostics.push(json!({
                "severity": "error",
                "code": "manifest.unreadable",
                "path": "krust.toml",
                "message": error
            })),
        }

        match self.resolve_directory("scenes") {
            Ok(scenes_dir) => {
                let mut scene_files = Vec::new();
                if let Err(error) = collect_scene_files(
                    &self.root,
                    &scenes_dir,
                    Path::new("scenes"),
                    0,
                    &mut scene_files,
                ) {
                    diagnostics.push(json!({
                        "severity": "error",
                        "code": "scenes.scan_failed",
                        "path": "scenes",
                        "message": error
                    }));
                } else if scene_files.is_empty() {
                    diagnostics.push(json!({
                        "severity": "warning",
                        "code": "scenes.empty",
                        "path": "scenes",
                        "message": "nenhum arquivo .kscene encontrado"
                    }));
                } else {
                    for relative in scene_files {
                        let absolute = self.root.join(&relative);
                        match read_limited(&absolute, SCENE_LIMIT) {
                            Ok(source) => {
                                if let Err(error) = Scene::from_json(&source) {
                                    diagnostics.push(json!({
                                        "severity": "error",
                                        "code": "scene.invalid",
                                        "path": relative.to_string_lossy(),
                                        "message": error.to_string()
                                    }));
                                }
                            }
                            Err(error) => diagnostics.push(json!({
                                "severity": "error",
                                "code": "scene.unreadable",
                                "path": relative.to_string_lossy(),
                                "message": error
                            })),
                        }
                    }
                }
            }
            Err(error) => {
                if self.root.join("scenes").exists() {
                    diagnostics.push(json!({
                        "severity": "error",
                        "code": "scenes.unreadable",
                        "path": "scenes",
                        "message": error
                    }));
                } else {
                    diagnostics.push(json!({
                        "severity": "warning",
                        "code": "scenes.missing",
                        "path": "scenes",
                        "message": "diretório de cenas não encontrado"
                    }));
                }
            }
        }

        let error_count = diagnostics
            .iter()
            .filter(|item| item["severity"] == "error")
            .count();
        let warning_count = diagnostics
            .iter()
            .filter(|item| item["severity"] == "warning")
            .count();
        json!({
            "ok": true,
            "error_count": error_count,
            "warning_count": warning_count,
            "diagnostics": diagnostics
        })
    }

    fn resolve_directory(&self, relative: &str) -> Result<PathBuf, String> {
        if relative.is_empty() {
            return Ok((*self.root).clone());
        }
        let path = self.resolve_path(relative)?;
        if !path.is_dir() {
            return Err("o caminho informado não é um diretório".to_owned());
        }
        Ok(path)
    }

    fn resolve_file(&self, relative: &str) -> Result<PathBuf, String> {
        let path = self.resolve_path(relative)?;
        if !path.is_file() {
            return Err("o caminho informado não é um arquivo".to_owned());
        }
        Ok(path)
    }

    fn resolve_path(&self, relative: &str) -> Result<PathBuf, String> {
        let requested = Path::new(relative);
        if requested.is_absolute()
            || requested.components().any(|component| {
                !matches!(component, Component::Normal(_))
            })
        {
            return Err("caminho inválido: use somente caminhos relativos dentro do projeto".to_owned());
        }
        let candidate = self.root.join(requested);
        let canonical = fs::canonicalize(&candidate)
            .map_err(|error| format!("caminho não encontrado ou inacessível: {error}"))?;
        if !canonical.starts_with(self.root.as_path()) {
            return Err("caminho fora da raiz do projeto foi bloqueado".to_owned());
        }
        Ok(canonical)
    }

    fn count_scene_files(&self) -> usize {
        let mut files = Vec::new();
        if let Ok(directory) = self.resolve_directory("scenes") {
            if collect_scene_files(
                &self.root,
                &directory,
                Path::new("scenes"),
                0,
                &mut files,
            )
            .is_err()
            {
                return 0;
            }
        }
        files.len()
    }
}

fn read_limited(path: &Path, limit: u64) -> Result<String, String> {
    let metadata = fs::metadata(path).map_err(|error| format!("falha ao ler arquivo: {error}"))?;
    if metadata.len() > limit {
        return Err(format!("arquivo excede o limite de {limit} bytes"));
    }
    fs::read_to_string(path).map_err(|error| format!("arquivo não é texto UTF-8 válido: {error}"))
}

fn entity_to_json(entity: &Entity) -> Value {
    json!({
        "id": entity.id.0,
        "name": entity.name,
        "transform": {
            "position": {
                "x": entity.transform.position.x,
                "y": entity.transform.position.y
            },
            "rotation_radians": entity.transform.rotation_radians,
            "scale": {
                "x": entity.transform.scale.x,
                "y": entity.transform.scale.y
            }
        }
    })
}

struct TreeCollector {
    max_depth: u8,
    max_entries: usize,
    entries: Vec<Value>,
    truncated: bool,
}

impl TreeCollector {
    fn collect(
        &mut self,
        directory: &Path,
        relative: &str,
        current_depth: u8,
    ) -> Result<(), String> {
        let mut children = fs::read_dir(directory)
            .map_err(|error| format!("falha ao listar diretório: {error}"))?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| format!("falha ao ler entrada do diretório: {error}"))?;
        children.sort_by_key(|entry| entry.file_name());

        for entry in children {
            if self.entries.len() >= self.max_entries {
                self.truncated = true;
                break;
            }
            let file_type = entry
                .file_type()
                .map_err(|error| format!("falha ao inspecionar entrada: {error}"))?;
            if file_type.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if file_type.is_dir()
                && matches!(name.as_str(), ".git" | ".krust" | "target" | "build")
            {
                continue;
            }
            let child_relative = if relative.is_empty() {
                name.clone()
            } else {
                format!("{relative}/{name}")
            };
            let is_directory = file_type.is_dir();
            self.entries.push(json!({
                "name": name,
                "path": child_relative,
                "kind": if is_directory { "directory" } else { "file" }
            }));
            if is_directory
                && current_depth + 1 < self.max_depth
                && self.entries.len() < self.max_entries
            {
                self.collect(&entry.path(), &child_relative, current_depth + 1)?;
            }
        }
        Ok(())
    }
}

fn collect_scene_files(
    root: &Path,
    directory: &Path,
    relative: &Path,
    depth: u8,
    output: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if depth > TREE_DEPTH_LIMIT || output.len() >= SCENE_FILE_LIMIT {
        return Ok(());
    }
    let mut children = fs::read_dir(directory)
        .map_err(|error| format!("falha ao listar cenas: {error}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| format!("falha ao ler entrada de cena: {error}"))?;
    children.sort_by_key(|entry| entry.file_name());

    for entry in children {
        if output.len() >= SCENE_FILE_LIMIT {
            break;
        }
        let file_type = entry
            .file_type()
            .map_err(|error| format!("falha ao inspecionar cena: {error}"))?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let child_relative = relative.join(&name);
        if file_type.is_dir() {
            collect_scene_files(
                root,
                &entry.path(),
                &child_relative,
                depth + 1,
                output,
            )?;
        } else if file_type.is_file()
            && name.to_string_lossy().ends_with(".kscene")
            && entry.path().starts_with(root)
        {
            output.push(child_relative);
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct ProjectTreeParams {
    /// Caminho relativo opcional de um diretório dentro do projeto.
    path: Option<String>,
    /// Profundidade máxima da listagem (1 a 8).
    max_depth: Option<u8>,
    /// Quantidade máxima de entradas retornadas (1 a 1000).
    max_entries: Option<usize>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
struct SceneInspectParams {
    /// Caminho relativo do arquivo .kscene.
    path: String,
}

#[derive(Clone)]
struct KrustMcp {
    project: Arc<ProjectContext>,
}

#[tool_router(server_handler)]
impl KrustMcp {
    #[tool(description = "Retorna nome, versão, manifest e quantidade de cenas do projeto Krust aberto. Somente leitura.")]
    fn project_get_info(&self) -> String {
        encode(self.project.project_get_info())
    }

    #[tool(description = "Lista a árvore de arquivos do projeto. Caminhos relativos, profundidade e quantidade de entradas são limitados; symlinks e diretórios de build são omitidos.")]
    fn project_tree(&self, Parameters(params): Parameters<ProjectTreeParams>) -> String {
        encode(self.project.project_tree(
            params.path.as_deref(),
            params.max_depth,
            params.max_entries,
        ))
    }

    #[tool(description = "Inspeciona uma cena .kscene versionada e retorna entidades, IDs e transforms. Não modifica arquivos.")]
    fn scene_inspect(&self, Parameters(params): Parameters<SceneInspectParams>) -> String {
        encode(self.project.scene_inspect(&params.path))
    }

    #[tool(description = "Lê diagnósticos básicos do manifest krust.toml e dos arquivos .kscene. Não executa scripts nem compila o projeto.")]
    fn read_diagnostics(&self) -> String {
        encode(self.project.read_diagnostics())
    }
}

fn encode(value: Value) -> String {
    serde_json::to_string_pretty(&value)
        .unwrap_or_else(|error| format!(r#"{{"ok":false,"error":"falha ao serializar resposta: {error}"}}"#))
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or(std::env::current_dir()?);
    let project = ProjectContext::open(&root)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let server = KrustMcp {
        project: Arc::new(project),
    }
    .serve(stdio())
    .await?;
    server.waiting().await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(1);

    fn temporary_project() -> PathBuf {
        let id = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "krust-mcp-test-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(root.join("scenes")).expect("create project directories");
        fs::write(root.join("krust.toml"), "[project]\nname = \"Fixture\"\nversion = \"0.1.0\"\n")
            .expect("write manifest");
        root
    }

    #[test]
    fn project_info_reads_manifest_without_exposing_absolute_path() {
        let root = temporary_project();
        let project = ProjectContext::open(&root).expect("open project");
        let info = project.project_get_info();
        assert_eq!(info["name"], "Fixture");
        assert_eq!(info["version"], "0.1.0");
        assert!(info.get("root").is_none());
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn scene_inspection_returns_entity_transforms() {
        let root = temporary_project();
        let mut scene = Scene::new();
        scene.create_entity("Player");
        fs::write(
            root.join("scenes/main.kscene"),
            scene.to_json().expect("serialize scene"),
        )
        .expect("write scene");
        let project = ProjectContext::open(&root).expect("open project");
        let result = project.scene_inspect("scenes/main.kscene");
        assert_eq!(result["entity_count"], 1);
        assert_eq!(result["entities"][0]["name"], "Player");
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn traversal_paths_are_rejected() {
        let root = temporary_project();
        let project = ProjectContext::open(&root).expect("open project");
        let result = project.scene_inspect("../outside.kscene");
        assert_eq!(result["ok"], false);
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn diagnostics_report_invalid_scene_json() {
        let root = temporary_project();
        fs::write(root.join("scenes/broken.kscene"), "{not-json")
            .expect("write broken scene");
        let project = ProjectContext::open(&root).expect("open project");
        let result = project.read_diagnostics();
        assert_eq!(result["error_count"], 1);
        assert_eq!(result["diagnostics"][0]["code"], "scene.invalid");
        fs::remove_dir_all(root).expect("remove fixture");
    }

    #[test]
    fn project_tree_hides_build_and_git_directories() {
        let root = temporary_project();
        fs::create_dir_all(root.join(".git")).expect("create git dir");
        fs::create_dir_all(root.join("target")).expect("create target dir");
        fs::write(root.join("README.md"), "fixture").expect("write readme");
        let project = ProjectContext::open(&root).expect("open project");
        let tree = project.project_tree(None, Some(2), Some(100));
        let rendered = tree.to_string();
        assert!(rendered.contains("README.md"));
        assert!(!rendered.contains(".git"));
        assert!(!rendered.contains("target"));
        fs::remove_dir_all(root).expect("remove fixture");
    }
}

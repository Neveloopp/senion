//! GitHub package manager for Senion.
//!
//! Senion uses GitHub repositories as its registry. A package is any public
//! repository tagged with the `senion-package` topic. `sen add owner/repo`
//! records the dependency in `senion.json` and clones it into `sen_modules/`,
//! where the loader can resolve `use "repo"`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::json;
use crate::value::{Map, Value};

pub const MANIFEST: &str = "senion.json";
pub const LOCKFILE: &str = "senion.lock";
pub const MODULES: &str = "sen_modules";

#[derive(Clone)]
pub struct Manifest {
    pub path: PathBuf,
    pub raw: Map,
}

#[derive(Clone, Debug)]
pub struct PackageSpec {
    pub name: String,
    pub repo: String,
    pub reference: Option<String>,
    pub url: String,
}

impl PackageSpec {
    pub fn spec(&self) -> String {
        match &self.reference {
            Some(reference) => format!("{}@{}", self.repo, reference),
            None => self.repo.clone(),
        }
    }
}

impl Manifest {
    pub fn load(dir: &Path) -> Result<Option<Manifest>, String> {
        let path = dir.join(MANIFEST);
        if !path.exists() {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let value = json::decode(&text)
            .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
        let Value::Map(map) = value else {
            return Err(format!("{} must contain a JSON object", path.display()));
        };
        let map = map.borrow().clone();
        Ok(Some(Manifest { path, raw: map }))
    }

    pub fn create(dir: &Path, name: &str) -> Result<Manifest, String> {
        std::fs::create_dir_all(dir)
            .map_err(|error| format!("could not create {}: {error}", dir.display()))?;
        let mut raw = Map::new();
        raw.insert("name".into(), Value::text(name));
        raw.insert("version".into(), Value::text("1.0.0"));
        raw.insert("description".into(), Value::text(""));
        raw.insert("entry".into(), Value::text("main.sen"));
        raw.insert("dependencies".into(), Value::map(BTreeMap::new()));
        let manifest = Manifest {
            path: dir.join(MANIFEST),
            raw,
        };
        manifest.save()?;
        Ok(manifest)
    }

    pub fn save(&self) -> Result<(), String> {
        let text = Value::map(self.raw.clone())
            .to_json_pretty()
            .map_err(|error| format!("could not encode manifest: {error}"))?;
        std::fs::write(&self.path, format!("{text}\n"))
            .map_err(|error| format!("could not write {}: {error}", self.path.display()))
    }

    pub fn name(&self) -> String {
        self.raw
            .get("name")
            .map(Value::to_text)
            .unwrap_or_else(|| "senion-app".into())
    }

    pub fn entry(&self) -> String {
        self.raw
            .get("entry")
            .map(Value::to_text)
            .unwrap_or_else(|| "main.sen".into())
    }

    pub fn dependencies(&self) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        let Some(Value::Map(deps)) = self.raw.get("dependencies") else {
            return out;
        };
        for (name, value) in deps.borrow().iter() {
            let spec = match value {
                Value::Text(spec) => spec.to_string(),
                Value::Map(detail) => {
                    let detail = detail.borrow();
                    let repo = detail
                        .get("repo")
                        .or_else(|| detail.get("git"))
                        .map(Value::to_text)
                        .unwrap_or_default();
                    let reference = detail
                        .get("ref")
                        .or_else(|| detail.get("tag"))
                        .or_else(|| detail.get("branch"))
                        .map(Value::to_text);
                    match reference {
                        Some(reference) if !reference.is_empty() => {
                            format!("{repo}@{reference}")
                        }
                        _ => repo,
                    }
                }
                _ => continue,
            };
            out.insert(name.clone(), spec);
        }
        out
    }

    pub fn set_dependency(&mut self, name: &str, spec: &str) -> Result<(), String> {
        if !self.raw.contains_key("dependencies") {
            self.raw
                .insert("dependencies".into(), Value::map(Map::new()));
        }
        let Some(Value::Map(map)) = self.raw.get("dependencies") else {
            return Err("`dependencies` must be a JSON object".into());
        };
        map.borrow_mut().insert(name.to_string(), Value::text(spec));
        Ok(())
    }

    pub fn remove_dependency(&mut self, name: &str) -> bool {
        let Some(Value::Map(deps)) = self.raw.get("dependencies") else {
            return false;
        };
        deps.borrow_mut().remove(name).is_some()
    }
}

/// Parse `owner/repo`, `owner/repo@tag`, `github:owner/repo`, or a GitHub URL.
pub fn parse_spec(input: &str) -> Result<PackageSpec, String> {
    let mut text = input.trim();
    if text.is_empty() {
        return Err("package name cannot be empty".into());
    }
    for prefix in ["github:", "gh:", "git+"] {
        if let Some(rest) = text.strip_prefix(prefix) {
            text = rest;
            break;
        }
    }
    if let Some(rest) = text.strip_prefix("https://github.com/") {
        text = rest;
    } else if let Some(rest) = text.strip_prefix("http://github.com/") {
        text = rest;
    } else if text.contains("://") {
        return Err(
            "only GitHub repositories are supported (owner/repo or https://github.com/owner/repo)"
                .into(),
        );
    }
    let (repo_part, reference) = match text.rsplit_once('@') {
        Some((repo, reference)) if !reference.is_empty() => (repo, Some(reference.to_string())),
        _ => (text, None),
    };
    let repo_part = repo_part.trim_end_matches('/');
    let repo_part = repo_part.strip_suffix(".git").unwrap_or(repo_part);
    let mut parts = repo_part.split('/');
    let owner = parts.next().unwrap_or_default();
    let repo = parts.next().unwrap_or_default();
    if owner.is_empty()
        || repo.is_empty()
        || parts.next().is_some()
        || !valid_name(owner)
        || !valid_name(repo)
    {
        return Err(format!(
            "invalid package `{input}`; expected owner/repo or owner/repo@tag"
        ));
    }
    if let Some(reference) = &reference {
        if reference.is_empty()
            || !reference
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
        {
            return Err(format!("invalid version, branch, or tag `{reference}`"));
        }
    }
    Ok(PackageSpec {
        name: repo.to_string(),
        repo: format!("{owner}/{repo}"),
        reference,
        url: format!("https://github.com/{owner}/{repo}.git"),
    })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub fn package_dir(project: &Path, name: &str) -> PathBuf {
    project.join(MODULES).join(name)
}

/// First 12 characters of a revision, safe for hand-edited (Unicode) lockfiles.
fn short_commit(commit: &str) -> String {
    commit.chars().take(12).collect()
}

/// Resolved revision for one dependency. `senion.lock` records the exact
/// commit (and repository) that was installed the first time; later installs
/// must match it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockEntry {
    pub repo: String,
    pub commit: String,
}

#[derive(Clone, Debug, Default)]
pub struct Lock {
    pub packages: BTreeMap<String, LockEntry>,
}

impl Lock {
    pub fn load(project: &Path) -> Result<Lock, String> {
        let path = project.join(LOCKFILE);
        if !path.exists() {
            return Ok(Lock::default());
        }
        let text = std::fs::read_to_string(&path)
            .map_err(|error| format!("could not read {}: {error}", path.display()))?;
        let value = json::decode(&text)
            .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
        let Value::Map(root) = value else {
            return Err(format!("{} must contain a JSON object", path.display()));
        };
        let root = root.borrow();
        let mut packages = BTreeMap::new();
        if let Some(Value::Map(entries)) = root.get("packages") {
            for (name, value) in entries.borrow().iter() {
                let Value::Map(entry) = value else {
                    return Err(format!(
                        "{}: entry `{name}` must be a JSON object",
                        path.display()
                    ));
                };
                let entry = entry.borrow();
                let repo = entry.get("repo").map(Value::to_text).unwrap_or_default();
                let commit = entry.get("commit").map(Value::to_text).unwrap_or_default();
                if repo.is_empty() || commit.is_empty() {
                    return Err(format!(
                        "{}: entry `{name}` needs `repo` and `commit`",
                        path.display()
                    ));
                }
                packages.insert(name.clone(), LockEntry { repo, commit });
            }
        }
        Ok(Lock { packages })
    }

    pub fn save(&self, project: &Path) -> Result<(), String> {
        let mut entries = Map::new();
        for (name, entry) in &self.packages {
            let mut detail = Map::new();
            detail.insert("repo".into(), Value::text(entry.repo.clone()));
            detail.insert("commit".into(), Value::text(entry.commit.clone()));
            entries.insert(name.clone(), Value::map(detail));
        }
        let mut root = Map::new();
        root.insert("version".into(), Value::Int(1));
        root.insert("packages".into(), Value::map(entries));
        let text = Value::map(root)
            .to_json_pretty()
            .map_err(|error| format!("could not encode lockfile: {error}"))?;
        let path = project.join(LOCKFILE);
        std::fs::write(&path, format!("{text}\n"))
            .map_err(|error| format!("could not write {}: {error}", path.display()))
    }

    pub fn set(&mut self, name: &str, entry: LockEntry) -> Result<(), String> {
        match self.packages.get(name) {
            Some(existing) if existing.repo != entry.repo || existing.commit != entry.commit => {
                Err(format!(
                    "{LOCKFILE} pins {name} at {} ({}), but the installed copy is {} ({}); \
                     run `sen install --force` only after reviewing the change",
                    short_commit(&existing.commit),
                    existing.repo,
                    short_commit(&entry.commit),
                    entry.repo
                ))
            }
            Some(_) => Ok(()),
            None => {
                self.packages.insert(name.to_string(), entry);
                Ok(())
            }
        }
    }
}

/// Commit currently checked out in a cloned package.
fn installed_commit(target: &Path) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(target)
        .args(["rev-parse", "HEAD"])
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "could not read the installed revision of {}: {}",
            target.display(),
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn clone_repo(url: &str, reference: Option<&str>, target: &Path) -> Result<(), String> {
    let mut command = Command::new("git");
    command.arg("clone").arg("--depth").arg("1").arg("--quiet");
    if let Some(reference) = reference {
        command.arg("--branch").arg(reference);
    }
    command.arg(url).arg(target);
    let output = command
        .output()
        .map_err(|error| format!("could not run git: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let _ = std::fs::remove_dir_all(target);
        return Err(format!(
            "could not clone {url}: {}",
            if message.is_empty() {
                "git clone failed".into()
            } else {
                message
            }
        ));
    }
    Ok(())
}

pub fn add(project: &Path, spec: &str, update: bool) -> Result<PackageSpec, String> {
    let package = parse_spec(spec)?;
    let mut manifest = match Manifest::load(project)? {
        Some(manifest) => manifest,
        None => Manifest::create(project, &default_project_name(project))?,
    };
    if let Some(existing) = manifest.dependencies().get(&package.name) {
        let existing = parse_spec(existing)?;
        if existing.repo != package.repo {
            return Err(format!(
                "a different dependency named `{}` already exists ({})",
                package.name, existing.repo
            ));
        }
    }
    manifest.set_dependency(&package.name, &package.spec())?;
    manifest.save()?;
    let mut lock = Lock::load(project)?;
    if update {
        lock.packages.remove(&package.name);
    }
    let entry = install_one(project, &package, update, &lock)?;
    lock.set(&package.name, entry)?;
    lock.save(project)?;
    Ok(package)
}

pub fn install(project: &Path, force: bool) -> Result<usize, String> {
    let Some(manifest) = Manifest::load(project)? else {
        return Err(format!(
            "no {MANIFEST} found in {}; run `sen init` first",
            project.display()
        ));
    };
    let dependencies = manifest.dependencies();
    if dependencies.is_empty() {
        println!("No dependencies to install.");
        return Ok(0);
    }
    let lock = Lock::load(project)?;
    let mut resolved = Lock::default();
    let mut failures = 0usize;
    for (name, spec) in dependencies {
        let package = match parse_spec(&spec) {
            Ok(package) => package,
            Err(error) => {
                eprintln!("error: dependency `{name}`: {error}");
                failures += 1;
                continue;
            }
        };
        if package.name != name {
            eprintln!(
                "error: dependency key `{name}` does not match repository name `{}`",
                package.name
            );
            failures += 1;
            continue;
        }
        match install_one(project, &package, force, &lock) {
            Ok(entry) => {
                resolved.packages.insert(name, entry);
            }
            Err(error) => {
                eprintln!("error: {error}");
                failures += 1;
            }
        }
    }
    if failures == 0 {
        resolved.save(project)?;
    }
    Ok(failures)
}

fn install_one(
    project: &Path,
    package: &PackageSpec,
    force: bool,
    lock: &Lock,
) -> Result<LockEntry, String> {
    let target = package_dir(project, &package.name);
    let expected = lock.packages.get(&package.name);
    if target.exists() {
        let current = installed_commit(&target)?;
        if let Some(expected) = expected {
            if expected.repo != package.repo || expected.commit != current {
                if !force {
                    return Err(format!(
                        "{} is at {} but {LOCKFILE} pins {} at {}; \
                         run `sen install --force` to restore the pinned revision \
                         or `sen add {} --update` to accept the new one",
                        package.name,
                        short_commit(&current),
                        expected.repo,
                        short_commit(&expected.commit),
                        package.repo
                    ));
                }
            } else {
                println!("  ok  {} {} (pinned)", package.name, short_commit(&current));
                return Ok(expected.clone());
            }
        } else {
            println!(
                "  ok  {} {} (already installed)",
                package.name,
                short_commit(&current)
            );
            return Ok(LockEntry {
                repo: package.repo.clone(),
                commit: current,
            });
        }
        std::fs::remove_dir_all(&target).map_err(|error| {
            format!(
                "could not remove existing package {}: {error}",
                target.display()
            )
        })?;
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    println!(
        "  fetch {} from github.com/{}{}",
        package.name,
        package.repo,
        package
            .reference
            .as_deref()
            .map(|r| format!("@{r}"))
            .unwrap_or_default()
    );
    clone_repo(&package.url, package.reference.as_deref(), &target)?;
    let current = installed_commit(&target)?;
    if let Some(expected) = expected {
        if expected.repo != package.repo || expected.commit != current {
            let _ = std::fs::remove_dir_all(&target);
            return Err(format!(
                "{} resolved to {} but {LOCKFILE} pins {} at {}; \
                 the reference moved. Review the change and run \
                 `sen add {} --update` to accept it",
                package.name,
                short_commit(&current),
                expected.repo,
                short_commit(&expected.commit),
                package.repo
            ));
        }
        println!(
            "  ok  {} {} (pinned) in {}",
            package.name,
            short_commit(&current),
            target.display()
        );
    } else {
        println!(
            "  ok  {} {} installed in {}",
            package.name,
            short_commit(&current),
            target.display()
        );
    }
    Ok(LockEntry {
        repo: package.repo.clone(),
        commit: current,
    })
}

pub fn remove(project: &Path, name: &str) -> Result<(), String> {
    let Some(mut manifest) = Manifest::load(project)? else {
        return Err(format!("no {MANIFEST} found"));
    };
    let removed = manifest.remove_dependency(name);
    manifest.save()?;
    let mut lock = Lock::load(project)?;
    lock.packages.remove(name);
    lock.save(project)?;
    let target = package_dir(project, name);
    if target.exists() {
        std::fs::remove_dir_all(&target)
            .map_err(|error| format!("could not remove {}: {error}", target.display()))?;
    }
    if !removed {
        println!("Dependency `{name}` was not present; removed its directory if found.");
    } else {
        println!("Removed {name}.");
    }
    Ok(())
}

pub fn list(project: &Path) -> Result<(), String> {
    let Some(manifest) = Manifest::load(project)? else {
        return Err(format!("no {MANIFEST} found in {}", project.display()));
    };
    let dependencies = manifest.dependencies();
    if dependencies.is_empty() {
        println!("No dependencies.");
        return Ok(());
    }
    let lock = Lock::load(project)?;
    for (name, spec) in dependencies {
        let installed = package_dir(project, &name).is_dir();
        let pinned = lock
            .packages
            .get(&name)
            .map(|entry| format!(" [{}]", short_commit(&entry.commit)))
            .unwrap_or_default();
        println!(
            "{} {}  {}{}",
            if installed { "ok  " } else { "miss" },
            name,
            spec,
            pinned
        );
    }
    Ok(())
}

pub fn search(query: &str) -> Result<(), String> {
    let query = query.trim();
    if query.is_empty() {
        return Err("usage: sen search <query>".into());
    }
    let encoded = crate::net::percent_encode(query, true);
    let url = format!(
        "https://api.github.com/search/repositories?q={encoded}+topic:senion-package&sort=stars&order=desc&per_page=10"
    );
    let output = Command::new("curl")
        .arg("--silent")
        .arg("--show-error")
        .arg("--location")
        .arg("--max-time")
        .arg("20")
        .arg("--header")
        .arg("Accept: application/vnd.github+json")
        .arg("--user-agent")
        .arg(format!("senion/{}", crate::VERSION))
        .arg(&url)
        .output()
        .map_err(|error| format!("could not run curl: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "GitHub search failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let value = json::decode(&text).map_err(|error| format!("invalid GitHub response: {error}"))?;
    let Value::Map(root) = value else {
        return Err("invalid GitHub response".into());
    };
    let root = root.borrow();
    if let Some(message) = root.get("message") {
        return Err(format!("GitHub: {}", message.to_text()));
    }
    let Some(Value::List(items)) = root.get("items") else {
        println!("No packages found.");
        return Ok(());
    };
    let items = items.borrow().clone();
    if items.is_empty() {
        println!("No packages found for `{query}`.");
        return Ok(());
    }
    for item in items {
        let Value::Map(repo) = item else { continue };
        let repo = repo.borrow();
        let full_name = repo
            .get("full_name")
            .map(Value::to_text)
            .unwrap_or_default();
        let description = repo
            .get("description")
            .map(Value::to_text)
            .unwrap_or_default();
        let stars = repo
            .get("stargazers_count")
            .and_then(Value::as_int)
            .unwrap_or(0);
        println!("{full_name}  ({stars} stars)");
        if !description.is_empty() {
            println!("  {description}");
        }
        println!("  sen add {full_name}");
    }
    Ok(())
}

pub fn default_project_name(project: &Path) -> String {
    project
        .canonicalize()
        .ok()
        .and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "senion-app".into())
}

pub fn init(project: &Path, name: Option<&str>) -> Result<PathBuf, String> {
    std::fs::create_dir_all(project)
        .map_err(|error| format!("could not create {}: {error}", project.display()))?;
    let name = name
        .map(|name| name.to_string())
        .unwrap_or_else(|| default_project_name(project));
    if !valid_name(&name) {
        return Err(format!(
            "invalid project name `{name}`; use letters, numbers, dots, dashes or underscores"
        ));
    }
    if Manifest::load(project)?.is_none() {
        Manifest::create(project, &name)?;
    }
    let main = project.join("main.sen");
    if !main.exists() {
        std::fs::write(
            &main,
            r#"# Senion: small language, big leverage.
echo("Hello from {os.platform}!")

fn main()
    echo("Edit main.sen and run: sen run main.sen")
end
"#,
        )
        .map_err(|error| format!("could not write {}: {error}", main.display()))?;
    }
    let tests = project.join("tests");
    std::fs::create_dir_all(&tests)
        .map_err(|error| format!("could not create {}: {error}", tests.display()))?;
    let test_file = tests.join("main.test.sen");
    if !test_file.exists() {
        std::fs::write(
            &test_file,
            r#"test("greeting", fn()
    assert(1 + 1 == 2)
end)
"#,
        )
        .map_err(|error| format!("could not write {}: {error}", test_file.display()))?;
    }
    let readme = project.join("README.md");
    if !readme.exists() {
        std::fs::write(
            &readme,
            format!("# {name}\n\nA Senion project.\n\n```bash\nsen run main.sen\nsen test\n```\n"),
        )
        .map_err(|error| format!("could not write {}: {error}", readme.display()))?;
    }
    let gitignore = project.join(".gitignore");
    if !gitignore.exists() {
        std::fs::write(&gitignore, "sen_modules/\n")
            .map_err(|error| format!("could not write {}: {error}", gitignore.display()))?;
    }
    Ok(project.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("senion-pkg-{label}-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(dir: &Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    }

    fn source_repo(root: &Path) -> PathBuf {
        let repo = root.join("source");
        std::fs::create_dir_all(&repo).unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        std::fs::write(repo.join("main.sen"), "echo(\"uno\")\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "uno"]);
        repo
    }

    fn spec(repo: &Path) -> PackageSpec {
        PackageSpec {
            name: "saludos".into(),
            repo: "acme/saludos".into(),
            reference: Some("main".into()),
            url: format!("file://{}", repo.display()),
        }
    }

    #[test]
    fn lock_round_trip_and_pin_enforcement() {
        let root = temp_dir("lock");
        let mut lock = Lock::default();
        lock.set(
            "saludos",
            LockEntry {
                repo: "acme/saludos".into(),
                commit: "a".repeat(40),
            },
        )
        .unwrap();
        lock.save(&root).unwrap();
        let loaded = Lock::load(&root).unwrap();
        assert_eq!(loaded.packages["saludos"].commit, "a".repeat(40));

        let clash = lock.set(
            "saludos",
            LockEntry {
                repo: "acme/saludos".into(),
                commit: "b".repeat(40),
            },
        );
        assert!(clash.is_err());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn install_pins_the_commit_and_rejects_a_moved_reference() {
        let root = temp_dir("install");
        let repo = source_repo(&root);
        let project = root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let package = spec(&repo);
        let expected = installed_commit(&repo).unwrap();

        let mut lock = Lock::default();
        let entry = install_one(&project, &package, false, &lock).unwrap();
        assert_eq!(entry.commit, expected);
        lock.set(&package.name, entry).unwrap();
        lock.save(&project).unwrap();

        let again = install_one(&project, &package, false, &lock).unwrap();
        assert_eq!(again.commit, expected);

        // Move the branch upstream: a fresh pinned install must refuse it.
        std::fs::write(repo.join("main.sen"), "echo(\"dos\")\n").unwrap();
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-q", "-m", "dos"]);
        std::fs::remove_dir_all(package_dir(&project, "saludos")).unwrap();
        let error = install_one(&project, &package, true, &lock).unwrap_err();
        assert!(error.contains("pins"), "unexpected error: {error}");
        assert!(!package_dir(&project, "saludos").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn install_rejects_a_wrong_pin() {
        let root = temp_dir("wrong");
        let repo = source_repo(&root);
        let project = root.join("project");
        std::fs::create_dir_all(&project).unwrap();
        let package = spec(&repo);
        let mut lock = Lock::default();
        lock.packages.insert(
            "saludos".into(),
            LockEntry {
                repo: "acme/saludos".into(),
                commit: "0".repeat(40),
            },
        );
        let error = install_one(&project, &package, true, &lock).unwrap_err();
        assert!(error.contains("senion.lock"));
        assert!(!package_dir(&project, "saludos").exists());
        let _ = std::fs::remove_dir_all(&root);
    }
}

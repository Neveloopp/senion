//! Embedded syntax-highlighting assets and the `sen syntax` installer.
//!
//! The files under `syntax/` are compiled into the binary. `sen syntax
//! install` writes the copies for nano and Vim/Neovim into the user's home
//! directory and keeps its own include block in `~/.nanorc` idempotent.

use std::fs;
use std::path::{Path, PathBuf};

pub const NANO: &str = include_str!("../syntax/nano/senion.nanorc");
pub const VIM_SYNTAX: &str = include_str!("../syntax/vim/syntax/senion.vim");
pub const VIM_FTDETECT: &str = include_str!("../syntax/vim/ftdetect/senion.vim");

pub const NANO_BEGIN: &str = "# >>> senion syntax >>>";
pub const NANO_END: &str = "# <<< senion syntax <<<";

#[derive(Clone, Debug, Default)]
pub struct InstallReport {
    pub nano_asset: Option<PathBuf>,
    pub nano_rc: Option<PathBuf>,
    pub vim_syntax: Option<PathBuf>,
    pub vim_ftdetect: Option<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct RemoveReport {
    pub removed: Vec<PathBuf>,
}

#[derive(Clone, Debug, Default)]
pub struct Status {
    pub nano_asset: bool,
    pub nano_include: bool,
    pub vim_syntax: bool,
    pub vim_ftdetect: bool,
}

impl Status {
    pub fn nano(&self) -> bool {
        self.nano_asset && self.nano_include
    }

    pub fn vim(&self) -> bool {
        self.vim_syntax && self.vim_ftdetect
    }
}

/// User home directory from the platform environment.
pub fn home_dir() -> Option<PathBuf> {
    let non_empty = |key: &str| {
        std::env::var_os(key)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    non_empty("HOME").or_else(|| non_empty("USERPROFILE"))
}

fn config_home(home: &Path) -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"))
}

fn nano_asset_path(_home: &Path, config_home: &Path) -> PathBuf {
    config_home.join("senion").join("senion.nanorc")
}

fn xdg_nano_rc(home: &Path, config_home: &Path) -> PathBuf {
    if std::env::var_os("XDG_CONFIG_HOME").is_some() {
        config_home.join("nano").join("nanorc")
    } else {
        home.join(".config").join("nano").join("nanorc")
    }
}

fn nano_rc_path(home: &Path, config_home: &Path) -> PathBuf {
    let legacy = home.join(".nanorc");
    let xdg = xdg_nano_rc(home, config_home);
    if xdg.is_file() && !legacy.exists() {
        xdg
    } else {
        legacy
    }
}

fn vim_root(home: &Path) -> PathBuf {
    if cfg!(windows) {
        home.join("vimfiles")
    } else {
        home.join(".vim")
    }
}

fn vim_paths(home: &Path) -> (PathBuf, PathBuf) {
    let root = vim_root(home);
    (
        root.join("syntax").join("senion.vim"),
        root.join("ftdetect").join("senion.vim"),
    )
}

fn write_if_changed(path: &Path, content: &str) -> Result<(), String> {
    if let Ok(existing) = fs::read_to_string(path) {
        if existing == content {
            return Ok(());
        }
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("could not create {}: {error}", parent.display()))?;
    }
    fs::write(path, content).map_err(|error| format!("could not write {}: {error}", path.display()))
}

fn nanorc_include(path: &Path) -> Result<String, String> {
    let text = path.to_string_lossy().replace('\\', "/");
    if text.contains('"') || text.contains('\n') || text.contains('\r') {
        return Err(format!(
            "cannot use {} in a nanorc include (contains a quote or newline)",
            path.display()
        ));
    }
    Ok(format!("include \"{text}\""))
}

/// Remove any `# >>> senion syntax >>>` ... `# <<< senion syntax <<<` block.
fn strip_block(text: &str) -> (String, bool) {
    let mut lines = Vec::new();
    let mut skipping = false;
    let mut changed = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == NANO_BEGIN {
            skipping = true;
            changed = true;
            continue;
        }
        if skipping {
            if trimmed == NANO_END {
                skipping = false;
            }
            continue;
        }
        lines.push(line);
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    (out, changed)
}

fn install_nano_with(home: &Path, config_home: &Path) -> Result<InstallReport, String> {
    let asset = nano_asset_path(home, config_home);
    write_if_changed(&asset, NANO)?;
    let include = nanorc_include(&asset)?;
    let rc = nano_rc_path(home, config_home);
    let existing = fs::read_to_string(&rc).unwrap_or_default();
    let (mut cleaned, _) = strip_block(&existing);
    while cleaned.ends_with("\n\n") {
        cleaned.pop();
    }
    let had_content = !cleaned.trim().is_empty();
    if had_content && !cleaned.ends_with('\n') {
        cleaned.push('\n');
    }
    if had_content && !cleaned.ends_with("\n\n") {
        cleaned.push('\n');
    }
    cleaned.push_str(NANO_BEGIN);
    cleaned.push('\n');
    cleaned.push_str(&include);
    cleaned.push('\n');
    cleaned.push_str(NANO_END);
    cleaned.push('\n');
    write_if_changed(&rc, &cleaned)?;
    Ok(InstallReport {
        nano_asset: Some(asset),
        nano_rc: Some(rc),
        ..InstallReport::default()
    })
}

fn install_vim_with(home: &Path) -> Result<InstallReport, String> {
    let (syntax, ftdetect) = vim_paths(home);
    write_if_changed(&syntax, VIM_SYNTAX)?;
    write_if_changed(&ftdetect, VIM_FTDETECT)?;
    Ok(InstallReport {
        vim_syntax: Some(syntax),
        vim_ftdetect: Some(ftdetect),
        ..InstallReport::default()
    })
}

/// Install the selected syntax assets for the current user.
pub fn install(home: &Path, nano: bool, vim: bool) -> Result<InstallReport, String> {
    let config = config_home(home);
    let mut report = InstallReport::default();
    if nano {
        let part = install_nano_with(home, &config)?;
        report.nano_asset = part.nano_asset;
        report.nano_rc = part.nano_rc;
    }
    if vim {
        let part = install_vim_with(home)?;
        report.vim_syntax = part.vim_syntax;
        report.vim_ftdetect = part.vim_ftdetect;
    }
    Ok(report)
}

fn remove_if_matches(
    path: &Path,
    expected: &str,
    removed: &mut Vec<PathBuf>,
) -> Result<(), String> {
    match fs::read_to_string(path) {
        Ok(existing) if existing == expected => {
            fs::remove_file(path)
                .map_err(|error| format!("could not remove {}: {error}", path.display()))?;
            removed.push(path.to_path_buf());
            Ok(())
        }
        Ok(_) => Ok(()), // User modified it: leave it alone.
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("could not read {}: {error}", path.display())),
    }
}

fn remove_nano_rc_block(path: &Path, removed: &mut Vec<PathBuf>) -> Result<(), String> {
    let Ok(existing) = fs::read_to_string(path) else {
        return Ok(());
    };
    let (cleaned, changed) = strip_block(&existing);
    if changed {
        fs::write(path, cleaned)
            .map_err(|error| format!("could not write {}: {error}", path.display()))?;
        removed.push(path.to_path_buf());
    }
    Ok(())
}

/// Remove files created by `sen syntax install` without touching files the
/// user modified afterwards.
pub fn uninstall(home: &Path) -> Result<RemoveReport, String> {
    let config = config_home(home);
    let mut report = RemoveReport::default();
    let asset = nano_asset_path(home, &config);
    let mut removed = Vec::new();
    remove_if_matches(&asset, NANO, &mut removed)?;
    remove_nano_rc_block(&home.join(".nanorc"), &mut removed)?;
    remove_nano_rc_block(&xdg_nano_rc(home, &config), &mut removed)?;
    let (syntax, ftdetect) = vim_paths(home);
    remove_if_matches(&syntax, VIM_SYNTAX, &mut removed)?;
    remove_if_matches(&ftdetect, VIM_FTDETECT, &mut removed)?;
    report.removed = removed;
    Ok(report)
}

/// Inspect what `sen syntax install` has already placed in a home directory.
pub fn status(home: &Path) -> Status {
    let config = config_home(home);
    let asset = nano_asset_path(home, &config);
    let nano_asset = asset.is_file() && fs::read_to_string(&asset).is_ok_and(|text| text == NANO);
    let include = nanorc_include(&asset).ok();
    let rc_paths = [home.join(".nanorc"), xdg_nano_rc(home, &config)];
    let nano_include = include.is_some_and(|include| {
        rc_paths.iter().any(|rc| {
            fs::read_to_string(rc)
                .map(|text| text.lines().any(|line| line.trim() == include))
                .unwrap_or(false)
        })
    });
    let (syntax, ftdetect) = vim_paths(home);
    let vim_syntax = fs::read_to_string(&syntax).is_ok_and(|text| text == VIM_SYNTAX);
    let vim_ftdetect = fs::read_to_string(&ftdetect).is_ok_and(|text| text == VIM_FTDETECT);
    Status {
        nano_asset,
        nano_include,
        vim_syntax,
        vim_ftdetect,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    fn temp_home(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let path = std::env::temp_dir().join(format!(
            "senion-syntax-{label}-{}-{nanos}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn install_nano_is_idempotent() {
        let home = temp_home("nano");
        let config = home.join("config");
        let report = install_nano_with(&home, &config).unwrap();
        install_nano_with(&home, &config).unwrap();
        let asset = report.nano_asset.unwrap();
        let rc = report.nano_rc.unwrap();
        assert_eq!(fs::read_to_string(&asset).unwrap(), NANO);
        let text = fs::read_to_string(&rc).unwrap();
        assert_eq!(text.matches(NANO_BEGIN).count(), 1);
        assert_eq!(text.matches(NANO_END).count(), 1);
        assert!(text.contains(&nanorc_include(&asset).unwrap()));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn install_preserves_other_nanorc_lines() {
        let home = temp_home("preserve");
        let config = home.join("config");
        fs::write(home.join(".nanorc"), "set linenumbers\n").unwrap();
        install_nano_with(&home, &config).unwrap();
        install_nano_with(&home, &config).unwrap();
        let text = fs::read_to_string(home.join(".nanorc")).unwrap();
        assert!(text.starts_with("set linenumbers\n"));
        assert_eq!(text.matches(NANO_BEGIN).count(), 1);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn vim_install_and_uninstall() {
        let home = temp_home("vim");
        let report = install(home.as_path(), false, true).unwrap();
        let syntax = report.vim_syntax.unwrap();
        let ftdetect = report.vim_ftdetect.unwrap();
        assert_eq!(fs::read_to_string(&syntax).unwrap(), VIM_SYNTAX);
        assert_eq!(fs::read_to_string(&ftdetect).unwrap(), VIM_FTDETECT);
        let status = status(&home);
        assert!(status.vim());
        let removed = uninstall(&home).unwrap();
        assert_eq!(removed.removed.len(), 2);
        assert!(!syntax.exists());
        assert!(!ftdetect.exists());
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn strip_block_removes_only_its_markers() {
        let text = format!("before\n{NANO_BEGIN}\ninclude \"x\"\n{NANO_END}\nafter\n");
        let (cleaned, changed) = strip_block(&text);
        assert!(changed);
        assert_eq!(cleaned, "before\nafter\n");
        let (same, changed) = strip_block("before\n");
        assert!(!changed);
        assert_eq!(same, "before\n");
    }
}

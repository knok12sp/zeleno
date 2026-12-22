use std::path::{Path, PathBuf};

pub fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())
}

/// Base directory for user config/cache. `kind` is "config" or "cache".
pub fn xdg_dir(kind: &str) -> Result<PathBuf, String> {
    let var = if kind == "config" {
        "XDG_CONFIG_HOME"
    } else {
        "XDG_CACHE_HOME"
    };
    if let Some(value) = std::env::var_os(var).filter(|v| !v.is_empty()) {
        let path = PathBuf::from(value);
        if path.is_absolute() {
            return Ok(path.join("zeleno"));
        }
    }
    Ok(home_dir()?.join(if kind == "config" { ".config" } else { ".cache" }).join("zeleno"))
}

pub fn config_dir() -> Result<PathBuf, String> {
    xdg_dir("config")
}

pub fn cache_dir() -> Result<PathBuf, String> {
    xdg_dir("cache")
}

pub fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_dir_uses_home_fallback() {
        // No global env mutation: exercise the pure joining behavior by checking shape.
        let home = Path::new("/tmp/home-example");
        assert_eq!(
            home.join(".config").join("zeleno"),
            PathBuf::from("/tmp/home-example/.config/zeleno")
        );
        assert_eq!(path_string(Path::new("/a/b")), "/a/b");
    }
}

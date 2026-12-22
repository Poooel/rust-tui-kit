//! Config files: ~/.config/<program name>.toml or an explicit path, read as TOML.

use std::collections::HashSet;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use thiserror::Error;

use crate::program;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("HOME is not set; cannot locate {0}")]
    MissingHome(String),

    #[error("could not read configuration {path}: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("invalid configuration {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },

    #[error("invalid configuration {path}: {message}")]
    Invalid { path: PathBuf, message: String },
}

/// The explicit path, or ~/.config/<program name>.toml. A binary that a project renames to
/// X-procmon reads ~/.config/X-procmon.toml.
pub fn path(explicit: Option<&Path>) -> Result<PathBuf, ConfigError> {
    if let Some(path) = explicit {
        return Ok(path.to_owned());
    }
    let file_name = file_name();
    let home = env::var_os("HOME").ok_or_else(|| ConfigError::MissingHome(file_name.clone()))?;
    Ok(path_in_home(Path::new(&home), &file_name))
}

/// The config file name of the running program: <program name>.toml.
pub fn file_name() -> String {
    format!("{}.toml", program::name())
}

/// home/.config/file_name.
pub fn path_in_home(home: &Path, file_name: &str) -> PathBuf {
    home.join(".config").join(file_name)
}

/// Reads and parses the config at path. check validates the config and can complete it,
/// for example to resolve paths relative to the config file. Its message becomes
/// ConfigError::Invalid.
pub fn load<T: DeserializeOwned>(
    path: &Path,
    check: impl FnOnce(&mut T, &Path) -> Result<(), String>,
) -> Result<T, ConfigError> {
    let contents = fs::read_to_string(path).map_err(|source| ConfigError::Read {
        path: path.to_owned(),
        source,
    })?;
    parse(&contents, path, check)
}

/// Parses contents as the config at path. See load.
pub fn parse<T: DeserializeOwned>(
    contents: &str,
    path: &Path,
    check: impl FnOnce(&mut T, &Path) -> Result<(), String>,
) -> Result<T, ConfigError> {
    let mut config = toml::from_str::<T>(contents).map_err(|source| ConfigError::Parse {
        path: path.to_owned(),
        source,
    })?;
    check(&mut config, path).map_err(|message| ConfigError::Invalid {
        path: path.to_owned(),
        message,
    })?;
    Ok(config)
}

/// Rejects a value that is empty or only spaces.
pub fn require_value(value: &str, description: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        Err(format!("{description} must not be empty"))
    } else {
        Ok(())
    }
}

/// Checks where a tool searches files on a host: search_root is an absolute directory, and
/// glob matches a base file name.
pub fn check_file_search(host: &str, search_root: &str, glob: &str) -> Result<(), String> {
    for (field, value) in [("search_root", search_root), ("glob", glob)] {
        require_value(value, &format!("{field} for {host}"))?;
        if value.contains('\0') {
            return Err(format!("{field} for {host} must not contain NUL"));
        }
    }
    if !search_root.starts_with('/') {
        return Err(format!("search_root for {host} must be absolute"));
    }
    if glob.contains('/') {
        return Err(format!("glob for {host} must match a base file name"));
    }
    Ok(())
}

/// Checks (name, ssh) pairs: at least one host, names unique and not empty, SSH targets not
/// empty and not starting with "-", no NUL characters.
pub fn check_hosts<'a>(hosts: impl IntoIterator<Item = (&'a str, &'a str)>) -> Result<(), String> {
    let hosts = hosts.into_iter().collect::<Vec<_>>();
    if hosts.is_empty() {
        return Err("configuration must contain at least one host".to_owned());
    }
    let mut names = HashSet::new();
    for (name, ssh) in hosts {
        require_value(name, "host name")?;
        require_value(ssh, &format!("SSH target for {name}"))?;
        if !names.insert(name) {
            return Err(format!("duplicate host name: {name}"));
        }
        if ssh.starts_with('-') {
            return Err(format!("SSH target for {name} must not start with '-'"));
        }
        for (field, value) in [("name", name), ("ssh", ssh)] {
            if value.contains('\0') {
                return Err(format!("{field} for {name} must not contain NUL"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use serde::Deserialize;

    use super::*;

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Config {
        hosts: Vec<Host>,
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Host {
        name: String,
        ssh: String,
    }

    fn check(config: &mut Config, _path: &Path) -> Result<(), String> {
        check_hosts(
            config
                .hosts
                .iter()
                .map(|host| (host.name.as_str(), host.ssh.as_str())),
        )
    }

    fn parsed(contents: &str) -> Result<Config, ConfigError> {
        parse(contents, Path::new("tool.toml"), check)
    }

    #[test]
    fn checks_the_file_search_of_a_host() {
        let check = |root, glob| check_file_search("nas", root, glob);

        assert_eq!(check("/var/log", "*.log"), Ok(()));
        for (root, glob, message) in [
            (" ", "*.log", "search_root for nas must not be empty"),
            ("logs", "*.log", "search_root for nas must be absolute"),
            ("/var/log", "", "glob for nas must not be empty"),
            (
                "/var/log",
                "a/*",
                "glob for nas must match a base file name",
            ),
            ("/var/log", "a\0", "glob for nas must not contain NUL"),
        ] {
            assert_eq!(check(root, glob), Err(message.to_owned()));
        }
    }

    #[test]
    fn uses_the_explicit_path_or_the_config_folder() {
        assert_eq!(
            path(Some(Path::new("custom.toml"))).unwrap(),
            PathBuf::from("custom.toml")
        );
        assert_eq!(
            path_in_home(Path::new("/home/user"), "tool.toml"),
            PathBuf::from("/home/user/.config/tool.toml")
        );
    }

    #[test]
    fn names_the_config_file_after_the_program() {
        assert_eq!(file_name(), format!("{}.toml", program::name()));
        assert!(!program::name().is_empty());
    }

    #[test]
    fn parses_a_valid_config() {
        let config = parsed("[[hosts]]\nname = \"nas\"\nssh = \"user@nas\"\n").unwrap();

        assert_eq!(config.hosts[0].name, "nas");
        assert_eq!(config.hosts[0].ssh, "user@nas");
    }

    #[test]
    fn reports_the_path_with_each_error() {
        let unknown = parsed("[[hosts]]\nname = \"a\"\nssh = \"a\"\nport = 22\n").unwrap_err();
        let invalid = parsed("hosts = []\n").unwrap_err();
        let missing = load::<Config>(Path::new("/nonexistent/tool.toml"), check).unwrap_err();

        assert!(
            unknown
                .to_string()
                .starts_with("invalid configuration tool.toml: ")
        );
        assert_eq!(
            invalid.to_string(),
            "invalid configuration tool.toml: configuration must contain at least one host"
        );
        assert!(
            missing
                .to_string()
                .starts_with("could not read configuration /nonexistent/tool.toml: ")
        );
    }

    #[test]
    fn rejects_bad_hosts() {
        let error = |hosts: &[(&str, &str)]| check_hosts(hosts.iter().copied()).unwrap_err();

        assert_eq!(error(&[(" ", "a")]), "host name must not be empty");
        assert_eq!(error(&[("a", "")]), "SSH target for a must not be empty");
        assert_eq!(error(&[("a", "x"), ("a", "y")]), "duplicate host name: a");
        assert_eq!(
            error(&[("a", "-oProxyCommand=x")]),
            "SSH target for a must not start with '-'"
        );
        assert_eq!(error(&[("a", "x\0")]), "ssh for a must not contain NUL");
    }
}

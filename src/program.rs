//! The name of the running program.

use std::env;
use std::ffi::OsString;
use std::path::Path;

/// The file name that started the program, as "X-procmon" for /opt/tools/X-procmon. Each
/// project renames the binaries, so a tool shows this name and never a fixed one. It is
/// empty when the program was started without a name.
pub fn name() -> String {
    file_name(env::args_os().next())
}

fn file_name(first_argument: Option<OsString>) -> String {
    first_argument
        .as_deref()
        .and_then(|path| Path::new(path).file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_the_file_name_of_the_first_argument() {
        assert_eq!(file_name(Some("/opt/tools/X-procmon".into())), "X-procmon");
        assert_eq!(file_name(Some("X-procmon".into())), "X-procmon");
        assert_eq!(file_name(None), "");
    }
}

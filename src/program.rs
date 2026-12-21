//! The name of the running program.

use std::env;
use std::ffi::OsString;
use std::path::Path;

use clap::{Command, Parser};

/// The file name that started the program, as "X-procmon" for /opt/tools/X-procmon. Each
/// project renames the binaries, so a tool shows this name and never a fixed one. It is
/// empty when the program was started without a name.
pub fn name() -> String {
    file_name(env::args_os().next())
}

/// Parses the command line like Parser::parse, but --version shows the program name in place
/// of the package name.
pub fn parse<P: Parser>() -> P {
    let mut matches = named::<P>(name()).get_matches();
    P::from_arg_matches_mut(&mut matches)
        .unwrap_or_else(|error| error.format(&mut named::<P>(name())).exit())
}

fn named<P: Parser>(name: String) -> Command {
    P::command().name(name)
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

    #[derive(Parser)]
    #[command(version)]
    struct Cli {}

    #[test]
    fn takes_the_file_name_of_the_first_argument() {
        assert_eq!(file_name(Some("/opt/tools/X-procmon".into())), "X-procmon");
        assert_eq!(file_name(Some("X-procmon".into())), "X-procmon");
        assert_eq!(file_name(None), "");
    }

    #[test]
    fn shows_the_program_name_in_the_version() {
        assert_eq!(
            named::<Cli>("X-procmon".to_owned()).render_version(),
            format!("X-procmon {}\n", env!("CARGO_PKG_VERSION"))
        );
    }
}

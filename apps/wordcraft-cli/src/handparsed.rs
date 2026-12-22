//! What this edition's hand-parsed subcommands share: `pdf`, `redhead` and `update` read their own
//! argument lists (each has its own shape and its own `--help`, so clap only carries them through,
//! see `args::HandArgs`), and they still report through [`Failure`] rather than
//! [`CliError`](crate::error::CliError), because their text is their own. `commands` maps one to
//! the other in one place.

use std::fmt;

/// Why a hand-parsed subcommand stopped early.
#[derive(Debug, PartialEq)]
pub(crate) enum Failure {
    /// A real error, reported on stderr with a failing exit status.
    Error(String),
    /// Whoever read stdout closed it (`wordcraft-cli pdf … | head`): there is nobody left to write
    /// to, so stop quietly and exit 0 like other command-line tools.
    StdoutClosed,
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Failure::Error(e) => f.write_str(e),
            Failure::StdoutClosed => f.write_str("stdout closed"),
        }
    }
}

impl From<String> for Failure {
    fn from(e: String) -> Self {
        Failure::Error(e)
    }
}

impl From<&str> for Failure {
    fn from(e: &str) -> Self {
        Failure::Error(e.into())
    }
}

impl From<std::io::Error> for Failure {
    fn from(e: std::io::Error) -> Self {
        if e.kind() == std::io::ErrorKind::BrokenPipe { Failure::StdoutClosed } else { Failure::Error(e.to_string()) }
    }
}

/// The error a hand-parsed subcommand gives when a required path is not there. Each of them prints
/// its own `--help` for the rest, so this says only what went wrong.
pub(crate) fn missing_argument() -> Failure {
    "missing argument".to_owned().into()
}

/// The value after `name` in a hand-parsed argument list.
pub(crate) fn arg_value(args: &[String], name: &str) -> Option<String> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned()
}

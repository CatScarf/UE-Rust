use std::path::PathBuf;

#[path = "../System/Audit.rs"]
pub mod audit;
#[path = "BuildMode.rs"]
mod build;
#[path = "DumpDiff.rs"]
mod dump_diff;
#[path = "TestMode.rs"]
pub mod test_mode;
#[path = "VisualDiff.rs"]
pub mod visual;

#[path = "QueryMode.rs"]
mod query;

pub type Outcome<T> = Result<T, String>;

const USAGE: &str = "Release is the default for builds, launches, tests and verification.\ncargo ubt build [--debug|--release] [--target all|editor|runtime]
cargo ubt test [--unit|--integration|--visual [PROJECT]]\ncargo ubt test --performance [PROJECT [REFERENCE_GPU_MS]]
cargo ubt verify
cargo ubt launch editor|runtime [--debug|--release] [-- ARGS...]
cargo ubt dump-diff LEFT_DIR RIGHT_DIR [RESOURCE] [--viewport X,Y,WIDTH,HEIGHT] [--output DIRECTORY]
cargo ubt visual-diff REFERENCE.png ACTUAL.png [DIFF.png] [--regions NAME:X0,Y0,X1,Y1 ...]
cargo ubt inspect PROJECT.uproject --play-input KEY VALUE [KEY VALUE ...]
cargo ubt inspect PROJECT.uproject --keys CONTEXT KEY VALUE [KEY VALUE ...]
cargo ubt inspect PACKAGE --bytecode FUNCTION
cargo ubt inspect PACKAGE --rigvm
cargo ubt inspect PACKAGE --keys CONTEXT KEY VALUE [KEY VALUE ...]
cargo ubt inspect PACKAGE --input ACTION EVENT VALUE [ACTION EVENT VALUE ...]
cargo ubt inspect PACKAGE --invoke FUNCTION [ARGS...]
cargo ubt inspect PACKAGE --properties|--payloads|--material|--blueprint
cargo ubt inspect FILE.locres [--text LABEL]
cargo ubt inspect CONTENT --world /Game/Map
cargo ubt inspect PATH [--save-as PATH [--description TEXT|--startup-map PATH|--access private|public]]
cargo ubt fmt";

#[derive(Debug, PartialEq)]
pub enum Mode {
    Build {
        target: Target,
        release: bool,
    },
    Test(Suite),
    Performance(Vec<String>),
    ProjectVisual(String),
    Launch {
        target: Target,
        release: bool,
        args: Vec<String>,
    },
    Visual(Vec<String>),
    DumpDiff(Vec<String>),
    Inspect(Vec<String>),
    Verify,
    Format,
    Help,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Suite {
    Fast,
    Unit,
    Integration,
    Performance,
    Visual,
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Target {
    All,
    Editor,
    Runtime,
}

impl Target {
    /// Resolve a logical target without accepting arbitrary Cargo switches.
    fn parse(value: &str) -> Outcome<Self> {
        match value {
            "editor" => Ok(Self::Editor),
            "runtime" => Ok(Self::Runtime),
            "all" => Ok(Self::All),
            _ => Err(format!("Unknown target {value}")),
        }
    }
}

impl Mode {
    /// Validate a complete command line before starting Cargo or reading files.
    pub fn parse(args: &[String]) -> Outcome<Self> {
        let words: Vec<_> = args.iter().map(String::as_str).collect();
        match words.as_slice() {
            [] | ["--help" | "-h" | "help"] => Ok(Self::Help),
            ["build", options @ ..] => {
                Self::build_options(options).map_err(|e| format!("Invalid build options: {e}"))
            }
            ["test"] => Ok(Self::Test(Suite::Fast)),
            ["test", "--unit"] => Ok(Self::Test(Suite::Unit)),
            ["test", "--integration"] => Ok(Self::Test(Suite::Integration)),
            ["test", "--performance", rest @ ..] if rest.len() <= 2 => {
                Ok(Self::Performance(args[2..].to_vec()))
            }
            ["test", "--visual"] => Ok(Self::Test(Suite::Visual)),
            ["test", "--visual", path] => Ok(Self::ProjectVisual((*path).to_owned())),
            [
                "inspect",
                _,
                "--properties" | "--payloads" | "--material" | "--blueprint" | "--rigvm",
            ]
            | ["inspect", _, "--play-input", _, _, ..]
            | ["inspect", _, "--input" | "--keys", _, _, _, ..]
            | ["inspect", _, "--invoke", _, ..]
            | ["inspect", _, "--world" | "--text" | "--bytecode", _]
            | ["inspect", _]
            | ["inspect", _, "--save-as", _]
            | [
                "inspect",
                _,
                "--save-as",
                _,
                "--description" | "--startup-map",
                _,
            ]
            | [
                "inspect",
                _,
                "--save-as",
                _,
                "--access",
                "private" | "public",
            ] => Ok(Self::Inspect(args[1..].to_vec())),
            ["verify"] => Ok(Self::Verify),
            ["fmt"] => Ok(Self::Format),
            ["dump-diff", _, _, "--viewport", _]
            | ["dump-diff", _, _, "SlateOutputTexture", "--viewport", _]
            | ["dump-diff", _, _, "--viewport", _, "--output", _]
            | [
                "dump-diff",
                _,
                _,
                "SlateOutputTexture",
                "--viewport",
                _,
                "--output",
                _,
            ]
            | ["dump-diff", _, _]
            | ["dump-diff", _, _, _]
            | ["dump-diff", _, _, "--output", _]
            | ["dump-diff", _, _, _, "--output", _] => Ok(Self::DumpDiff(args[1..].to_vec())),
            ["visual-diff", _, _, "--regions"] | ["visual-diff", _, _, _, "--regions"] => {
                Err("Expected at least one region".into())
            }
            ["visual-diff", _, _]
            | ["visual-diff", _, _, _]
            | ["visual-diff", _, _, "--regions", _, ..]
            | ["visual-diff", _, _, _, "--regions", _, ..] => Ok(Self::Visual(args[1..].to_vec())),
            ["launch", name, options @ ..] => {
                let target =
                    Target::parse(name).map_err(|e| format!("Invalid launch target: {e}"))?;
                let (release, tail) = match options {
                    ["--debug", tail @ ..] => (false, tail),
                    ["--release", tail @ ..] => (true, tail),
                    _ => (true, options),
                };
                let args = match tail {
                    [] => Vec::new(),
                    ["--", rest @ ..] => rest.iter().map(|s| s.to_string()).collect(),
                    _ => return Err(format!("Expected -- before application arguments\n{USAGE}")),
                };
                if target == Target::All {
                    return Err("Launch requires one executable".into());
                }
                Ok(Self::Launch {
                    target,
                    release,
                    args,
                })
            }
            _ => Err(format!("Invalid command: {}\n{USAGE}", args.join(" "))),
        }
    }

    /// Accept each build option once in either order.
    fn build_options(mut words: &[&str]) -> Outcome<Self> {
        let mut profile = None;
        let mut target = None;
        while !words.is_empty() {
            words = match words {
                [flag @ ("--debug" | "--release"), rest @ ..] if profile.is_none() => {
                    profile = Some(*flag == "--release");
                    rest
                }
                ["--target", name, rest @ ..] if target.is_none() => {
                    target =
                        Some(Target::parse(name).map_err(|e| format!("Invalid --target: {e}"))?);
                    rest
                }
                _ => return Err(format!("Unexpected or incomplete option {}", words[0])),
            };
        }
        Ok(Self::Build {
            target: target.unwrap_or(Target::All),
            release: profile.unwrap_or(true),
        })
    }

    /// Dispatch only validated operations to workspace tools.
    pub fn run(self) -> Outcome<()> {
        match self {
            Self::Help => {
                println!("{USAGE}");
                Ok(())
            }
            Self::Build { target, release } => build::compile(target, release),
            Self::Test(suite) => test_mode::run(suite),
            Self::Performance(args) => test_mode::execute(Suite::Performance, &args),
            Self::ProjectVisual(path) => test_mode::execute(Suite::Visual, &[path]),
            Self::Inspect(args) => query::inspect(&args),
            Self::Verify => build::verify(),
            Self::Format => build::cargo(&["fmt", "--all"]),
            Self::Launch {
                target,
                release,
                args,
            } => build::launch(target, release, &args),
            Self::DumpDiff(paths) => dump_diff::compare(&paths),
            Self::Visual(paths) => visual::compare(&paths),
        }
    }
}

/// Locate the checkout independently of the invoking working directory.
pub fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../../..")
}

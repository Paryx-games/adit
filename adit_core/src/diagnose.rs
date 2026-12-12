//! Turns what a server printed before it failed into a plain reason, and a fix where there is one.

use crate::config::Server;
use crate::core::Core;
use regex::Regex;
use serde::Serialize;
use std::sync::LazyLock;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Problem {
    pub title: String,
    pub detail: String,
    pub fix: Option<Fix>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Fix {
    Memory {
        mb: u32,
    },
    Java {
        major: u32,
    },
    Port {
        port: u16,
    },
    Install {
        projects: Vec<String>,
    },
    Disable {
        file: String,
    },
    Eula,
    Backups,
    /// Opens the server's script to be changed by hand.
    Script {
        file: String,
    },
}

/// The batch file a script server runs.
pub struct Batch {
    /// Where it is inside the server folder.
    pub file: String,
    /// Whether it uses `start`, which puts programs in windows of their own.
    pub opens_windows: bool,
}

/// Windows' `timeout` wants a keyboard and gives up when input is piped, as a server's is here.
fn timeout_problem(log: &str, batch: Option<&Batch>) -> Option<Problem> {
    if !log.contains("Input redirection is not supported") {
        return None;
    }
    let mut detail = String::from(
        "The `timeout` command needs a keyboard, which Adit does not give a script. To wait 5 seconds, use `ping -n 6 127.0.0.1 >nul` instead.",
    );
    if batch.is_some_and(|b| b.opens_windows) {
        detail.push_str(
            " It also uses `start`, which opens programs in their own windows where Adit cannot see or stop them. Run the server on its own line instead.",
        );
    }
    problem(
        "timeout does not work in this script",
        detail,
        batch.map(|b| Fix::Script {
            file: b.file.clone(),
        }),
    )
}

fn batch(dir: &std::path::Path, command: &str) -> Option<Batch> {
    let path = dir.join(command.trim().trim_matches('"'));
    let kind = path.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(kind.as_str(), "bat" | "cmd") {
        return None;
    }
    // only one the Files page can open
    let inside = path.strip_prefix(dir).ok()?;
    if inside
        .components()
        .any(|c| !matches!(c, std::path::Component::Normal(_)))
    {
        return None;
    }
    let text = std::fs::read(&path).ok()?;
    let opens_windows = String::from_utf8_lossy(&text).lines().any(|line| {
        let first = line.trim_start().trim_start_matches('@').split_whitespace();
        first
            .into_iter()
            .next()
            .is_some_and(|word| word.eq_ignore_ascii_case("start"))
    });
    Some(Batch {
        file: inside.to_str()?.replace('\\', "/"),
        opens_windows,
    })
}

pub struct Context<'a> {
    pub memory_mb: u32,
    pub total_mb: u32,
    pub java_major: u32,
    pub free_port: Option<u16>,
    /// The file in the mods folder that holds the mod with this id.
    pub find_mod: &'a dyn Fn(&str) -> Option<String>,
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static CLASS_VERSION: LazyLock<Regex> = LazyLock::new(|| re(r"class file version (\d+)"));
static NEEDS_JAVA: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"requires (?:running the server with )?Java (\d+)|requires version (\d+) or later of [^\n]*\(java\)",
    )
});
static MISSING: LazyLock<[Regex; 5]> = LazyLock::new(|| {
    [
        // Fabric and Quilt
        re(r"requires [^\n]*? of (?:mod )?(?:'[^']*' \()?([A-Za-z0-9_\-]+)\)?, which is missing"),
        // Forge
        re(r"Mod ID: '([A-Za-z0-9_\-]+)'[^\n]*Actual version: '\[MISSING\]'"),
        // NeoForge
        re(r"Currently, ([A-Za-z0-9_\-]+) is not installed"),
        // Bukkit and Paper
        re(r"Unknown/missing dependency(?: plugins)?: \[([^\]\n]+)\]"),
        re(r"UnknownDependencyException: Unknown dependency:? ([A-Za-z0-9_\-]+)"),
    ]
});
static BLAMED: LazyLock<[Regex; 4]> = LazyLock::new(|| {
    [
        re(r"Mixin apply for mod ([A-Za-z0-9_\-]+) failed"),
        re(r"from mod ([A-Za-z0-9_\-]+)\][^\n]*(?:failed|FAILED)"),
        re(r"provided by '([A-Za-z0-9_\-]+)'"),
        re(r"Failed to create mod instance\. ModI[Dd]: ([A-Za-z0-9_\-]+)"),
    ]
});

/// Things a mod can ask for that are not mods to install.
const BUILT_IN: [&str; 7] = [
    "minecraft",
    "java",
    "fabricloader",
    "fabric-loader",
    "forge",
    "neoforge",
    "quilt_loader",
];

/// Where the id a mod asks for is not what the project is called on Modrinth.
fn project_for(id: &str) -> String {
    let id = id.trim().to_ascii_lowercase();
    match id.as_str() {
        "fabric" => "fabric-api",
        "architectury" => "architectury-api",
        "cloth_config" | "cloth-config2" => "cloth-config",
        "geckolib3" => "geckolib",
        "yet_another_config_lib_v3" | "yet_another_config_lib" => "yacl",
        "forgeconfigapiport" => "forge-config-api-port",
        "kotlinforforge" => "kotlin-for-forge",
        "bookshelf" => "bookshelf-lib",
        other => other,
    }
    .to_string()
}

fn missing(log: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for pattern in MISSING.iter() {
        for found in pattern.captures_iter(log) {
            for name in found[1].split(',') {
                let name = name.trim();
                if name.is_empty() || BUILT_IN.contains(&name.to_ascii_lowercase().as_str()) {
                    continue;
                }
                let project = project_for(name);
                if !out.contains(&project) {
                    out.push(project);
                }
            }
        }
    }
    out
}

fn missing_problem(log: &str) -> Option<Problem> {
    let projects = missing(log);
    if projects.is_empty() {
        return None;
    }
    Some(Problem {
        title: "Something it needs is missing".into(),
        detail: format!("Not installed: {}.", projects.join(", ")),
        fix: Some(Fix::Install { projects }),
    })
}

fn problem(title: &str, detail: impl Into<String>, fix: Option<Fix>) -> Option<Problem> {
    Some(Problem {
        title: title.into(),
        detail: detail.into(),
        fix,
    })
}

fn gigabytes(mb: u32) -> String {
    let gb = f64::from(mb) / 1024.0;
    if mb.is_multiple_of(1024) {
        format!("{gb:.0} GB")
    } else {
        format!("{gb:.1} GB")
    }
}

pub fn diagnose(log: &str, cx: &Context) -> Option<Problem> {
    let has = |needle: &str| log.contains(needle);
    if let Some(found) = timeout_problem(log, None) {
        return Some(found);
    }
    // what Windows and other programs are left with
    let spare = cx.total_mb.saturating_sub(2048);

    if has("You need to agree to the EULA") || has("EULA has not been accepted") {
        return problem(
            "The Minecraft EULA is not accepted",
            "Minecraft will not run until you agree to its licence.",
            Some(Fix::Eula),
        );
    }

    let java = CLASS_VERSION
        .captures(log)
        .and_then(|c| c[1].parse::<u32>().ok())
        .and_then(|v| v.checked_sub(44))
        .or_else(|| {
            let c = NEEDS_JAVA.captures(log)?;
            c.get(1).or_else(|| c.get(2))?.as_str().parse().ok()
        })
        // old Forge only runs on Java 8
        .or_else(|| has("cannot be cast to class java.net.URLClassLoader").then_some(8));
    if let Some(major) = java.filter(|m| *m != cx.java_major) {
        return problem(
            "Wrong Java version",
            format!("This needs Java {major}. Adit can get it."),
            Some(Fix::Java { major }),
        );
    }

    if has("Could not reserve enough space") || has("Invalid maximum heap size") {
        let mb = (cx.memory_mb / 3 * 2).min(spare) / 512 * 512;
        let fix = (mb >= 1024 && mb < cx.memory_mb).then_some(Fix::Memory { mb });
        return problem(
            "Too much memory asked for",
            format!(
                "The computer could not set aside {}.",
                gigabytes(cx.memory_mb)
            ),
            fix,
        );
    }

    if has("java.lang.OutOfMemoryError") {
        let mb = (cx.memory_mb + (cx.memory_mb / 2).max(1024)).min(spare) / 512 * 512;
        return if mb > cx.memory_mb {
            problem(
                "It ran out of memory",
                format!(
                    "It had {}. Giving it {} should help.",
                    gigabytes(cx.memory_mb),
                    gigabytes(mb)
                ),
                Some(Fix::Memory { mb }),
            )
        } else {
            problem(
                "It ran out of memory",
                "This computer has no more to spare. Remove some mods or lower the view distance.",
                None,
            )
        };
    }

    if has("FAILED TO BIND TO PORT")
        || has("Address already in use")
        || has("is already in use. Stop whatever")
    {
        return problem(
            "Its port is taken",
            "Another program, often another server, is using the same port.",
            cx.free_port.map(|port| Fix::Port { port }),
        );
    }

    if has("DirectoryLock$LockException") || has("session.lock: already locked") {
        return problem(
            "The world is already open",
            "Another copy of this server is still running. Close it, then start again.",
            None,
        );
    }

    if let Some(found) = missing_problem(log) {
        return Some(found);
    }

    let blamed = BLAMED
        .iter()
        .filter_map(|p| p.captures(log))
        .map(|c| c[1].to_string())
        .find(|id| !BUILT_IN.contains(&id.as_str()));
    let client_only = has("invalid dist DEDICATED_SERVER") || has("in environment type SERVER");
    if client_only || blamed.is_some() {
        let file = blamed.as_deref().and_then(|id| (cx.find_mod)(id));
        let name = blamed.unwrap_or_else(|| "A mod".into());
        let detail = if client_only {
            format!("{name} is made for the game, not for a server.")
        } else {
            format!("{name} failed while the server was loading it.")
        };
        return problem(
            "A mod stopped the server",
            detail,
            file.map(|file| Fix::Disable { file }),
        );
    }

    if has("Failed to load level") || has("Exception reading ") && has("level.dat") {
        return problem(
            "The world could not be loaded",
            "It may be damaged. A backup can bring it back.",
            Some(Fix::Backups),
        );
    }
    environment_problem(log)
}

static BROKEN_PLUGIN: LazyLock<Regex> =
    LazyLock::new(|| re(r"Could not load '(?:plugins[/\\])?([^'\n]+\.jar)'"));

/// Failures that come from the computer or from one file, not from how the server is set up.
fn environment_problem(log: &str) -> Option<Problem> {
    let has = |needle: &str| log.contains(needle);
    if has("There is not enough space on the disk") || has("No space left on device") {
        return problem(
            "The disk is full",
            "There is no room left to save the world. Free some space, or move the server to another drive, then start again.",
            None,
        );
    }
    if has("Unable to access jarfile") || has("Invalid or corrupt jarfile") {
        return problem(
            "The server file is missing or damaged",
            "Its jar could not be opened. Reinstall the server software in Options, or check the Files page.",
            None,
        );
    }
    if has("AccessDeniedException")
        || has("Access is denied")
        || has("being used by another process")
    {
        return problem(
            "Windows would not let it use a file",
            "Another program, often antivirus or a backup tool, is holding a file in the server folder. Close it or exclude the folder, then try again.",
            None,
        );
    }
    if has("Unsupported API version") {
        return problem(
            "A plugin is too new for this server",
            "Its plugin.yml asks for a newer Minecraft version than this server runs. Update the server, or use an older release of the plugin.",
            None,
        );
    }
    if let Some(found) = BROKEN_PLUGIN.captures(log) {
        return problem(
            "A plugin could not be loaded",
            format!(
                "{} is damaged or not a plugin. Remove it from the Plugins page.",
                &found[1]
            ),
            None,
        );
    }
    if has("Failed to load properties from file") || has("Failed to parse server.properties") {
        return problem(
            "server.properties is not valid",
            "A line in it could not be read. Fix it in Options, or delete the file to start again with the defaults.",
            None,
        );
    }
    None
}

/// The file in the mods folder that says it is this mod.
fn find_mod(server: &Server, id: &str) -> Option<String> {
    std::fs::read_dir(server.dir.join("mods"))
        .ok()?
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "jar"))
        .find(|e| crate::discover::mod_ids(&e.path()).iter().any(|m| m == id))
        .and_then(|e| e.file_name().into_string().ok())
}

/// Reads what this run printed. `running` keeps to problems a server can run with.
pub fn check(core: &Core, id: &str, running: bool) -> Option<Problem> {
    let server = core.server(id).ok()?;
    let log = core.live(id, |l| {
        let since = l.run_seq;
        l.console
            .iter()
            // what Adit says is only there for the launch checks, which are errors
            .filter(|line| line.seq > since && (line.level != "you"))
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    });
    // nothing else Adit can fix applies to a command it knows nothing about
    if server.external() {
        let batch = batch(&server.dir, &server.command);
        return timeout_problem(&log, batch.as_ref()).filter(|_| !running);
    }
    if running {
        return missing_problem(&log);
    }
    let total_mb = {
        let mut system = sysinfo::System::new();
        system.refresh_memory();
        (system.total_memory() / 1_048_576) as u32
    };
    diagnose(
        &log,
        &Context {
            memory_mb: server.memory_mb,
            total_mb,
            java_major: server.java_major,
            free_port: crate::api::suggest_port(core).ok(),
            find_mod: &|mod_id| find_mod(&server, mod_id),
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(log: &str) -> Option<Problem> {
        diagnose(
            log,
            &Context {
                memory_mb: 4096,
                total_mb: 16384,
                java_major: 17,
                free_port: Some(25566),
                find_mod: &|id| (id == "sodium").then(|| "sodium-0.5.jar".to_string()),
            },
        )
    }

    fn fix(log: &str) -> Option<Fix> {
        run(log).and_then(|p| p.fix)
    }

    #[test]
    fn an_ordinary_log_has_no_problem() {
        assert_eq!(run("[12:00:00] [Server thread/INFO]: Done (3.2s)!"), None);
    }

    #[test]
    fn memory() {
        assert_eq!(
            fix("java.lang.OutOfMemoryError: Java heap space"),
            Some(Fix::Memory { mb: 6144 })
        );
        assert_eq!(
            fix("Error occurred during initialization of VM\nCould not reserve enough space for 4194304KB object heap"),
            Some(Fix::Memory { mb: 2560 })
        );
    }

    #[test]
    fn java_version() {
        assert_eq!(
            fix("UnsupportedClassVersionError: x has been compiled by a more recent version of the Java Runtime (class file version 65.0)"),
            Some(Fix::Java { major: 21 })
        );
        assert_eq!(
            fix("Minecraft 1.20.5 requires running the server with Java 21 or above."),
            Some(Fix::Java { major: 21 })
        );
    }

    #[test]
    fn port_and_eula() {
        assert_eq!(
            fix("**** FAILED TO BIND TO PORT!"),
            Some(Fix::Port { port: 25566 })
        );
        assert_eq!(
            fix("You need to agree to the EULA in order to run the server."),
            Some(Fix::Eula)
        );
    }

    #[test]
    fn missing_dependencies() {
        let one = |project: &str| {
            Some(Fix::Install {
                projects: vec![project.to_string()],
            })
        };
        assert_eq!(
            fix("- Mod 'Sodium Extra' (sodium-extra) 0.5 requires any version of fabric, which is missing!"),
            one("fabric-api")
        );
        assert_eq!(
            fix("- Mod 'A' (a) 1 requires version 11 or later of mod 'Cloth' (cloth-config), which is missing!"),
            one("cloth-config")
        );
        assert_eq!(
            fix("\tMod ID: 'geckolib', Requested by: 'x', Expected range: '[4,)', Actual version: '[MISSING]'"),
            one("geckolib")
        );
        assert_eq!(
            fix("Mod x requires architectury 9 or above\nCurrently, architectury is not installed"),
            one("architectury-api")
        );
        assert_eq!(
            fix("UnknownDependencyException: Unknown/missing dependency plugins: [Vault, LuckPerms]. Please download"),
            Some(Fix::Install {
                projects: vec!["vault".into(), "luckperms".into()]
            })
        );
    }

    #[test]
    fn a_script_that_waits_with_timeout() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("start.bat"),
            "@echo off\r\nstart \"Test\" cmd /k java -jar server.jar\r\ntimeout /t 2 >nul\r\nexit\r\n",
        )
        .unwrap();
        let log = "ERROR: Input redirection is not supported, exiting the process immediately.";
        let found = timeout_problem(log, batch(dir.path(), "start.bat").as_ref()).unwrap();
        assert_eq!(
            found.fix,
            Some(Fix::Script {
                file: "start.bat".into()
            })
        );
        assert!(found.detail.contains("their own windows"));

        // one outside the server folder cannot be opened from Adit
        assert!(batch(dir.path(), "..\\start.bat").is_none());
        assert_eq!(run(log).unwrap().fix, None);
    }

    #[test]
    fn problems_with_the_computer_or_a_file() {
        let title = |log: &str| run(log).map(|p| p.title);
        assert_eq!(
            title("java.io.IOException: There is not enough space on the disk"),
            Some("The disk is full".into())
        );
        assert_eq!(
            title("Error: Unable to access jarfile server.jar"),
            Some("The server file is missing or damaged".into())
        );
        assert_eq!(
            title("java.nio.file.AccessDeniedException: world\\session.lock"),
            Some("Windows would not let it use a file".into())
        );
        assert_eq!(
            title("Could not load 'plugins/Broken.jar' in folder 'plugins'"),
            Some("A plugin could not be loaded".into())
        );
        assert!(run("Could not load 'plugins/Broken.jar'")
            .unwrap()
            .detail
            .contains("Broken.jar"));
        assert_eq!(
            title("Unsupported API version 1.30"),
            Some("A plugin is too new for this server".into())
        );
        assert_eq!(
            title("Failed to load properties from file: server.properties"),
            Some("server.properties is not valid".into())
        );
        assert_eq!(fix("No space left on device"), None);
    }

    #[test]
    fn a_broken_mod() {
        assert_eq!(
            fix("Cannot load class net.minecraft.client.Minecraft in environment type SERVER\nMixin apply for mod sodium failed"),
            Some(Fix::Disable {
                file: "sodium-0.5.jar".into()
            })
        );
        let unknown = run(
            "Attempted to load class net/minecraft/client/Screen for invalid dist DEDICATED_SERVER",
        )
        .unwrap();
        assert_eq!(unknown.fix, None);
    }
}

//! Developer tests: the next server start can be made to fail in a chosen way. Nothing about the
//! server is changed and nothing of it is run.

use serde::Serialize;

#[derive(Serialize)]
pub struct Fault {
    pub id: &'static str,
    pub group: &'static str,
    pub label: &'static str,
}

const fn fault(id: &'static str, group: &'static str, label: &'static str) -> Fault {
    Fault { id, group, label }
}

const REFUSED: &str = "Will not start";
const FAILED: &str = "Fails while starting";
const LATER: &str = "Goes wrong later";

pub const ALL: &[Fault] = &[
    fault("not_installed", REFUSED, "Not finished installing"),
    fault("folder_missing", REFUSED, "Server folder missing"),
    fault("jar_missing", REFUSED, "Server jar missing"),
    fault("eula_unaccepted", REFUSED, "EULA not accepted"),
    fault("port_in_use", REFUSED, "Port already in use"),
    fault("java_path", REFUSED, "Chosen Java does not exist"),
    fault("java_download", REFUSED, "Java download fails"),
    fault("java_start", REFUSED, "Java cannot be started"),
    fault("command_start", REFUSED, "Command cannot be run"),
    fault("rcon_port", REFUSED, "No free port for monitoring"),
    fault("busy", REFUSED, "Another task is running"),
    fault("already_running", REFUSED, "Already running"),
    fault("heap", FAILED, "Too much memory asked for"),
    fault("out_of_memory", FAILED, "Runs out of memory"),
    fault("wrong_java", FAILED, "Wrong Java version"),
    fault("bind", FAILED, "Port taken by another program"),
    fault("world_open", FAILED, "World already open"),
    fault("missing_mod", FAILED, "A needed mod is missing"),
    fault("bad_mod", FAILED, "A mod stops the server"),
    fault("client_mod", FAILED, "A client-only mod"),
    fault("bad_world", FAILED, "World cannot be loaded"),
    fault("script_timeout", FAILED, "A script uses timeout"),
    fault("disk_full", FAILED, "The disk is full"),
    fault("bad_jar", FAILED, "Server jar damaged"),
    fault("file_locked", FAILED, "A file is locked by another program"),
    fault("bad_plugin", FAILED, "A plugin cannot be loaded"),
    fault("new_plugin", FAILED, "A plugin is too new"),
    fault("bad_properties", FAILED, "server.properties is invalid"),
    fault("unknown", FAILED, "Exits for no known reason"),
    fault("crash", LATER, "Crashes after starting"),
    fault("gave_up", LATER, "Crashes until restarting is given up"),
    fault("missing_plugin", LATER, "Starts without a plugin it needs"),
    fault(
        "stop_timeout",
        LATER,
        "Ignores Stop (press Stop once online)",
    ),
];

pub fn known(id: &str) -> Option<&'static str> {
    ALL.iter().find(|f| f.id == id).map(|f| f.id)
}

/// Why Adit would refuse to start, for the faults that stop it before anything runs.
pub fn refusal(id: &str, port: u16) -> Option<String> {
    Some(match id {
        "not_installed" => "This server has not finished installing".into(),
        "folder_missing" => "The server folder is missing: C:\\Test\\server".into(),
        "jar_missing" => "server.jar is missing from the server folder".into(),
        "eula_unaccepted" => "The Minecraft EULA has not been accepted for this server".into(),
        "port_in_use" => format!(
            "Port {port} is already in use. Stop whatever is using it or change the port in Options."
        ),
        "java_path" => "The Java path set in Options does not exist".into(),
        "java_download" => "Could not download Java: the connection was reset".into(),
        "java_start" => "Could not start Java: The system cannot find the file specified.".into(),
        "command_start" => {
            "Could not run the command: The system cannot find the file specified.".into()
        }
        "rcon_port" => "No free port for RCON".into(),
        "busy" => "Wait for \"Backing up\" to finish first".into(),
        "already_running" => "The server is already running".into(),
        _ => return None,
    })
}

/// What a server would print before the failure, so that Adit reads it as it would a real one.
pub fn output(id: &str, java_major: u32) -> Vec<String> {
    let error = |text: &str| format!("[12:00:00] [Server thread/ERROR]: {text}");
    match id {
        "heap" => vec![
            "Error occurred during initialization of VM".into(),
            "Could not reserve enough space for 33554432KB object heap".into(),
        ],
        "out_of_memory" => vec![error("java.lang.OutOfMemoryError: Java heap space")],
        // class files are numbered from Java's version plus 44
        "wrong_java" => vec![error(&format!(
            "java.lang.UnsupportedClassVersionError: compiled by a more recent version of the Java Runtime (class file version {})",
            java_major + 48
        ))],
        "bind" => vec![error("**** FAILED TO BIND TO PORT!")],
        "world_open" => vec![error("world/session.lock: already locked (possibly by other Minecraft instance?)")],
        "missing_mod" => vec![error(
            "Mod 'Test Mod' (testmod) 1.0 requires any version of fabric-api, which is missing!",
        )],
        "bad_mod" => vec![error("Mixin apply for mod testmod failed")],
        "client_mod" => vec![error(
            "Attempted to load class net/minecraft/client/Minecraft for invalid dist DEDICATED_SERVER",
        )],
        "bad_world" => vec![error("Failed to load level")],
        "script_timeout" => vec![
            "ERROR: Input redirection is not supported, exiting the process immediately.".into(),
        ],
        "disk_full" => vec![error(
            "java.io.IOException: There is not enough space on the disk",
        )],
        "bad_jar" => vec!["Error: Unable to access jarfile server.jar".into()],
        "file_locked" => vec![error(
            "java.nio.file.AccessDeniedException: world\\session.lock",
        )],
        "bad_plugin" => vec![error("Could not load 'plugins/Broken.jar' in folder 'plugins'")],
        "new_plugin" => vec![error("Unsupported API version 1.30")],
        "bad_properties" => vec![error(
            "Failed to load properties from file: server.properties",
        )],
        "missing_plugin" => vec![error("Unknown/missing dependency plugins: [Vault]")],
        "crash" | "gave_up" => vec![error("Encountered an unexpected exception in the server tick loop")],
        _ => vec![error("Something went wrong")],
    }
}

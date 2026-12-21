// SPDX-License-Identifier: GPL-3.0-or-later
use mod_api::{Command, CommandArgumentValue, Flow, Hooks, RegisterCommandsEvent, RunModCommandEvent, ServerHost, Text};
use std::{path::PathBuf, time::Duration};

#[derive(Default)]
struct Commands;

fn feedback_path(host: &dyn ServerHost) -> PathBuf {
    // Preserve the fork's --home and HORIZON_HOME precedence on a dedicated server.
    let mut args = std::env::args_os().skip(1);
    let home = args.find(|s| s == "--home").and_then(|_| args.next())
        .or_else(|| std::env::var_os("HORIZON_HOME").filter(|s| !s.is_empty()));
    home.map(PathBuf::from).unwrap_or_else(|| host.instance_dir()).join("feedback.sqlite3")
}

fn insert(db: &rusqlite::Connection, message: &str) -> rusqlite::Result<()> {
    // Avoid stalling the server tick behind an external reader.
    db.busy_timeout(Duration::from_millis(25))?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS feedback (time TEXT NOT NULL, message TEXT NOT NULL);")?;
    db.execute("INSERT INTO feedback (time, message) VALUES (strftime('%Y-%m-%dT%H:%M:%fZ','now'), ?1)", [message])?;
    Ok(())
}

#[mod_api::horizon_mod]
impl Hooks for Commands {
    fn register_commands(&self, _: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event.commands.push(Command::op("worldspawn", 2));
        event.commands.push(Command::new("feedback <message:text>"));
    }

    fn run_mod_command(&self, host: &mut dyn ServerHost, event: &mut RunModCommandEvent<'_>) -> Flow {
        let cmd = event.command;
        if cmd.literals.as_slice() == ["feedback"] {
            let Some(CommandArgumentValue::String(message)) = cmd.argument("message") else {
                return Flow::Continue;
            };
            let response = if message.trim().is_empty() {
                "Usage: /feedback <message>"
            } else if rusqlite::Connection::open(feedback_path(host)).and_then(|db| insert(&db, message)).is_ok() {
                "Feedback saved. Thank you!"
            } else {
                "Could not save feedback. Please try again."
            };
            let _ = host.commands().feedback(Text::literal(response));
        } else if cmd.literals.as_slice() == ["worldspawn"] {
            let Some(player) = cmd.player() else {
                let _ = host.commands().feedback(Text::literal("This command needs a player."));
                return Flow::Cancel;
            };
            let ok = host.level("minecraft:overworld")
                .and_then(|level| level.respawn_data(host))
                .is_some_and(|spawn| {
                    let [x, y, z] = spawn.pos.map(f64::from);
                    player.entity().teleport_to_level(host, "minecraft:overworld",
                        [x + 0.5, y, z + 0.5], Some([spawn.yaw, spawn.pitch]))
                });
            if !ok {
                let _ = host.commands().feedback(Text::literal("Could not teleport to world spawn."));
            }
        } else {
            return Flow::Continue;
        }
        Flow::Cancel
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn feedback_appends_to_the_existing_table() {
        let db = rusqlite::Connection::open_in_memory().unwrap();
        db.execute_batch("CREATE TABLE feedback (time TEXT NOT NULL, message TEXT NOT NULL);
            INSERT INTO feedback VALUES ('previous', 'kept');").unwrap();
        let text = "it's still here; --";
        super::insert(&db, text).unwrap();
        let mut stmt = db.prepare("SELECT message FROM feedback ORDER BY rowid").unwrap();
        assert_eq!(stmt.query_map([], |r| r.get::<_, String>(0)).unwrap()
            .collect::<Result<Vec<_>, _>>().unwrap(), ["kept", text]);
    }
}

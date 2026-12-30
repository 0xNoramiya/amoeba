// SPDX-License-Identifier: Apache-2.0
//! Commands of the operator, run in the namespaces of the machine's program. The mother runs them before a division,
//! after the capture, after the division and when a daughter is gone. The daughter runs them at its birth and once it
//! has settled.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

/// The longest time a command may take. The daemon waits a little longer than this for an answer.
pub const LONGEST: Duration = Duration::from_secs(60);

/// A command and how many seconds it may take. After that it is killed, with everything it has started.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Hook {
    pub command: Vec<String>,
    #[serde(default = "five")]
    pub seconds: u32,
}

fn five() -> u32 {
    5
}

impl Hook {
    pub fn check(&self) -> Result<(), String> {
        if self.command.is_empty() {
            return Err("a command has a word at least".into());
        }
        if self.seconds == 0 || self.limit() > LONGEST {
            return Err(format!("a command may take 1 to {} seconds", LONGEST.as_secs()));
        }
        Ok(())
    }

    pub fn limit(&self) -> Duration {
        Duration::from_secs(self.seconds.into())
    }

    /// Runs it in the namespaces of `program`, and waits for it.
    pub async fn run(&self, program: Option<i32>, environment: &[(&str, String)]) -> io::Result<()> {
        let mut command = command(program, &self.command);
        command.envs(environment.iter().map(|(name, value)| (name, value)));
        // A process group of its own, so that everything in it can be killed.
        let mut child = command.process_group(0).spawn()?;
        let group = child.id().and_then(|pid| i32::try_from(pid).ok());
        if let Ok(status) = tokio::time::timeout(self.limit(), child.wait()).await {
            let status = status?;
            return if status.success() { Ok(()) } else { Err(io::Error::other(format!("it ended with {status}"))) };
        }
        if let Some(group) = group {
            // SAFETY: a call without pointers. The child has not been waited for, so its pid cannot belong to another
            // process.
            unsafe { libc::kill(-group, libc::SIGKILL) };
        }
        child.wait().await?;
        Err(io::Error::other(format!("it still ran after {} s, and was killed", self.seconds)))
    }
}

/// `words` as a command that runs in the namespaces of `program`, or in our own if there is none.
pub fn command(program: Option<i32>, words: &[String]) -> tokio::process::Command {
    let mut command = match program {
        Some(pid) => {
            let mut command = tokio::process::Command::new("/proc/self/exe");
            command.arg("within").arg(pid.to_string()).args(words);
            command
        }
        None => {
            let mut command = tokio::process::Command::new(&words[0]);
            command.args(&words[1..]);
            command
        }
    };
    command.stdin(Stdio::null());
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hook(script: &str, seconds: u32) -> Hook {
        Hook { command: vec!["/bin/sh".into(), "-c".into(), script.into()], seconds }
    }

    #[tokio::test]
    async fn a_command_that_fails_says_how() {
        assert!(hook("test $A = b", 5).run(None, &[("A", "b".into())]).await.is_ok());
        assert_eq!(hook("exit 3", 5).run(None, &[]).await.unwrap_err().to_string(), "it ended with exit status: 3");
        assert!(Hook { command: vec!["/no/such".into()], seconds: 5 }.run(None, &[]).await.is_err());
    }

    #[tokio::test]
    async fn a_command_that_takes_too_long_is_killed_with_all_it_started() {
        let mark = std::env::temp_dir().join(format!("amoeba-hook-{}", std::process::id()));
        let script = format!("(sleep 2; touch {}) & sleep 30", mark.display());
        let why = hook(&script, 1).run(None, &[]).await.unwrap_err();
        assert_eq!(why.to_string(), "it still ran after 1 s, and was killed");
        tokio::time::sleep(Duration::from_millis(1500)).await;
        assert!(!mark.exists(), "what it had started runs on");
    }

    #[test]
    fn a_command_has_words_and_a_limit() {
        assert!(hook("true", 60).check().is_ok());
        assert!(hook("true", 0).check().is_err() && hook("true", 61).check().is_err());
        assert!(Hook { command: vec![], seconds: 5 }.check().is_err());
        let read = |text| serde_json::from_str::<Hook>(text);
        assert_eq!(read(r#"{"command": ["/a"]}"#).unwrap().seconds, 5);
        assert!(read(r#"{"command": ["/a"], "second": 9}"#).is_err());
    }
}

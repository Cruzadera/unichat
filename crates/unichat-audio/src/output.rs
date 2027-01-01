//! Where the samples go: a player of the desktop's audio server, read from its
//! input. Nothing links to an audio library and no file is written.

use std::{
    io::{self, Write},
    process::{Child, ChildStdin, Command, Stdio},
};

/// One sound being played.
pub trait Stream: Send {
    /// Takes interleaved samples.
    fn write(&mut self, samples: &[i16]) -> io::Result<()>;

    /// Waits until everything written has been heard.
    fn finish(self: Box<Self>) -> io::Result<()>;
}

pub trait Output: Send + Sync {
    fn open(&self, rate: u32, channels: u16) -> io::Result<Box<dyn Stream>>;
}

/// The players of PulseAudio and PipeWire, whichever is installed.
pub struct System {
    programs: Vec<String>,
}

impl Default for System {
    fn default() -> Self {
        Self {
            programs: vec!["pacat".into(), "pw-play".into()],
        }
    }
}

impl Output for System {
    fn open(&self, rate: u32, channels: u16) -> io::Result<Box<dyn Stream>> {
        let mut missing = io::Error::from(io::ErrorKind::NotFound);
        for program in &self.programs {
            let mut command = Command::new(program);
            if program.ends_with("pw-play") {
                command.args(["--raw", "--format=s16", "--latency=100ms"]);
                command.arg(format!("--rate={rate}"));
                command.arg(format!("--channels={channels}"));
                command.arg("-");
            } else {
                command.args([
                    "--playback",
                    "--raw",
                    "--format=s16le",
                    "--latency-msec=100",
                ]);
                command.arg(format!("--rate={rate}"));
                command.arg(format!("--channels={channels}"));
                command.arg("--client-name=UniChat");
            }
            command.stdin(Stdio::piped());
            command.stdout(Stdio::null()).stderr(Stdio::null());
            match command.spawn() {
                Ok(mut child) => {
                    let input = child.stdin.take();
                    return Ok(Box::new(Player { child, input }));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => missing = error,
                Err(error) => return Err(error),
            }
        }
        Err(missing)
    }
}

struct Player {
    child: Child,
    input: Option<ChildStdin>,
}

impl Stream for Player {
    fn write(&mut self, samples: &[i16]) -> io::Result<()> {
        let bytes: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let input = self.input.as_mut().ok_or(io::ErrorKind::BrokenPipe)?;
        input.write_all(&bytes)
    }

    fn finish(mut self: Box<Self>) -> io::Result<()> {
        // The end of its input: it plays what it holds and leaves.
        self.input = None;
        match self.child.wait()? {
            status if status.success() => Ok(()),
            status => Err(io::Error::other(format!("the player ended with {status}"))),
        }
    }
}

impl Drop for Player {
    /// Silences what has not been heard yet.
    fn drop(&mut self) {
        // Both do nothing to one that has ended and been waited for.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[cfg(test)]
mod tests {
    use std::{fs, os::unix::fs::PermissionsExt, path::Path};

    use super::*;

    /// A program that keeps what it is told and hears, then ends as `exit`.
    fn player(directory: &Path, exit: u8) -> String {
        let program = directory.join(format!("player-{exit}"));
        let script =
            format!("#!/bin/sh\necho \"$@\" >\"$0.args\"\ncat >\"$0.heard\"\nexit {exit}\n");
        fs::write(&program, script).unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        program.into_os_string().into_string().unwrap()
    }

    #[test]
    fn the_first_installed_player_is_fed_and_its_failure_is_reported() {
        let directory = std::env::temp_dir().join(format!("unichat-audio-{}", std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let good = player(&directory, 0);
        let system = System {
            programs: vec!["/nonexistent/pacat".into(), good.clone()],
        };
        let mut stream = system.open(16_000, 2).unwrap();
        stream.write(&[1, -2]).unwrap();
        stream.finish().unwrap();
        assert_eq!(fs::read(format!("{good}.heard")).unwrap(), [1, 0, 254, 255]);
        let args = fs::read_to_string(format!("{good}.args")).unwrap();
        assert!(args.contains("16000") && args.contains('2'), "{args}");

        let bad = System {
            programs: vec![player(&directory, 1)],
        };
        assert!(bad.open(8_000, 1).unwrap().finish().is_err());
        let none = System {
            programs: vec!["/nonexistent/pacat".into()],
        };
        assert!(none.open(8_000, 1).is_err());
        fs::remove_dir_all(directory).unwrap();
    }
}

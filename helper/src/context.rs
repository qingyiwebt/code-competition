use std::{
    collections::HashMap,
    io,
    path::PathBuf,
    process::{ExitStatus, Stdio},
    string::FromUtf8Error,
    sync::Arc,
    time::Duration,
};

use bytes::{Bytes, BytesMut};
use handlebars::{Handlebars, RenderError};
use tokio::{
    fs::File,
    io::{AsyncReadExt, AsyncWriteExt},
    process::{ChildStdout, Command},
    sync::oneshot,
    task::JoinError,
};

use crate::Config;

pub struct Context {
    pub config: Arc<Config>,
    pub source_dir: PathBuf,
}

impl Context {
    pub fn new(config: Arc<Config>, source_dir: PathBuf) -> Self {
        Self { config, source_dir }
    }

    async fn read_process_output(
        mut stdout: ChildStdout,
        mut cancel: oneshot::Receiver<()>,
        max: usize,
    ) -> Result<Bytes, RunError> {
        let mut buffer = BytesMut::new();

        loop {
            tokio::select! {
                _ = stdout.read_buf(&mut buffer) => {
                    if buffer.len() > max {
                        return Err(RunError::OutputLimitExceeded);
                    }
                },
                _ = &mut cancel => {
                    break;
                }
            };
        }

        Ok(buffer.freeze())
    }

    async fn run_internal(&self) -> Result<Bytes, RunError> {
        // Read build output and input case
        let build_output = self.source_dir.join(&self.config.build_config.output_name);

        let mut input_case = String::new();
        File::open(self.source_dir.join(&self.config.test_config.input_case))
            .await?
            .read_to_string(&mut input_case)
            .await?;

        // Spawn child process
        let mut child = Command::new(build_output)
            .stderr(Stdio::piped())
            .stdout(Stdio::piped())
            .stdin(Stdio::piped())
            .spawn()?;

        // Send stdin
        let mut stdin = child.stdin.take().expect("Failed to get stdin stream");
        stdin.write_all(input_case.as_bytes()).await?;
        stdin.write(&[b'\n']).await?;

        // Wait child process
        let stdout = child.stdout.take().expect("Failed to get stdout stream");
        let (tx, rx) = oneshot::channel();
        let output_handle = tokio::spawn(Self::read_process_output(
            stdout,
            rx,
            self.config.test_config.output_limit as usize,
        ));

        tokio::select! {
            _ = tokio::time::sleep(Duration::from_millis(self.config.test_config.time_limit as u64)) => {
                _ = tx.send(());
                child.kill().await?;
                return Err(RunError::TimeLimitExceeded);
            }
            status = child.wait() => {
                _ = tx.send(());
                let status = status?;
                if !status.success() {
                    return Err(RunError::Exited(status));
                }
            }
        };

        let output = output_handle.await??;

        Ok(output)
    }

    pub async fn run(&self) -> Result<(), RunError> {
        let actual_output = String::from_utf8(self.run_internal().await?.to_vec())?;

        File::create(self.source_dir.join(&self.config.test_config.actual_output))
            .await?
            .write_all(actual_output.as_bytes())
            .await?;

        Ok(())
    }

    pub async fn test(&self) -> Result<(), TestError> {
        // Read output case
        let mut output_case = String::new();
        File::open(self.source_dir.join(&self.config.test_config.output_case))
            .await?
            .read_to_string(&mut output_case)
            .await?;

        let actual_output = String::from_utf8(self.run_internal().await?.to_vec())?;
        let passed = actual_output.trim() == output_case.trim();

        File::create(self.source_dir.join(&self.config.test_config.actual_output))
            .await?
            .write_all(actual_output.as_bytes())
            .await?;

        if !passed {
            return Err(TestError::WrongAnswer);
        }

        Ok(())
    }

    pub async fn build(&self, name: impl AsRef<str>) -> Result<(), BuildError> {
        let build_command = self
            .config
            .build_config
            .build_commands
            .get(name.as_ref())
            .ok_or_else(|| BuildError::NoSuchConfiguration)?;

        let mut data = HashMap::new();
        data.insert(
            "input".to_string(),
            self.config.build_config.input_name.to_owned(),
        );

        let handlebars = Handlebars::new();
        let rendered_command = handlebars.render_template(&build_command, &data)?;

        let components =
            shlex::split(&rendered_command).ok_or_else(|| BuildError::InvaildCommand)?;
        let program = components
            .get(0)
            .ok_or_else(|| BuildError::InvaildCommand)?;
        let args = components.iter().skip(1).collect::<Vec<_>>();

        let mut child = Command::new(program)
            .args(args)
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .current_dir(&self.source_dir)
            .spawn()?;

        let status = child.wait().await?;

        if status.success() {
            Ok(())
        } else {
            Err(BuildError::BuildFailed)
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    #[error("No such configuration")]
    NoSuchConfiguration,

    #[error("Invaild build command")]
    InvaildCommand,

    #[error("Build failed")]
    BuildFailed,

    #[error(transparent)]
    IoError(#[from] io::Error),

    #[error(transparent)]
    HandlebarError(#[from] RenderError),
}

#[derive(Debug, thiserror::Error)]
pub enum TestError {
    #[error(transparent)]
    IoError(#[from] io::Error),

    #[error(transparent)]
    FromUtf8Error(#[from] FromUtf8Error),

    #[error(transparent)]
    RunError(#[from] RunError),

    #[error("Wrong answer")]
    WrongAnswer,
}

#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("Time limit exceeded")]
    TimeLimitExceeded,

    #[error("Output limit exceeded")]
    OutputLimitExceeded,

    #[error("Exit with non-zero code: {0}")]
    Exited(ExitStatus),

    #[error(transparent)]
    IoError(#[from] io::Error),

    #[error(transparent)]
    JoinError(#[from] JoinError),

    #[error(transparent)]
    FromUtf8Error(#[from] FromUtf8Error),
}

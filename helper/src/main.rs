use std::{env, path::PathBuf, sync::Arc};

use clap::Parser;
use fatal::UnwrapExt;
use judge_helper::{Config, Context};
use tokio::fs;

#[derive(clap::Parser)]
#[command(version, about, long_about = None)]
struct CliArgs {
    #[command(subcommand)]
    command: Subcommand,
}

#[derive(clap::Subcommand)]
enum Subcommand {
    Build {
        #[arg(short, long)]
        config: Option<String>,
    },

    Run {
        #[arg(short, long)]
        config: Option<String>,
    },

    Test {
        #[arg(short, long)]
        config: Option<String>,
    },

    Load {
        save_name: String,
    },

    Save {
        save_name: String,
    },
}

struct Cli {
    args: CliArgs,
    context: Context,
    saves_dir: PathBuf,
}

impl Cli {
    async fn build(&self, config: impl AsRef<str>) -> Result<(), anyhow::Error> {
        println!("Building...");
        self.context.build(config.as_ref().to_owned()).await?;
        Ok(())
    }

    async fn test(&self) -> Result<(), anyhow::Error> {
        println!("Testing...");
        self.context.test().await?;
        Ok(())
    }

    async fn run(&self) -> Result<(), anyhow::Error> {
        println!("Running...");
        self.context.run().await?;
        Ok(())
    }

    async fn save(&self, save_name: &String) -> Result<(), anyhow::Error> {
        println!("Saving...");
        let save_path = self.saves_dir.join(save_name);
        if !save_path.exists() {
            fs::create_dir_all(&save_path).await?;
        } else {
            println!("Save with name \"{}\" exists, overwrite? (y/N)", save_name);
            let ch = console::Term::stdout().read_char()?;
            if ch != 'y' && ch != 'Y' {
                return Err(anyhow::anyhow!("Canceled"));
            }
        }

        for filename in self.context.config.save_config.include_files.iter() {
            let origin_file = self.context.source_dir.join(filename);
            fs::copy(&origin_file, save_path.join(&filename)).await?;
        }

        Ok(())
    }

    async fn load(&self, save_name: &String) -> Result<(), anyhow::Error> {
        println!("Loading...");
        let save_path = self.saves_dir.join(save_name);
        if !save_path.exists() {
            return Err(anyhow::anyhow!("Save not found"));
        }

        println!("Confirm? (y/N)");
        let ch = console::Term::stdout().read_char()?;
        if ch != 'y' && ch != 'Y' {
            return Err(anyhow::anyhow!("Canceled"));
        }

        for filename in self.context.config.save_config.include_files.iter() {
            let origin_file = self.context.source_dir.join(filename);
            fs::copy(save_path.join(&filename), &origin_file).await?;
        }

        Ok(())
    }

    pub async fn execute(&self) -> Result<(), anyhow::Error> {
        match &self.args.command {
            Subcommand::Build { config } => {
                self.build(config.to_owned().unwrap_or_else(|| "default".to_string()))
                    .await?;
            }
            Subcommand::Test { config } => {
                self.build(config.to_owned().unwrap_or_else(|| "default".to_string()))
                    .await?;
                self.test().await.unwrap_fatal();
            }
            Subcommand::Run { config } => {
                self.build(config.to_owned().unwrap_or_else(|| "default".to_string()))
                    .await?;
                self.run().await.unwrap_fatal();
            }
            Subcommand::Load { save_name } => self.load(save_name).await?,
            Subcommand::Save { save_name } => self.save(save_name).await?,
        }

        Ok(())
    }
}

#[tokio::main]
async fn main() {
    let cwd = env::current_dir().expect_fatal("Failed to get current dir");
    let config = Arc::new(
        Config::load(
            cwd.join(env::var("CONFIG_PATH").unwrap_or_else(|_| "config.toml".to_string())),
        )
        .expect_fatal("Failed to load config"),
    );

    let source_dir = cwd.join("current");
    let saves_dir = cwd.join("saves");

    let context = Context::new(config, source_dir);

    let args = CliArgs::parse();
    Cli {
        args,
        context,
        saves_dir,
    }
    .execute()
    .await
    .expect_fatal("Failed to execute command")
}

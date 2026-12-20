pub mod config;

pub use config::{
    config_dir, config_path, load_or_default, save, Config, LoadOutcome, CONFIG_VERSION,
};

use super::settings::ClusterSettings;
use super::ui::Lang;
use sayuki_clus::config::edit::{set_config_value, ConfigScalar};
use sayuki_clus::config::SayukiConfig;
use sayuki_clus::run::parse_run_scheduler;
use sayuki_clus::Result;
use std::env;
use std::path::{Path, PathBuf};

// Per-user answers, so the queue and program setup are asked once rather than for
// every molecule. Everything else about a project lives in the project. This file
// is a convenience and can be copied between group members, so a missing, unreadable
// or unwritable one must never stop the menu: it just asks again.
const PROFILE_FILE: &str = "defaults.toml";

pub(super) struct Profile {
    path: Option<PathBuf>,
    pub(super) language: Option<Lang>,
    pub(super) cluster: Option<ClusterSettings>,
}

fn profile_path() -> Option<PathBuf> {
    let dir = env::var_os("SAYUKICLUS_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".sayukiclus")))?;
    Some(dir.join(PROFILE_FILE))
}

fn read_cluster(config: &SayukiConfig) -> Result<Option<ClusterSettings>> {
    let Some(kind) = config.get_string_value("cluster", &["scheduler"])? else {
        return Ok(None);
    };
    let text = |key: &str| config.get_string_value("cluster", &[key]);
    let defaults = ClusterSettings::starting_values();
    Ok(Some(ClusterSettings {
        scheduler: parse_run_scheduler(&kind)?,
        queue: text("queue")?.unwrap_or(defaults.queue),
        account: text("account")?.unwrap_or(defaults.account),
        cores: config
            .get_usize_value("cluster", &["cores"])?
            .unwrap_or(defaults.cores),
        memory_gb: config
            .get_usize_value("cluster", &["memory_gb"])?
            .unwrap_or(defaults.memory_gb),
        walltime: text("walltime")?.unwrap_or(defaults.walltime),
        gaussian_load: text("gaussian_load")?.unwrap_or(defaults.gaussian_load),
        orca_load: text("orca_load")?.unwrap_or(defaults.orca_load),
        crest_load: text("crest_load")?.unwrap_or(defaults.crest_load),
    }))
}

impl Profile {
    pub(super) fn load() -> Self {
        let path = profile_path();
        let config = path
            .as_ref()
            .filter(|path| path.exists())
            .and_then(|path| SayukiConfig::load(path).ok());
        let language = config
            .as_ref()
            .and_then(|config| config.get_string_value("menu", &["language"]).ok())
            .flatten()
            .and_then(|raw| Lang::parse(&raw));
        let cluster = config
            .as_ref()
            .and_then(|config| read_cluster(config).ok())
            .flatten();
        Self {
            path,
            language,
            cluster,
        }
    }

    pub(super) fn save_language(&mut self, lang: Lang) {
        self.language = Some(lang);
        if let Some(path) = &self.path {
            let _ = set_config_value(
                path,
                "menu",
                &["language"],
                "language",
                ConfigScalar::Text(lang.code()),
            );
        }
    }

    pub(super) fn save_cluster(&mut self, cluster: &ClusterSettings) {
        self.cluster = Some(cluster.clone());
        if let Some(path) = &self.path {
            let _ = write_cluster(path, cluster);
        }
    }
}

fn write_cluster(path: &Path, cluster: &ClusterSettings) -> Result<()> {
    let text_fields = [
        ("scheduler", cluster.scheduler.as_str()),
        ("queue", cluster.queue.as_str()),
        ("account", cluster.account.as_str()),
        ("walltime", cluster.walltime.as_str()),
        ("gaussian_load", cluster.gaussian_load.as_str()),
        ("orca_load", cluster.orca_load.as_str()),
        ("crest_load", cluster.crest_load.as_str()),
    ];
    for (key, value) in text_fields {
        set_config_value(path, "cluster", &[key], key, ConfigScalar::Text(value))?;
    }
    for (key, value) in [("cores", cluster.cores), ("memory_gb", cluster.memory_gb)] {
        set_config_value(
            path,
            "cluster",
            &[key],
            key,
            ConfigScalar::Integer(value as i64),
        )?;
    }
    Ok(())
}

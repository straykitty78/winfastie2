use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    io::{self, ErrorKind},
    path::PathBuf,
};

const DEFAULT_REFRESH_INTERVAL_SECONDS: u64 = 3;

// This is the format saved in the user folder, preserving the imported catalog
// and refresh interval between application runs.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub refresh_interval_seconds: u64,
    pub categories: Vec<Category>,
    #[serde(default)]
    pub link: Vec<Link>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Category {
    pub name: String,
    #[serde(default)]
    pub icon: String,
    pub apps: Vec<AppEntry>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct AppEntry {
    pub name: String,
    pub package_id: String,
    #[serde(default)]
    pub icon_url: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub architectures: Option<Vec<String>>,
    #[serde(default)]
    pub minimum_windows_build: Option<u32>,
    #[serde(default)]
    pub minimum_cpu_cores: Option<usize>,
    #[serde(default)]
    pub minimum_ram_bytes: Option<u64>,
    #[serde(default)]
    pub minimum_gpu_memory_bytes: Option<u64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Link {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub icon_url: String,
}

#[derive(Deserialize)]
struct BundledApp {
    name: String,
    // The bundled JSON uses `winget_id`; user settings expose the same value as `package_id`.
    winget_id: String,
    #[serde(default)]
    icon_url: String,
    #[serde(default)]
    architectures: Option<Vec<String>>,
    #[serde(default)]
    minimum_windows_build: Option<u32>,
    #[serde(default)]
    minimum_cpu_cores: Option<usize>,
    #[serde(default)]
    minimum_ram_bytes: Option<u64>,
    #[serde(default)]
    minimum_gpu_memory_bytes: Option<u64>,
}

#[derive(Deserialize)]
struct BundledCatalog {
    #[serde(default)]
    link: Vec<Link>,
    #[serde(flatten)]
    categories: BTreeMap<String, Vec<BundledApp>>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            refresh_interval_seconds: DEFAULT_REFRESH_INTERVAL_SECONDS,
            link: Vec::new(),
            categories: vec![
                Category {
                    name: "Browsers".into(),
                    icon: "🌐".into(),
                    apps: vec![
                        app(
                            "Firefox",
                            "Mozilla.Firefox",
                            "🦊",
                            "Privacy-focused web browser",
                        ),
                        app("Google Chrome", "Google.Chrome", "🌐", "Google web browser"),
                    ],
                },
                Category {
                    name: "Utilities".into(),
                    icon: "🧰".into(),
                    apps: vec![
                        app("7-Zip", "7zip.7zip", "📦", "File archiver"),
                        app(
                            "PowerToys",
                            "Microsoft.PowerToys",
                            "⚙",
                            "Windows productivity tools",
                        ),
                    ],
                },
                Category {
                    name: "Media".into(),
                    icon: "🎵".into(),
                    apps: vec![
                        app("VLC", "VideoLAN.VLC", "🎬", "Media player"),
                        app("Audacity", "Audacity.Audacity", "🎙", "Audio editor"),
                    ],
                },
                Category {
                    name: "Development".into(),
                    icon: "💻".into(),
                    apps: vec![
                        app(
                            "Visual Studio Code",
                            "Microsoft.VisualStudioCode",
                            "📝",
                            "Code editor",
                        ),
                        app("Git", "Git.Git", "🔀", "Version control system"),
                    ],
                },
            ],
        }
    }
}

fn app(name: &str, package_id: &str, icon: &str, description: &str) -> AppEntry {
    AppEntry {
        name: name.into(),
        package_id: package_id.into(),
        icon_url: String::new(),
        icon: icon.into(),
        description: description.into(),
        architectures: None,
        minimum_windows_build: None,
        minimum_cpu_cores: None,
        minimum_ram_bytes: None,
        minimum_gpu_memory_bytes: None,
    }
}

impl Settings {
    pub fn load() -> io::Result<Self> {
        let path = settings_path()?;
        match fs::read_to_string(&path) {
            // An existing user configuration takes precedence over the bundled catalog.
            // Missing catalog links and icon URLs are imported, while custom links and
            // custom icon URLs are preserved.
            Ok(contents) => {
                let mut settings: Self = serde_json::from_str(&contents)
                    .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
                if settings.migrate_catalog_defaults()? {
                    settings.save()?;
                }
                Ok(settings)
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {
                // On first launch, convert the project JSON into the application's settings
                // format and save an editable copy to %APPDATA%\winfastie\config.json.
                let settings = Self::from_bundled_catalog()?;
                settings.save()?;
                Ok(settings)
            }
            Err(error) => Err(error),
        }
    }

    fn from_bundled_catalog() -> io::Result<Self> {
        // The project file maps categories to apps; BTreeMap keeps categories alphabetized
        // when importing the catalog.
        let catalog: BundledCatalog = serde_json::from_str(include_str!("settings.json"))
            .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;

        let categories = catalog
            .categories
            .into_iter()
            .map(|(key, apps)| {
                let (name, icon) = match key.as_str() {
                    "browsers" => ("Browsers", "🌐"),
                    "gaming" => ("Gaming", "🎮"),
                    "developers" => ("Developers", "💻"),
                    "utilities" => ("Utilities", "🧰"),
                    _ => (key.as_str(), "📦"),
                };

                Category {
                    name: name.to_string(),
                    icon: icon.to_string(),
                    apps: apps
                        .into_iter()
                        .map(|app| AppEntry {
                            name: app.name,
                            package_id: app.winget_id,
                            icon_url: svg_loader_compatible_url(&app.icon_url),
                            icon: String::new(),
                            description: String::new(),
                            architectures: app.architectures,
                            minimum_windows_build: app.minimum_windows_build,
                            minimum_cpu_cores: app.minimum_cpu_cores,
                            minimum_ram_bytes: app.minimum_ram_bytes,
                            minimum_gpu_memory_bytes: app.minimum_gpu_memory_bytes,
                        })
                        .collect(),
                }
            })
            .collect();
        let links = catalog
            .link
            .into_iter()
            .map(|mut link| {
                link.icon_url = svg_loader_compatible_url(&link.icon_url);
                link
            })
            .collect();

        Ok(Self {
            refresh_interval_seconds: DEFAULT_REFRESH_INTERVAL_SECONDS,
            categories,
            link: links,
        })
    }

    pub fn links(&self) -> &[Link] {
        &self.link
    }

    fn migrate_catalog_defaults(&mut self) -> io::Result<bool> {
        let bundled = Self::from_bundled_catalog()?;
        let known_icons: BTreeMap<String, String> = bundled
            .categories
            .into_iter()
            .flat_map(|category| category.apps)
            .map(|app| (app.package_id, app.icon_url))
            .collect();
        let mut changed = false;

        for bundled_link in bundled.link {
            if let Some(existing) = self
                .link
                .iter_mut()
                .find(|existing| existing.url == bundled_link.url)
            {
                if existing.icon_url.is_empty() {
                    existing.icon_url = bundled_link.icon_url.clone();
                    changed = true;
                }
                if existing.name.ends_with(&format!(":{}", bundled_link.name)) {
                    existing.name = bundled_link.name;
                    changed = true;
                }
            } else if !self
                .link
                .iter()
                .any(|existing| existing.name == bundled_link.name)
            {
                self.link.push(bundled_link);
                changed = true;
            }
        }

        for app in self
            .categories
            .iter_mut()
            .flat_map(|category| &mut category.apps)
        {
            if app.icon_url.is_empty() {
                if let Some(url) = known_icons.get(&app.package_id) {
                    app.icon_url = url.clone();
                    changed = true;
                }
            } else {
                let compatible_url = svg_loader_compatible_url(&app.icon_url);
                if compatible_url != app.icon_url {
                    app.icon_url = compatible_url;
                    changed = true;
                }
            }
        }

        Ok(changed)
    }

    fn save(&self) -> io::Result<()> {
        let path = settings_path()?;
        // Keep the JSON human-readable so users can inspect or customize their settings.
        let contents = serde_json::to_string_pretty(self)
            .map_err(|error| io::Error::new(ErrorKind::InvalidData, error))?;
        fs::write(path, contents)
    }
}

fn svg_loader_compatible_url(url: &str) -> String {
    // Simple Icons serves SVG from extensionless URLs. egui checks the URL extension
    // before considering MIME, so add a query suffix both the CDN and egui accept.
    if url.starts_with("https://cdn.simpleicons.org/") && !url.ends_with(".svg") {
        if url.contains('?') {
            format!("{url}&filename=icon.svg")
        } else {
            format!("{url}?format=svg&filename=icon.svg")
        }
    } else {
        url.to_string()
    }
}

fn settings_path() -> io::Result<PathBuf> {
    // Keep user data out of the installation folder, which may be read-only.
    #[cfg(windows)]
    let base = env::var_os("APPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "APPDATA is not set"))?;

    #[cfg(not(windows))]
    let base = env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::new(ErrorKind::NotFound, "HOME is not set"))?
        .join(".config");

    let directory = base.join("winfastie");
    fs::create_dir_all(&directory)?;
    Ok(directory.join("config.json"))
}

#[cfg(test)]
mod tests {
    use super::{AppEntry, Settings};

    #[test]
    fn older_app_settings_default_compatibility_requirements_to_unknown() {
        let app: AppEntry =
            serde_json::from_str(r#"{"name":"Example app","package_id":"Example.Package"}"#)
                .expect("older app settings should still load");

        assert!(app.architectures.is_none());
        assert!(app.minimum_windows_build.is_none());
        assert!(app.minimum_cpu_cores.is_none());
        assert!(app.minimum_ram_bytes.is_none());
        assert!(app.minimum_gpu_memory_bytes.is_none());
    }

    #[test]
    fn bundled_catalog_loads_all_categories_and_apps() {
        let settings = Settings::from_bundled_catalog().expect("bundled catalog should be valid");

        assert_eq!(settings.categories.len(), 4);
        assert_eq!(settings.links().len(), 2);
        assert_eq!(
            settings
                .categories
                .iter()
                .map(|category| category.apps.len())
                .sum::<usize>(),
            26
        );
        assert!(
            settings
                .categories
                .iter()
                .flat_map(|category| &category.apps)
                .any(|app| app.package_id == "Git.Git")
        );
        assert!(
            settings
                .categories
                .iter()
                .flat_map(|category| &category.apps)
                .all(|app| app.icon_url.starts_with("https://"))
        );
        assert!(
            settings
                .links()
                .iter()
                .all(|link| link.icon_url.ends_with("icon.svg"))
        );
    }

    #[test]
    fn migration_adds_catalog_links_and_icons_without_overwriting_custom_urls() {
        let mut settings = Settings::default();
        let custom_url = "https://example.test/custom.svg".to_string();
        settings.categories[0].apps[0].icon_url = custom_url.clone();
        settings.categories[0].apps[1].icon_url =
            "https://cdn.simpleicons.org/googlechrome".to_string();
        settings.link.push(super::Link {
            name: "Custom profile".to_string(),
            url: "https://example.test/profile".to_string(),
            icon_url: String::new(),
        });

        assert!(
            settings
                .migrate_catalog_defaults()
                .expect("migration should succeed")
        );
        assert_eq!(settings.categories[0].apps[0].icon_url, custom_url);
        assert_eq!(settings.links().len(), 3);
        assert!(
            settings
                .links()
                .iter()
                .any(|link| link.name == "Custom profile")
        );
        assert!(
            settings
                .links()
                .iter()
                .filter(|link| link.name != "Custom profile")
                .all(|link| !link.icon_url.is_empty())
        );
        assert!(settings.categories[0].apps[1]
            .icon_url
            .ends_with("filename=icon.svg"));
    }

    #[test]
    fn migration_shortens_legacy_catalog_link_labels() {
        let bundled = Settings::from_bundled_catalog().expect("bundled catalog should be valid");
        let mut settings = Settings::default();
        settings.link = bundled
            .links()
            .iter()
            .map(|link| super::Link {
                name: format!("old:{}", link.name),
                url: link.url.clone(),
                icon_url: link.icon_url.clone(),
            })
            .collect();

        assert!(
            settings
                .migrate_catalog_defaults()
                .expect("migration should succeed")
        );

        assert!(settings.links().iter().any(|link| link.name == "GitHub"));
        assert!(settings.links().iter().any(|link| link.name == "Discord"));
        assert_eq!(settings.links().len(), 2);
    }
}

use crate::config::AppPaths;
use crate::models::Settings;

/// État principal de l'application StreamAlert.
#[derive(Debug)]
pub struct StreamAlertApp {
    pub paths: AppPaths,
    pub settings: Settings,
}

impl StreamAlertApp {
    pub fn new(paths: AppPaths, settings: Settings) -> Self {
        Self { paths, settings }
    }
}

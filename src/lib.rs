#![deny(unsafe_code)]

pub mod core {
    pub mod compositor;
    pub mod cycle;
    pub mod diff;
    pub mod executor;
    pub mod paths;
    pub mod planner;
    pub mod report;
    pub mod result;
    pub mod template_engine;
    pub mod theme_spec;
    pub mod themes;
    pub mod transaction;
}

pub mod apps {
    pub mod registry;
}

pub mod wallpaper {
    pub mod manager;
}

pub mod palette {
    pub mod generator;
}

pub mod library;

pub mod ui {
    pub mod diagnostics;
    pub mod launcher;
}

#[must_use]
pub const fn crate_name() -> &'static str {
    "yaswitch"
}

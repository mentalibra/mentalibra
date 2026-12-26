//! Tells which app is running.

use std::fmt;

use crate::release::AppBuild;

pub trait AppBuildProvider: fmt::Debug + Send + Sync {
    fn read_build(&self) -> AppBuild;
}

//! Tells what a download costs right now.

use std::fmt;

use crate::update::Connection;

pub trait ConnectionProvider: fmt::Debug + Send + Sync {
    fn read_connection(&self) -> Connection;
}

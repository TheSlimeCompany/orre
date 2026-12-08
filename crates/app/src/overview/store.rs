//! Reading what the Overview shows, the way [`crate::transactions::store`]
//! reads the register: no connection is held between calls. Each call
//! opens the database at its path through [`gate::open`], which checks the
//! restore lock, so a restore can swap the file.
//!
//! The read model is core's ([`overview`]); this only opens the database.
//! It reads the chart's months, every older line once and the recurring
//! series, so the view runs it on a background thread ([`OverviewView::reload`](super::OverviewView::reload)); the store
//! is `Clone` and holds only a path, so it can go there.
//!
//! [`OverviewStore::load_home`] and [`OverviewStore::land_home`] read the
//! same overview with Home's state, targets and "N to review" count
//! ([`home_state`]), in the same read transaction.

use std::path::PathBuf;

use orre_core::backup::gate;
use orre_core::cancel::Cancel;
use orre_core::db::Database;
use orre_core::reporting::home_state::{self, HomeOverview};
use orre_core::reporting::overview::{self, Overview, OverviewQuery};

use crate::accounts::store::StoreError;

/// The overview of the database at `database`.
#[derive(Clone, Debug)]
pub struct OverviewStore {
    database: PathBuf,
}

impl OverviewStore {
    pub fn new(database: PathBuf) -> Self {
        Self { database }
    }

    /// What the screen shows for `query`; a
    /// [cancelled](overview::overview_cancellable) read is an error holding
    /// [`orre_core::reporting::Error::Cancelled`].
    pub fn load(&self, query: &OverviewQuery, cancel: &Cancel) -> Result<Overview, StoreError> {
        let db = gate::open(&self.database, Database::open)?;
        Ok(overview::overview_cancellable(
            &db.reader()?,
            query,
            cancel,
        )?)
    }

    /// What the screen shows for `query` with its month replaced by the
    /// month the screen opens on ([`overview::opening_overview`], one read
    /// transaction); the result's `selected.period` says which it was. A
    /// cancelled read is as in [`OverviewStore::load`].
    pub fn land(&self, query: &OverviewQuery, cancel: &Cancel) -> Result<Overview, StoreError> {
        let db = gate::open(&self.database, Database::open)?;
        Ok(overview::opening_overview_cancellable(
            &db.reader()?,
            query,
            cancel,
        )?)
    }

    /// [`OverviewStore::load`] with Home's read for the same month
    /// ([`home_state::home_overview_cancellable`], one read transaction).
    /// A cancelled read is as in [`OverviewStore::load`].
    pub fn load_home(
        &self,
        query: &OverviewQuery,
        cancel: &Cancel,
    ) -> Result<HomeOverview, StoreError> {
        let db = gate::open(&self.database, Database::open)?;
        Ok(home_state::home_overview_cancellable(
            &db.reader()?,
            query,
            cancel,
        )?)
    }

    /// [`OverviewStore::land`] with Home's read for the month it lands on
    /// ([`home_state::opening_home_overview_cancellable`], one read
    /// transaction). A cancelled read is as in [`OverviewStore::load`].
    pub fn land_home(
        &self,
        query: &OverviewQuery,
        cancel: &Cancel,
    ) -> Result<HomeOverview, StoreError> {
        let db = gate::open(&self.database, Database::open)?;
        Ok(home_state::opening_home_overview_cancellable(
            &db.reader()?,
            query,
            cancel,
        )?)
    }
}

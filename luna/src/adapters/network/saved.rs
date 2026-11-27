//! A new password for a Wi-Fi network that has a saved profile (NetworkManager over D-Bus): the profile takes the
//! password, so the network keeps one profile, and it is activated. A failed attempt puts back the password the profile
//! had. Used by `nm.rs` (`connect`); the saved profile's settings go through `GetSettings`/`Update` as in `ip.rs`.

use super::ip::{owned, saved_psk};
use super::nm::err;
use super::proxies::*;
use crate::core::Secret;
use std::time::Duration;

const WIRELESS_SECURITY: &str = "802-11-wireless-security";

impl super::nm::Dbus {
    /// A new password for a network with a saved profile: the profile takes it (the network keeps its one profile)
    /// and is activated. When the network does not come up, the profile goes back to the password it had, so a wrong
    /// password never replaces one that worked.
    pub(super) fn retry_saved(
        &self,
        manager: &ManagerProxyBlocking<'_>,
        profile: &OwnedObjectPath,
        dev: &OwnedObjectPath,
        password: &Secret,
        key: &str,
        wait: Duration,
    ) -> Result<bool, String> {
        let saved = SavedConnectionProxyBlocking::builder(&self.conn).path(profile.clone()).map_err(err)?.build().map_err(err)?;
        // GetSettings sends no secrets: the password it had is read apart (GetSecrets), for the way back.
        let before = saved.get_settings().map_err(err)?;
        let old_psk = saved_psk(&saved);
        let mut next = before.clone();
        let security = next.entry(WIRELESS_SECURITY.into()).or_default();
        security.insert("key-mgmt".into(), owned(key)?);
        security.insert("psk".into(), owned(password.expose())?);
        saved.update(next).map_err(err)?;
        let root = ObjectPath::try_from("/").map_err(err)?;
        let active = manager.activate_connection(ObjectPath::from(profile), ObjectPath::from(dev), root).map_err(err)?;
        let up = self.wait_active(&active, wait)?;
        if !up {
            let mut back = before;
            if let Some(psk) = old_psk {
                back.entry(WIRELESS_SECURITY.into()).or_default().insert("psk".into(), owned(psk.expose())?);
            }
            saved.update(back).map_err(err)?;
        }
        Ok(up)
    }
}

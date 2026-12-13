//! Opt-in storage in the operating system's credential store.
use crate::{
    git::{SshConnectionControl, SshOptions},
    ssh_auth::SshSecret,
};
use anyhow::{Result, anyhow, ensure};
use std::sync::{Mutex, MutexGuard};
use zeroize::Zeroize;

const SERVICE: &str = "dev.patchlook.app.ssh";
static ACCESS: Mutex<()> = Mutex::new(());

pub enum CredentialChange {
    Remember(SshSecret),
    Forget,
}

fn account(options: &SshOptions) -> Result<String> {
    // The same account may review several repositories on the same server.
    // Include the SSH configuration and identity file to isolate aliases and keys.
    Ok(format!("v1:{}", serde_json::to_string(options)?))
}

fn storage_error() -> anyhow::Error {
    anyhow!("Cannot access the system credential store")
}

fn access() -> Result<MutexGuard<'static, ()>> {
    ACCESS.lock().map_err(|_| storage_error())
}

fn entry(options: &SshOptions) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &account(options)?).map_err(|_| storage_error())
}

pub fn load(options: &SshOptions) -> Result<Option<SshSecret>> {
    if !options.authentication.requires_secret() {
        return Ok(None);
    }
    let helper = std::env::current_exe()?;
    let _access = access()?;
    match entry(options)?.get_password() {
        Ok(password) => SshSecret::new(password, helper).map(Some),
        Err(keyring::Error::NoEntry) => Ok(None),
        Err(keyring::Error::BadEncoding(mut bytes)) => {
            bytes.zeroize();
            Err(storage_error())
        }
        Err(_) => Err(storage_error()),
    }
}

impl CredentialChange {
    /// Apply only after connecting and loading the requested repository.
    pub fn apply(self, options: &SshOptions, control: &SshConnectionControl) -> Result<()> {
        ensure!(
            options.authentication.requires_secret(),
            "SSH profile has no password or passphrase"
        );
        let _access = access()?;
        if control.is_disconnected() {
            return Ok(());
        }
        let entry = entry(options)?;
        match self {
            Self::Remember(secret) => entry
                .set_password(secret.value())
                .map_err(|_| storage_error()),
            Self::Forget => match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(_) => Err(storage_error()),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::SshAuthentication;

    #[test]
    fn credential_accounts_are_isolated_by_server_user_port_and_key() {
        let first = SshOptions {
            host: "first.example.test".into(),
            username: Some("review".into()),
            authentication: SshAuthentication::Password,
            ..SshOptions::default()
        };
        let other_profiles = [
            SshOptions {
                host: "second.example.test".into(),
                ..first.clone()
            },
            SshOptions {
                username: Some("another".into()),
                ..first.clone()
            },
            SshOptions {
                port: Some(2222),
                ..first.clone()
            },
            SshOptions {
                config_file: Some("another-config".into()),
                ..first.clone()
            },
            SshOptions {
                authentication: SshAuthentication::KeyWithPassphrase,
                identity_file: Some("id_first".into()),
                ..first.clone()
            },
            SshOptions {
                authentication: SshAuthentication::KeyWithPassphrase,
                identity_file: Some("id_second".into()),
                ..first.clone()
            },
        ];
        let accounts = std::iter::once(&first)
            .chain(other_profiles.iter())
            .map(|options| account(options).unwrap())
            .collect::<std::collections::HashSet<_>>();
        assert_eq!(accounts.len(), other_profiles.len() + 1);
    }

    #[test]
    #[ignore = "requires an isolated system credential store"]
    fn saved_credentials_round_trip_and_can_be_forgotten_independently() -> Result<()> {
        ensure!(
            std::env::var_os("PATCHLOOK_TEST_KEYRING").is_some(),
            "Use an isolated test keyring"
        );
        let mut nonce = [0u8; 8];
        getrandom::fill(&mut nonce).map_err(|_| anyhow!("Cannot create a test profile"))?;
        let test_host = format!("{:016x}.example.test", u64::from_le_bytes(nonce));
        let first = SshOptions {
            host: format!("first.{test_host}"),
            username: Some("review".into()),
            authentication: SshAuthentication::Password,
            ..SshOptions::default()
        };
        let second = SshOptions {
            host: format!("second.{test_host}"),
            authentication: SshAuthentication::KeyWithPassphrase,
            identity_file: Some("fixture-id".into()),
            ..first.clone()
        };
        let control = SshConnectionControl::default();
        for (options, value) in [(&first, "test-password"), (&second, "test-passphrase")] {
            let secret = SshSecret::new(value.to_owned(), std::env::current_exe()?)?;
            CredentialChange::Remember(secret).apply(options, &control)?;
        }
        assert_eq!(
            load(&first)?.as_ref().map(SshSecret::value),
            Some("test-password")
        );
        assert_eq!(
            load(&second)?.as_ref().map(SshSecret::value),
            Some("test-passphrase")
        );
        CredentialChange::Forget.apply(&first, &control)?;
        assert!(load(&first)?.is_none());
        assert_eq!(
            load(&second)?.as_ref().map(SshSecret::value),
            Some("test-passphrase")
        );
        CredentialChange::Forget.apply(&second, &control)?;
        assert!(load(&second)?.is_none());
        Ok(())
    }
}

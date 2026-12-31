//! A loopback SSH server, with no shell or access to the user's keys.
use oryxis_core::models::connection::Connection;
use oryxis_ssh::{HostKeyStatus, SshEngine};
use russh::{keys::ssh_key, server};
use std::sync::Arc;
use std::time::Duration;

struct Login(server::Auth);

impl server::Handler for Login {
    type Error = russh::Error;

    async fn auth_publickey(
        &mut self,
        user: &str,
        _: server::VerifiedPublicKey<'_>,
    ) -> Result<server::Auth, Self::Error> {
        assert_eq!(user, "fixture");
        Ok(std::mem::replace(
            &mut self.0,
            server::Auth::UnsupportedMethod,
        ))
    }
}

#[tokio::test]
async fn key_login_requires_full_success_on_a_fresh_transport() {
    let pair = |seed| {
        let secret = ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]);
        ssh_key::PrivateKey::new(secret.into(), "test").unwrap()
    };
    let mut config = server::Config::default();
    config.keys = vec![pair(1)];
    config.auth_rejection_time = Duration::ZERO;
    let config = Arc::new(config);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut conn = Connection::new("loopback", "127.0.0.1");
    conn.username = Some("fixture".into());
    conn.port = listener.local_addr().unwrap().port();
    let engine = SshEngine::new()
        .with_host_key_check(Arc::new(|_, _, _, _| HostKeyStatus::Known))
        .with_strict_host_key(true)
        .with_auth_timeout(Duration::from_secs(3));
    let pem = pair(2).to_openssh(ssh_key::LineEnding::LF).unwrap();
    let reject = |partial_success| server::Auth::Reject {
        proceed_with_methods: None,
        partial_success,
    };
    for (reply, expected) in [
        (server::Auth::Accept, true),
        (reject(true), false),
        (reject(false), false),
    ] {
        let serve = async {
            let (socket, _) = listener.accept().await.unwrap();
            let session = server::run_stream(config.clone(), socket, Login(reply))
                .await
                .unwrap();
            let _ = session.await;
        };
        let check = engine.verify_key_login(&conn, &pem, None);
        let (actual, ()) =
            tokio::time::timeout(Duration::from_secs(6), async { tokio::join!(check, serve) })
                .await
                .unwrap();
        assert_eq!(actual, expected);
    }
}

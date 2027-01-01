//! Install only the public half on an existing, authenticated SSH channel.
use super::*;
use crate::i18n::t;
use crate::state::{OverlayContent, OverlayState};
use crate::theme::OryxisColors;
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Widget as _};
use oryxis_ssh::SshSession;
use std::sync::{Arc, Weak};
use uuid::Uuid;

// The remote command is constant. Key bytes travel on stdin. Refuse links,
// serialize concurrent installs, and never bypass an existing restricted
// entry by adding the same key without its options.
const INSTALL: &str = r#"sh -c '
set -eu
umask 077
cd "${HOME:?}"
IFS=" " read -r kind blob
test -n "$blob"
test ! -L .ssh
mkdir -p .ssh
cd .ssh
mkdir .oryxis-key-lock
trap "rmdir .oryxis-key-lock" EXIT
f=authorized_keys
test ! -L "$f"
if test -e "$f"; then
    test -f "$f"
    # Match the key fields, not a comment. A matching restricted key
    # already grants only the access its owner intended.
    found=$(awk -v kind="$kind" -v blob="$blob" '\''
        /^[[:space:]]*#/ { next }
        { for (i=1; i<NF; i++) if ($i==kind && $(i+1)==blob) { print "yes"; exit } }
    '\'' "$f")
    if test "$found" = yes; then exit 0; fi
fi
printf "\n%s %s\n" "$kind" "$blob" >> "$f"
'"#;

fn public_line(input: &str) -> Option<(String, String)> {
    let line = input.trim();
    if line.contains(['\n', '\r']) {
        return None;
    }
    let key = ssh_key::PublicKey::from_openssh(line).ok()?;
    let encoded = key.to_openssh().ok()?;
    let mut fields = encoded.split_ascii_whitespace();
    let line = format!("{} {}\n", fields.next()?, fields.next()?);
    Some((line, key.fingerprint(ssh_key::HashAlg::Sha256).to_string()))
}

struct Live<'a> {
    pane: Uuid,
    id: Option<Uuid>,
    label: &'a str,
    ssh: &'a Arc<SshSession>,
}

impl Live<'_> {
    fn title(&self) -> String {
        format!("{} · {}", self.label, self.ssh.transport().login_target())
    }
}

fn section(label: &str) -> Element<'static, Message> {
    container(
        text(label.to_owned())
            .size(12)
            .color(OryxisColors::t().text_muted),
    )
    .padding(8)
    .boxed()
}

use crate::messages::{InstallMode, InstallReport, InstallTarget};
use oryxis_core::models::Connection;
use oryxis_ssh::SshEngine;

impl Oryxis {
    fn install_sessions(&self) -> Vec<Live<'_>> {
        let window = self.vaults.window_id();
        let here = self.vaults.cur();
        self.tabs
            .iter()
            .filter(|tab| tab.vault_or(window) == here.id)
            .flat_map(|tab| tab.pane_grid.panes.values())
            .filter_map(|pane| {
                let ssh = pane.term()?.session.as_ref()?.ssh()?;
                let id = pane.saved_conn_id();
                let label = here
                    .connections
                    .iter()
                    .find(|c| Some(c.id) == id)
                    .map_or(pane.label.as_str(), |c| c.label.as_str());
                (ssh.is_alive() && !ssh.transport().login_target().is_empty()).then_some(Live {
                    pane: pane.id,
                    id,
                    label,
                    ssh,
                })
            })
            .collect()
    }

    fn key_install_overlay(&mut self, content: OverlayContent) -> Task<Message> {
        let (x, y) = self
            .overlay
            .as_ref()
            .map(|o| (o.x, o.y))
            .unwrap_or_else(|| self.keynav_take_menu_anchor());
        self.overlay = Some(OverlayState { content, x, y });
        Task::none()
    }

    pub(super) fn open_key_targets(&mut self, id: Uuid) -> Task<Message> {
        self.key_install_overlay(OverlayContent::KeyTargets(id, String::new()))
    }

    pub(super) fn filter_key_targets(&mut self, query: String) -> Task<Message> {
        if let Some(OverlayState {
            content: OverlayContent::KeyTargets(_, search),
            ..
        }) = &mut self.overlay
        {
            *search = query;
        }
        Task::none()
    }

    pub(super) fn review_key_install(
        &mut self,
        id: Uuid,
        target: InstallTarget,
        revealed: bool,
    ) -> Task<Message> {
        self.key_install_overlay(OverlayContent::KeyReview(id, target, revealed))
    }

    fn key_cancel(&self) -> Element<'_, Message> {
        self.menu_item(
            iced_fonts::lucide::x(),
            t("cancel"),
            Message::Keys(KeysMessage::HideKeyMenu),
            OryxisColors::t().text_secondary,
        )
    }

    fn key_hosts(&self) -> Vec<&Connection> {
        let hidden = self.hidden_cloud_profile_ids();
        let mut hosts: Vec<_> = self
            .vaults
            .cur()
            .connections
            .iter()
            .filter(|c| {
                Self::host_can_console(c)
                    && !c
                        .cloud_ref
                        .as_ref()
                        .is_some_and(|r| hidden.contains(&r.profile_id))
            })
            .collect();
        hosts.sort_by_cached_key(|c| c.label.to_lowercase());
        hosts
    }

    fn saved_title(&self, c: &Connection) -> String {
        format!(
            "{} · {}",
            c.label,
            crate::util::host_address_label(c, self.effective_username(c).as_deref())
        )
    }

    pub(crate) fn key_targets_menu(&self, id: Uuid, query: &str) -> Element<'_, Message> {
        let mut rows = iced::widget::Column::<Element<'_, Message>>::new();
        let needle = query.trim().to_lowercase();
        let visible = |name: &str| name.to_lowercase().contains(&needle);
        let pick = |targets| Message::Keys(KeysMessage::ReviewInstall(id, targets, false));
        let color = OryxisColors::t().text_secondary;
        let mask = self.privacy_active_somewhere();
        let sessions = self.install_sessions();
        let hosts = self.key_hosts();
        let mut count = 0;
        for (i, live) in sessions.iter().enumerate() {
            let private = live
                .id
                .and_then(|id| hosts.iter().find(|c| c.id == id))
                .map_or(mask, |c| self.privacy_active(c));
            let title = if private {
                format!("SSH #{}", i + 1)
            } else {
                live.title()
            };
            if !visible(&title) {
                continue;
            }
            if count == 0 {
                rows = rows.push(section(t("tray_active_sessions")));
            }
            rows = rows.push(self.menu_item_owned(
                iced_fonts::lucide::server(),
                title,
                pick(InstallTarget::Live(Arc::downgrade(live.ssh))),
                OryxisColors::t().success,
            ));
            count += 1;
        }
        let mut header = false;
        for (i, host) in hosts.iter().enumerate() {
            let name = if self.privacy_active(host) {
                format!("{} #{}", t("host"), i + 1)
            } else {
                self.saved_title(host)
            };
            if !visible(&name) {
                continue;
            }
            if !header {
                rows = rows.push(section(t("hosts_section")));
                header = true;
            }
            rows = rows.push(self.menu_item_owned(
                iced_fonts::lucide::server(),
                name,
                pick(InstallTarget::Saved(host.id)),
                color,
            ));
            count += 1;
        }
        if count == 0 {
            rows = rows.push(section(t("cloud_discover_no_matches")));
        }
        let search = iced::widget::text_input(t("search"), query.to_owned())
            .padding(8)
            .size(13)
            .on_input(|s| Message::Keys(KeysMessage::FilterInstallTargets(s)));
        column![
            section(t("install_public_key")),
            search,
            scrollable(rows).height(((count.max(1) + 3) as f32 * 33.0).min(260.0)),
            self.key_cancel()
        ]
        .boxed()
    }

    pub(crate) fn key_review_menu(
        &self,
        id: Uuid,
        target: &InstallTarget,
        revealed: bool,
    ) -> Element<'_, Message> {
        let color = OryxisColors::t().text_secondary;
        let mut rows = column![self.menu_item(
            iced_fonts::lucide::arrow_left(),
            t("back"),
            Message::Keys(KeysMessage::PickInstallTarget(id)),
            color
        )];
        let Some(key) = self.vaults.cur().keys.iter().find(|k| k.id == id) else {
            return rows.push(self.key_cancel()).boxed();
        };
        let Some((line, fingerprint)) = public_line(&key.public_key) else {
            return rows
                .push(section(t("public_key_invalid_error")))
                .push(self.key_cancel())
                .boxed();
        };
        if self.privacy_active_somewhere() && !revealed {
            return rows
                .push(self.menu_item(
                    iced_fonts::lucide::eye(),
                    t("privacy_reveal"),
                    Message::Keys(KeysMessage::ReviewInstall(id, target.clone(), true)),
                    color,
                ))
                .push(self.key_cancel())
                .boxed();
        }
        let sessions = self.install_sessions();
        let live = match target {
            InstallTarget::Live(weak) => sessions
                .iter()
                .find(|s| Arc::as_ptr(s.ssh) == weak.as_ptr()),
            InstallTarget::Saved(host) => {
                let Some(conn) = self.key_hosts().into_iter().find(|c| c.id == *host) else {
                    return rows
                        .push(section(t("key_install_failed")))
                        .push(self.key_cancel())
                        .boxed();
                };
                let live = sessions
                    .iter()
                    .find(|s| s.id == Some(*host) && self.check_connection(s).is_some());
                if live.is_none() {
                    return rows
                        .push(section(&self.saved_title(conn)))
                        .push(self.key_cancel())
                        .push(self.menu_item(
                            iced_fonts::lucide::play(),
                            t("connect"),
                            Message::Keys(KeysMessage::ConnectInstallTarget(id, *host)),
                            color,
                        ))
                        .boxed();
                }
                live
            }
        };
        let Some(live) = live else {
            return rows
                .push(section(t("no_active_session")))
                .push(self.key_cancel())
                .boxed();
        };
        let details = format!(
            "{}\n{}\n~/.ssh/authorized_keys\n\n{}",
            key.label,
            fingerprint,
            live.title()
        );
        rows = rows
            .push(
                scrollable(container(text(details).size(13)).padding(8))
                    .height(155)
                    .boxed(),
            )
            .push(self.key_cancel());
        let action = |mode| {
            Message::Keys(KeysMessage::InstallPublicKey(
                id,
                Arc::downgrade(live.ssh),
                line.clone(),
                mode,
            ))
        };
        let check = self
            .check_connection(live)
            .filter(|_| key.has_private && !key.algorithm.is_security_key());
        if let Some(conn) = &check {
            let switch = live.id == Some(conn.id) && conn.identity_id.is_none();
            if switch {
                rows = rows.push(self.menu_item(
                    iced_fonts::lucide::check(),
                    t("key_install_switch"),
                    action(InstallMode::Switch),
                    OryxisColors::t().accent,
                ));
            }
            rows = rows.push(self.menu_item(
                iced_fonts::lucide::key_round(),
                t("key_install_verify"),
                action(InstallMode::Verify),
                if switch {
                    color
                } else {
                    OryxisColors::t().accent
                },
            ));
        }
        rows.push(self.menu_item(
            iced_fonts::lucide::upload(),
            t("key_install_only"),
            action(InstallMode::Only),
            if check.is_some() {
                color
            } else {
                OryxisColors::t().accent
            },
        ))
        .boxed()
    }

    pub(super) fn connect_key_target(&mut self, id: Uuid, host: Uuid) -> Task<Message> {
        if self.vaults.cur().keys_ui.pending_install.is_some()
            || !self.key_hosts().iter().any(|c| c.id == host)
        {
            self.set_toast_secs(t("key_install_failed").to_owned(), 6);
            return Task::none();
        }
        let window = self.cur_window();
        self.overlay = None;
        let vault = self.vaults.cur_mut();
        vault.keys_ui.context_menu = None;
        vault.keys_ui.pending_install = Some((id, host, window));
        self.update(Message::Ssh(crate::app::SshMessage::ConnectSavedHost(host)))
    }

    /// The ordinary SSH dial never authorizes a write. Require another
    /// explicit action after showing the authenticated account.
    pub(crate) fn resume_key_review(&mut self) -> Option<Task<Message>> {
        let (key, host, window) = self.vaults.cur_mut().keys_ui.pending_install.take()?;
        if self.vault_of_window(window) != self.vaults.current_id()
            || self.vaults.cur().vault_ui.state != crate::state::VaultState::Unlocked
        {
            return None;
        }
        Some(self.run_in_window(window, move |app| {
            let size = app.cur_window_size();
            app.float_window = window;
            app.overlay = Some(OverlayState {
                content: OverlayContent::KeyReview(key, InstallTarget::Saved(host), false),
                x: (size.width / 2.0 - 220.0).max(0.0),
                y: (size.height / 2.0 - 195.0).max(0.0),
            });
            Task::none()
        }))
    }

    fn check_connection(&self, live: &Live<'_>) -> Option<Connection> {
        let mut conn = self.pane_origin_connection(live.pane)?.clone();
        self.apply_group_inheritance(&mut conn);
        (SshEngine::login_target_for(&conn) == live.ssh.transport().login_target()).then_some(conn)
    }

    pub(super) fn install_public_key(
        &mut self,
        id: Uuid,
        session: Weak<SshSession>,
        line: String,
        mode: InstallMode,
    ) -> Task<Message> {
        self.overlay = None;
        self.vaults.cur_mut().keys_ui.context_menu = None;
        let vault = self.vaults.cur();
        let Some(key) = vault.keys.iter().find(|k| k.id == id) else {
            return Task::none();
        };
        let live = self.install_sessions();
        if vault.keys_ui.install_task.is_some() {
            self.set_toast_secs(t("in_progress").to_owned(), 4);
            return Task::none();
        }
        if vault.vault_ui.state != crate::state::VaultState::Unlocked
            || public_line(&key.public_key).is_none_or(|(value, _)| value != line)
        {
            self.set_toast_secs(t("key_install_failed").to_owned(), 6);
            return Task::none();
        }
        let pem = if mode == InstallMode::Only {
            None
        } else {
            let Some(pem) = vault
                .store
                .as_ref()
                .and_then(|store| store.get_key_private(&id).ok().flatten())
                .map(zeroize::Zeroizing::new)
                .filter(|pem| {
                    key.has_private
                        && !key.algorithm.is_security_key()
                        && SshEngine::key_matches_public(pem, &line)
                })
            else {
                self.set_toast_secs(t("key_install_failed").to_owned(), 6);
                return Task::none();
            };
            Some(pem)
        };
        let Some(target) = live.iter().find(|l| Arc::as_ptr(l.ssh) == session.as_ptr()) else {
            self.set_toast_secs(t("key_install_failed").to_owned(), 6);
            return Task::none();
        };
        let check = if pem.is_some() {
            let Some(mut conn) = self.check_connection(target) else {
                self.set_toast_secs(t("key_install_failed").to_owned(), 6);
                return Task::none();
            };
            if mode == InstallMode::Switch
                && (target.id != Some(conn.id) || conn.identity_id.is_some())
            {
                self.set_toast_secs(t("key_install_failed").to_owned(), 6);
                return Task::none();
            }
            let (engine, resolver) = self.unattended_transport(&mut conn);
            Some((conn, engine, resolver))
        } else {
            None
        };
        let vault_id = vault.id;
        let token = Uuid::new_v4();
        let mut report = InstallReport {
            token,
            key: id,
            version: key.updated_at,
            mode,
            installed: false,
            verified: false,
            candidate: None,
        };
        let (task, handle) = Task::perform(
            async move {
                let Some(ssh) = session.upgrade() else {
                    return report;
                };
                report.installed = ssh.is_alive()
                    && ssh
                        .exec_capture(
                            INSTALL,
                            Some(line.into_bytes()),
                            std::time::Duration::from_secs(15),
                        )
                        .await
                        .is_some_and(|r| r.exit_code == 0);
                if report.installed
                    && let (Some((conn, engine, resolver)), Some(pem)) = (check, pem)
                {
                    report.verified = engine
                        .verify_key_login(&conn, &pem, resolver.as_ref())
                        .await;
                    if report.verified && mode == InstallMode::Switch {
                        report.candidate =
                            Some((conn.id, conn.updated_at, SshEngine::login_target_for(&conn)));
                    }
                }
                report
            },
            move |report| {
                Message::ForVault(
                    vault_id,
                    Box::new(Message::Keys(KeysMessage::InstallFinished(report))),
                )
            },
        )
        .abortable();
        self.vaults.cur_mut().keys_ui.install_task = Some((token, handle.abort_on_drop()));
        task
    }

    pub(super) fn finish_install(&mut self, report: InstallReport) -> Task<Message> {
        let vault = self.vaults.cur_mut();
        if vault.vault_ui.state != crate::state::VaultState::Unlocked
            || vault
                .keys_ui
                .install_task
                .as_ref()
                .is_none_or(|(token, _)| *token != report.token)
        {
            return Task::none();
        }
        vault.keys_ui.install_task = None;
        let switched = report.mode == InstallMode::Switch
            && report.installed
            && report.verified
            && self.switch_verified_host(&report).is_some();
        let message = install_status(&report, switched);
        self.set_toast_secs(message, 9);
        Task::none()
    }

    fn switch_verified_host(&mut self, report: &InstallReport) -> Option<()> {
        let (id, version, login) = report.candidate.as_ref()?;
        let vault = self.vaults.cur();
        // A terminal can hide the drawer while its form still exists.
        let editing = vault.panels.host_panel && vault.editor_form.editing_id == Some(*id);
        let was_dirty = editing && self.editor_autosave_dirty();
        let vault = self.vaults.cur();
        let host = vault
            .connections
            .iter()
            .find(|c| c.id == *id && c.updated_at == *version)?;
        if editing && (self.editor_group_pending() || !same_editor_target(&vault.editor_form, host)) {
            return None;
        }
        let key = vault
            .keys
            .iter()
            .find(|k| k.id == report.key && k.updated_at == report.version && k.has_private)?;
        let mut effective = host.clone();
        self.apply_group_inheritance(&mut effective);
        if effective.identity_id.is_some() || SshEngine::login_target_for(&effective) != *login {
            return None;
        }
        let now = chrono::Utc::now();
        if !vault
            .store
            .as_ref()?
            .use_verified_key(host, key, now)
            .ok()?
        {
            return None;
        }
        let host = self
            .vaults
            .cur_mut()
            .connections
            .iter_mut()
            .find(|c| c.id == *id)?;
        host.auth_method = oryxis_core::models::connection::AuthMethod::Key;
        host.key_id = Some(report.key);
        host.updated_at = now;
        if editing {
            self.editor_follow_verified_key(report.key, was_dirty);
        }
        Some(())
    }
}

// Compare the raw fields before group inheritance. A draft for a different
// login must never acquire a key verified against the saved target.
fn same_editor_target(form: &crate::state::ConnectionForm, host: &Connection) -> bool {
    form.protocol == host.protocol
        && form.hostname == host.hostname
        && form.port.parse::<u16>() == Ok(host.port)
        && form.username == host.username.as_deref().unwrap_or_default()
        && form.selected_identity.is_none()
}

fn install_status(report: &InstallReport, switched: bool) -> String {
    if !report.installed {
        return t("key_install_failed").into();
    }
    let mut status = vec![t("key_installed")];
    if report.mode != InstallMode::Only {
        status.push(t(if report.verified {
            "key_verified"
        } else {
            "key_verify_failed"
        }));
    }
    if report.mode == InstallMode::Switch {
        status.push(t(if switched {
            "key_switched"
        } else {
            "key_unchanged"
        }));
    }
    status.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_editor_allows_verified_key_unless_login_changed() {
        let host = Connection::new("Server", "example.org");
        let mut form = crate::state::ConnectionForm {
            editing_id: Some(host.id),
            label: "Unsaved name".into(),
            hostname: host.hostname.clone(),
            port: host.port.to_string(),
            protocol: host.protocol,
            username: String::new(),
            ..Default::default()
        };
        assert!(same_editor_target(&form, &host));
        form.username = "other".into();
        assert!(!same_editor_target(&form, &host));
        form.username.clear();
        form.port = "2222".into();
        assert!(!same_editor_target(&form, &host));
        form.port = host.port.to_string();
        form.selected_identity = Some("Work".into());
        assert!(!same_editor_target(&form, &host));
    }

    #[test]
    fn verify_only_with_the_selected_key_pair() {
        let pair = |seed| {
            let secret = ssh_key::private::Ed25519Keypair::from_seed(&[seed; 32]);
            ssh_key::PrivateKey::new(secret.into(), "test").unwrap()
        };
        let key = pair(1);
        let pem = key.to_openssh(ssh_key::LineEnding::LF).unwrap();
        let line = public_line(&key.public_key().to_openssh().unwrap())
            .unwrap()
            .0;
        assert!(SshEngine::key_matches_public(&pem, &line));
        assert!(!SshEngine::key_matches_public(
            &pem,
            &pair(2).public_key().to_openssh().unwrap()
        ));
        assert!(!SshEngine::key_matches_public("invalid", &line));
    }

    #[test]
    fn failed_verification_reports_install_without_switching() {
        let report = InstallReport {
            token: Uuid::new_v4(),
            key: Uuid::new_v4(),
            version: chrono::Utc::now(),
            mode: InstallMode::Switch,
            installed: true,
            verified: false,
            candidate: None,
        };
        let status = install_status(&report, false);
        assert!(status.contains(t("key_installed")));
        assert!(status.contains(t("key_verify_failed")));
        assert!(status.contains(t("key_unchanged")));
        assert!(!status.contains(t("key_switched")));
    }

    #[test]
    fn install_strips_comments_and_rejects_multiple_keys() {
        let private =
            ssh_key::PrivateKey::random(&mut rand010::rng(), ssh_key::Algorithm::Ed25519).unwrap();
        let public = private.public_key().to_openssh().unwrap();
        let (line, _) = public_line(&format!("{public} some comment $(false)")).unwrap();
        assert_eq!(line, format!("{public}\n"));
        assert!(public_line(&format!("{public}\n{public}")).is_none());
        assert!(public_line("-----BEGIN OPENSSH PRIVATE KEY-----").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn install_preserves_entries_and_restrictions_and_refuses_links() {
        use std::{
            io::Write,
            os::unix::fs::{PermissionsExt, symlink},
            process::{Command, Stdio},
        };
        let home = tempfile::tempdir().unwrap();
        let run = || {
            let mut child = Command::new("sh")
                .args(["-c", INSTALL])
                .env("HOME", home.path())
                .stdin(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(b"ssh-ed25519 TEST\n")
                .unwrap();
            child.wait().unwrap().success()
        };
        let file = home.path().join(".ssh/authorized_keys");
        assert!(run());
        assert_eq!(file.metadata().unwrap().permissions().mode() & 0o777, 0o600);
        assert!(run());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap().trim(),
            "ssh-ed25519 TEST"
        );
        let restricted = "command=\"echo hello\" ssh-ed25519 TEST admin";
        std::fs::write(&file, restricted).unwrap();
        assert!(run());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), restricted);
        std::fs::write(&file, "ssh-ed25519 OTHER").unwrap();
        assert!(run());
        assert_eq!(
            std::fs::read_to_string(&file).unwrap(),
            "ssh-ed25519 OTHER\nssh-ed25519 TEST\n"
        );
        std::fs::remove_file(&file).unwrap();
        let other = home.path().join("other");
        symlink(&other, &file).unwrap();
        assert!(!run());
        assert!(!other.exists());
    }
}

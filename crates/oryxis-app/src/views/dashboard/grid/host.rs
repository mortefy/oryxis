//! Dashboard grid: host cards. Split out of views/dashboard/grid/mod.rs.

use super::*;

const CARD_RADIUS: f32 = 10.0;
const CARD_EDGE: f32 = 1.0;

impl Oryxis {
    /// The card's second line while a search is only answered by the
    /// host's note: the matching line, so the card says why it is there.
    /// Privacy Mode redacts it like the label, with the same hover reveal.
    pub(super) fn note_match_subtitle(
        &self,
        conn: &oryxis_core::models::Connection,
        username: Option<&str>,
        idx: usize,
        privacy_terms: &[String],
    ) -> Option<String> {
        let needle = self.cur_nav().host_search.to_lowercase();
        let line = crate::util::note_search_excerpt(
            conn,
            &self.vaults.cur().custom_fields,
            username,
            &needle,
        )?;
        Some(if self.privacy_active(conn) && self.cur_nav().hover.card != Some(idx) {
            crate::widgets::redact_for_display(&line, privacy_terms, self.privacy_classes())
        } else {
            line
        })
    }

    /// One host card, exactly as the grid / list renders it (icon
    /// badge, privacy redaction, edit and menu buttons, right-click menu,
    /// connect on press). Shared with the tree view mode, which
    /// indents the same card per level.
    pub(crate) fn dashboard_host_card<'a>(
        &'a self,
        idx: usize,
        privacy_terms: &[String],
    ) -> (Element<'a, Message>, Color) {
        let conn = &self.vaults.cur().connections[idx];
        // Privacy Mode also redacts the LABEL (issue #78): labels
        // routinely embed the hostname or IP, which made the card
        // leak what the subtitle mask hides. Same hover reveal as
        // the address; the icon badge takes the redacted label too
        // so Initials style can't leak the leading letters.
        let display_label = if self.privacy_active(conn) && self.cur_nav().hover.card != Some(idx) {
            crate::widgets::redact_for_display(&conn.label, privacy_terms, self.privacy_classes())
        } else {
            conn.label.clone()
        };
        let is_connected = self.tabs.iter().any(|t| t.label == conn.label);
        let auth_label = crate::util::auth_method_label(&conn.auth_method);
        // The login the dial will use (folder default, identity), not
        // the raw field: it names the card and hints the OS badge. A
        // host inheriting its user from the folder showed root here
        // while dialling as the folder said (issue #242).
        let username = self.effective_username(conn);
        // Address shown only when the (off-by-default) setting is on,
        // so addresses stay out of screenshots / screen shares by
        // default. Port 22 is the SSH default, so it's always omitted.
        let subtitle = if let Some(note) =
            self.note_match_subtitle(conn, username.as_deref(), idx, privacy_terms)
        {
            note
        } else if self.vaults.cur().prefs.show_host_address {
            use oryxis_core::models::connection::ConnectionProtocol;
            // Shared with the tab strip's second line, so the two
            // surfaces render the same address for the same host.
            let address = crate::util::host_address_label(conn, username.as_deref());
            // Privacy Mode masks the address behind muted blocks,
            // revealed when the card is hovered. The auth method label
            // is not sensitive, so it stays readable.
            let address = if self.privacy_active(conn) && self.cur_nav().hover.card != Some(idx) {
                crate::widgets::mask_blocks(&address)
            } else {
                address
            };
            // Serial has no auth method to append; the line params
            // shown in `address` are the whole subtitle. A remote
            // desktop shows its kind (RDP/VNC) instead of an SSH auth
            // method.
            match conn.protocol {
                // Serial, Raw and Local have no auth method to append:
                // what `address` already shows (line params, endpoint,
                // shell) is the whole subtitle.
                ConnectionProtocol::Serial
                | ConnectionProtocol::Raw
                | ConnectionProtocol::Local => address,
                ConnectionProtocol::RemoteDesktop => {
                    format!("{} · {}", address, conn.rd_kind)
                }
                _ => format!("{} · {}", address, auth_label),
            }
        } else {
            auth_label.to_string()
        };

        // Resolve icon + brand color from detected OS (if any). Disconnected
        // hosts use the icon color. Connected ones use the brand color or
        // success green as fallback.
        let default_fallback = if is_connected {
            OryxisColors::t().success
        } else {
            OryxisColors::t().icon_color()
        };
        let (os_glyph, icon_color) = crate::os_icon::resolve_for(
            conn.detected_os.as_deref(),
            conn.custom_icon.as_deref(),
            conn.custom_color.as_deref(),
            username.as_deref(),
            default_fallback,
        );
        // Fixed 32x32 badge. Shape and color come from the per-host
        // override (icon_style + color) when set; otherwise fall back
        // to the global default_host_icon setting and the OS-derived
        // brand color. Initials style ignores the glyph and renders
        // the leading letters of the label instead.
        let host_style = crate::widgets::resolve_host_icon_style(
            conn.icon_style.as_deref(),
            &self.vaults.cur().prefs.default_host_icon,
        );
        let badge_color = conn.custom_color.as_deref()
            .or(conn.color.as_deref())
            .and_then(crate::widgets::parse_hex_color)
            .unwrap_or(icon_color);
        let glyph_el: Element<'_, Message> = os_glyph.view(18.0, Color::WHITE);
        let icon_box = crate::widgets::host_icon(
            host_style,
            badge_color,
            &display_label,
            Some(glyph_el),
            32.0,
        );

        // Multi-selection (issue #230): the card wears the selected
        // fill and accent border whenever it is in the selection, and its
        // leading check appears ONLY while the multi-select mode is on.
        // The check is the mode's chrome, not a rule of the grid: outside
        // the mode the selection already reads through the card's own
        // fill, and a box on every host of a list nobody put into
        // selection mode is noise. It is deliberately not tied to hover
        // either: the check and the gaps around it take 34 px of row
        // width, so a hover-driven one would slide every label sideways
        // under a moving cursor.
        let selected = self.cur_nav().dash_selection.contains(conn.id);
        let checking = self.cur_nav().dash_multi_select;
        let dragging_this = self
            .card_drag
            .as_ref()
            .is_some_and(|d| d.active && d.ids.contains(&conn.id));
        let rtl = crate::i18n::is_rtl_layout();
        // Two 38 px buttons, their 2 px gap and the overlay's 4 px inset.
        // Keep the same room for the group label when the buttons hide.
        let pad_trailing = 82.0_f32;
        let card_padding = if rtl {
            Padding { top: 8.0, right: 2.0, bottom: 8.0, left: pad_trailing }
        } else {
            Padding { top: 8.0, right: pad_trailing, bottom: 8.0, left: 2.0 }
        };

        // Cloud-origin badge: small brand glyph that used to sit
        // inline with the label (and got clipped on long names).
        // Moved to the LEADING edge of the subtitle row so it
        // never competes with the title for horizontal space.
        // Stored as (brand_key, badge_color, is_orphan) so the
        // glyph can be re-resolved at the use site instead of
        // moved out of a shared tuple (`BrandIcon::view` consumes
        // self and `BrandIcon` doesn't impl Clone).
        let cloud_decoration: Option<(&'static str, Color, bool)> =
            conn.cloud_ref.as_ref().map(|cr| {
                let provider = self
                    .vaults.cur().cloud_profiles
                    .iter()
                    .find(|p| p.id == cr.profile_id)
                    .map(|p| p.provider.as_str())
                    .unwrap_or("cloud");
                let brand_key = crate::os_icon::provider_brand_key(provider);
                let is_orphan = cr.orphaned_at.is_some();
                let (_brand_glyph, brand_color_default) = crate::os_icon::provider_icon(
                    brand_key,
                    OryxisColors::t().accent,
                );
                let badge_color = if is_orphan {
                    OryxisColors::t().text_muted
                } else {
                    brand_color_default
                };
                (brand_key, badge_color, is_orphan)
            });

        let label_color = match &cloud_decoration {
            Some((_, _, true)) => OryxisColors::t().text_muted,
            _ => OryxisColors::t().text_primary,
        };
        let label_el: Element<'_, Message> = if let Some((_, _, true)) = &cloud_decoration {
            // Orphan: keep the pill next to the label so the user
            // sees it at the title's eye level.
            let muted = OryxisColors::t().text_muted;
            let pill = container(
                text(t("host_orphan_label"))
                    .size(9)
                    .color(OryxisColors::t().text_muted),
            )
            .padding(Padding {
                top: 1.0,
                right: 6.0,
                bottom: 1.0,
                left: 6.0,
            })
            .style(move |_| container::Style {
                background: Some(Background::Color(Color { a: 0.10, ..muted })),
                border: Border {
                    radius: Radius::from(6.0),
                    color: Color { a: 0.30, ..muted },
                    width: 1.0,
                },
                ..Default::default()
            });
            dir_row(vec![
                text(display_label.clone())
                    .size(13)
                    .color(label_color)
                    .wrapping(iced::widget::text::Wrapping::None)
                    .boxed(),
                Space::new().width(6).boxed(),
                pill.boxed(),
            ])
            .align_y(iced::Alignment::Center)
            .boxed()
        } else {
            text(display_label.clone())
                .size(13)
                .color(label_color)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed()
        };

        // Subtitle row carries the brand badge on its leading edge
        // when this host is cloud-sourced. Manual hosts get just
        // the subtitle text (no leading gap).
        let subtitle_el: Element<'_, Message> = match &cloud_decoration {
            Some((brand_key, color, _)) => {
                let glyph = crate::os_icon::custom_icon_glyph(brand_key);
                dir_row(vec![
                    glyph.view(10.0, *color),
                    Space::new().width(6).boxed(),
                    text(subtitle)
                        .size(10)
                        .color(OryxisColors::t().text_muted)
                        .wrapping(iced::widget::text::Wrapping::None)
                        .boxed(),
                ])
                .align_y(iced::Alignment::Center)
                .boxed()
            }
            None => text(subtitle)
                .size(10)
                .color(OryxisColors::t().text_muted)
                .wrapping(iced::widget::text::Wrapping::None)
                .boxed(),
        };

        // The row's leading cells. The selection check lives IN the row,
        // in front of the icon badge (issue #230): it never covers the
        // host's own icon, it lines up with the icon the way a list
        // control's checkbox does, and the inset keeps it clear of the
        // card's rounded corner. Its press is its own button - iced hands
        // an event to the innermost widget first and `Button::update`
        // forwards to its content before reacting, so the card never sees
        // a press that landed on the check.
        let mut row_cells: Vec<Element<'_, Message>> = Vec::new();
        if checking {
            row_cells.push(Space::new().width(6).boxed());
            row_cells.push(crate::widgets::card_select_check(
                selected,
                Message::Tabs(TabsMessage::CardSelectToggle(conn.id)),
            ));
            row_cells.push(Space::new().width(10).boxed());
        }
        row_cells.push(icon_box);
        if self.vaults.cur().pinned_hosts.contains(&conn.id) {
            row_cells.push(Space::new().width(5).boxed());
            row_cells.push(iced_fonts::lucide::pin().size(12).color(OryxisColors::t().accent).boxed());
        }
        row_cells.push(Space::new().width(8).boxed());
        row_cells.push(
            iced::widget::Column::with_children(vec![
                label_el,
                Space::new().height(2).boxed(),
                subtitle_el,
            ])
            .width(Length::Fill)
            .align_x(crate::widgets::dir_align_x())
            .clip(true)
            .boxed(),
        );

        // A card in an active drag loses its press: the fork's `button`
        // publishes on a release only while `on_press` is set in that
        // frame, so a drag abandoned back over its own card cannot dial
        // the host (the guard is the tree, not the timing between the
        // global release and the button).
        let card_btn = button(
            container(dir_row(row_cells).align_y(iced::Alignment::Center))
                .padding(card_padding),
        )
        .on_press_maybe(
            (!dragging_this).then_some(Message::Tabs(TabsMessage::CardPressed(idx))),
        )
        .width(Length::Fill)
        .style(move |_, status| {
            let bg = match status {
                _ if selected => OryxisColors::t().bg_selected,
                BtnStatus::Hovered => OryxisColors::t().bg_hover,
                BtnStatus::Pressed => OryxisColors::t().bg_selected,
                _ => OryxisColors::t().bg_surface,
            };
            // Same rounded card in grid and list mode: list mode is just
            // a single column with a small gap (History-style rows), so
            // each card stays independently rounded (radius matches the
            // accent wash) instead of a connected divider list. The
            // keyboard-selection highlight is drawn as an outer ring in
            // the assembly, not here.
            let (bc, bw) = match status {
                _ if selected => (OryxisColors::t().accent, 1.5),
                BtnStatus::Hovered => (OryxisColors::t().accent, 1.5),
                BtnStatus::Pressed => (OryxisColors::t().accent, 2.0),
                _ => (OryxisColors::t().border, CARD_EDGE),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border { radius: Radius::from(CARD_RADIUS), color: bc, width: bw },
                ..Default::default()
            }
        });

        // The button captures the press and a scrolled grid makes draw-time
        // rects wrong by the scroll offset. Record the hit where iced
        // translates the cursor (the SFTP rows' lesson, issue #127).
        // Only the connect surface can start a drag. Keep the actions
        // outside its hit reporter even when the cursor moves on press.
        let card = crate::widgets::press_hit_reporter(card_btn.boxed(), self.card_press.clone(), conn.id);
        let actions = self.card_actions(Message::Tabs(TabsMessage::ShowCardMenu(idx)), 40);
        let card_element = if let Some(badge) = self.host_group_badge(idx, privacy_terms, true) {
            // Keep the label still when the hover border thickens.
            let corner = container(badge)
                .width(Length::Fill)
                .align_x(if rtl {
                    iced::alignment::Horizontal::Left
                } else {
                    iced::alignment::Horizontal::Right
                })
                .padding(CARD_EDGE);
            let card = iced::widget::stack![card, corner].boxed();
            let below = iced::widget::column![Space::new().height(17), actions].boxed();
            crate::widgets::card_trailing_overlay(card, below)
        } else {
            crate::widgets::card_trailing_overlay(card, actions)
        };

        // Wrap in MouseArea for hover tracking and right-click
        let wrapped = MouseArea::new(card_element)
            .on_enter(Message::Tabs(TabsMessage::CardHovered(idx)))
            .on_exit(Message::Tabs(TabsMessage::CardUnhovered(idx)))
            .on_right_press(Message::Tabs(TabsMessage::ShowCardMenu(idx)));

        (
            container(wrapped).width(Length::Fill).clip(true).boxed(),
            badge_color,
        )
    }

    pub(super) fn host_group_badge(&self, idx: usize, terms: &[String], corner: bool) -> Option<Element<'static, Message>> {
        let conn = &self.vaults.cur().connections[idx];
        let id = conn.group_id?;
        let groups = &self.vaults.cur().groups;
        let group = groups.iter().find(|g| g.id == id)?;
        let display = |s: String| {
            if self.privacy_active(conn) && self.cur_nav().hover.card != Some(idx) {
                crate::widgets::redact_for_display(&s, terms, self.privacy_classes())
            } else {
                s
            }
        };
        let path = display(oryxis_core::models::Group::path_of(groups, id));
        let rtl = crate::i18n::is_rtl_layout();
        let outer = CARD_RADIUS - CARD_EDGE;
        let radius = if !corner {
            Radius::from(5.0)
        } else if rtl {
            Radius { top_left: outer, top_right: 0.0, bottom_left: 0.0, bottom_right: 8.0 }
        } else {
            Radius { top_left: 0.0, top_right: outer, bottom_left: 8.0, bottom_right: 0.0 }
        };
        let badge = container(text(display(group.label.clone()))
            .size(10)
            .wrapping(iced::widget::text::Wrapping::None)
            .ellipsis(iced::widget::text::Ellipsis::End)
            .color(OryxisColors::t().text_secondary))
            .padding(if corner { [2, 8] } else { [0, 5] })
            .style(move |_| container::Style {
                background: Some(Background::Color(Color { a: 0.10, ..OryxisColors::t().accent })),
                border: Border { radius, ..Default::default() },
                ..Default::default()
            });
        let slot = container(badge).width(78).align_x(if rtl {
            iced::alignment::Horizontal::Left
        } else {
            iced::alignment::Horizontal::Right
        }).clip(true).boxed();
        Some(crate::views::terminal::icon_tooltip_owned(slot, path))
    }
}

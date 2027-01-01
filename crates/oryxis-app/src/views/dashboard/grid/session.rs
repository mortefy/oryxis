//! Dashboard grid: session cards. Split out of views/dashboard/grid/mod.rs.

use super::*;
impl Oryxis {
    /// One session-group card: primary click opens the saved arrangement;
    /// hovering reveals floating edit / delete icons (the per-card action
    /// convention). Distinct `boxes` glyph + the group's own color set it
    /// apart from host cards.
    pub(crate) fn session_group_card<'a>(
        &'a self,
        idx: usize,
        group: &'a oryxis_core::models::SessionGroup,
    ) -> (Element<'a, Message>, Color) {
        let rtl = crate::i18n::is_rtl_layout();
        let bg_color = group
            .color
            .as_deref()
            .and_then(crate::os_icon::parse_hex_color)
            .unwrap_or_else(|| OryxisColors::t().icon_color());

        // Custom icon when the user picked one, else the default group glyph.
        let glyph = group
            .icon_style
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(crate::os_icon::custom_icon_glyph)
            .unwrap_or(BrandIcon::Glyph(iced_fonts::lucide::boxes()));
        let host_style = crate::widgets::resolve_host_icon_style(
            None,
            &self.vaults.cur().prefs.default_host_icon,
        );
        let icon_box = crate::widgets::host_icon(
            host_style,
            bg_color,
            &group.label,
            Some(glyph.view(18.0, Color::WHITE)),
            32.0,
        );

        let panes = count_leaves(&group.layout);
        let subtitle = format!("{} {}", panes, t("session_group_panes"));
        let label_el = text::<iced::Theme>(group.label.clone())
            .size(13)
            .color(OryxisColors::t().text_primary)
            .wrapping(iced::widget::text::Wrapping::None);
        let subtitle_el = text::<iced::Theme>(subtitle)
            .size(10)
            .color(OryxisColors::t().text_muted)
            .wrapping(iced::widget::text::Wrapping::None);

        // Same padding as the manual-folder card: 2 px leading so the
        // icon lines up with folder / host cards in the shared grid,
        // 44 px trailing to reserve the menu overlay slot.
        let card_padding = if rtl {
            Padding { top: 8.0, right: 2.0, bottom: 8.0, left: 44.0 }
        } else {
            Padding { top: 8.0, right: 44.0, bottom: 8.0, left: 2.0 }
        };
        let card_btn = button(
            container(
                dir_row(vec![
                    icon_box,
                    Space::new().width(8).boxed(),
                    iced::widget::Column::<iced::Element<'_, _>>::with_children(vec![
                        label_el.boxed(),
                        Space::new().height(2).boxed(),
                        subtitle_el.boxed(),
                    ])
                    .width(Length::Fill)
                    .align_x(dir_align_x())
                    .clip(true)
                    .boxed(),
                ])
                .align_y(iced::Alignment::Center),
            )
            .padding(card_padding),
        )
        .on_press(Message::SessionGroup(SessionGroupMessage::OpenSessionGroup(idx)))
        .width(Length::Fill)
        .style(move |_, status| {
            let (bg, bc, bw) = match status {
                BtnStatus::Hovered => (OryxisColors::t().bg_hover, OryxisColors::t().accent, 1.5),
                BtnStatus::Pressed => (OryxisColors::t().bg_selected, OryxisColors::t().accent, 2.0),
                _ => (OryxisColors::t().bg_surface, OryxisColors::t().border, 1.0),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                border: Border { radius: Radius::from(10.0), color: bc, width: bw },
                ..Default::default()
            }
        });

        let trailing = self.card_actions(Message::SessionGroup(SessionGroupMessage::ShowSessionGroupMenu(idx)), 40);
        let card_element = crate::widgets::card_trailing_overlay(card_btn.boxed(), trailing);

        let wrapped = MouseArea::new(card_element)
            .on_enter(Message::SessionGroup(SessionGroupMessage::SessionGroupCardHovered(idx)))
            .on_exit(Message::SessionGroup(SessionGroupMessage::SessionGroupCardUnhovered(idx)))
            .on_right_press(Message::SessionGroup(SessionGroupMessage::ShowSessionGroupMenu(idx)));

        (
            container(wrapped).width(Length::Fill).clip(true).boxed(),
            bg_color,
        )
    }
}

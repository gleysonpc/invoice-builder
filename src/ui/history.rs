//! Sidebar with the saved invoices.

use gpui::prelude::FluentBuilder;
use gpui::*;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::{h_flex, v_flex, ActiveTheme, Sizable, StyledExt};

use crate::model::format_money;

use super::app::InvoiceApp;

impl InvoiceApp {
    pub(super) fn render_history(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, hover, active, sidebar_bg) = (
            theme.sidebar_border,
            theme.muted_foreground,
            theme.sidebar_accent,
            theme.sidebar_accent,
            theme.sidebar,
        );

        let entries = self.history.iter().enumerate().map(|(index, entry)| {
            let number = entry.number.clone();
            let is_loaded = self.loaded_number.as_deref() == Some(entry.number.as_str());
            let confirming = self.confirm_delete.as_deref() == Some(entry.number.as_str());
            let (open_number, dup_number, del_number) = (number.clone(), number.clone(), number.clone());

            v_flex()
                .gap_1()
                .p_2()
                .rounded_md()
                .when(is_loaded, |d| d.bg(active))
                .child(
                    v_flex()
                        .id(("history-open", index))
                        .cursor_pointer()
                        .rounded_md()
                        .hover(move |s| s.bg(hover))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.open_history(&open_number, window, cx)
                        }))
                        .child(
                            h_flex()
                                .justify_between()
                                .child(div().font_semibold().child(format!("#{}", entry.number)))
                                .child(div().text_sm().child(format_money(entry.total))),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(muted)
                                .child(format!(
                                    "{}  {}",
                                    entry.issue_date,
                                    if entry.client_name.is_empty() { "(no client)" } else { entry.client_name.as_str() }
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new(("history-dup", index))
                                .xsmall()
                                .ghost()
                                .label("Duplicate")
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    this.duplicate_history(&dup_number, window, cx)
                                })),
                        )
                        .child({
                            let button = Button::new(("history-del", index)).xsmall().ghost();
                            let button = if confirming { button.danger().label("Confirm delete") } else { button.label("Delete") };
                            button.on_click(cx.listener(move |this, _, _, cx| this.delete_history(&del_number, cx)))
                        }),
                )
        });

        v_flex()
            .w(px(280.))
            .h_full()
            .flex_shrink_0()
            .bg(sidebar_bg)
            .border_r_1()
            .border_color(border)
            .child(
                v_flex()
                    .gap_2()
                    .p_4()
                    .child(div().text_lg().font_semibold().child("Invoice Builder"))
                    .child(
                        Button::new("new-invoice")
                            .primary()
                            .label("New invoice")
                            .on_click(cx.listener(|this, _, window, cx| this.new_invoice(window, cx))),
                    ),
            )
            .child(
                div()
                    .px_4()
                    .pb_2()
                    .text_xs()
                    .font_semibold()
                    .text_color(muted)
                    .child("HISTORY"),
            )
            .child(
                v_flex()
                    .id("history-list")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px_2()
                    .pb_2()
                    .gap_1()
                    .children(entries)
                    .when(self.history.is_empty(), |d| {
                        d.child(div().px_2().text_sm().text_color(muted).child("No saved invoices yet."))
                    }),
            )
    }
}

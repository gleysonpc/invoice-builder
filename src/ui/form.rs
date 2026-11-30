//! Logo, invoice number/dates and the From / To blocks.

use std::path::PathBuf;

use gpui::*;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{Input, InputState};
use gpui_component::{h_flex, v_flex, ActiveTheme, Disableable, Sizable, StyledExt};

use crate::model::{parse_date, Invoice};

use super::app::InvoiceApp;

/// Caption + input.
pub fn field(label: &'static str, input: &Entity<InputState>, muted: Hsla) -> Div {
    v_flex()
        .gap_1()
        .child(div().text_xs().text_color(muted).child(label))
        .child(Input::new(input))
}

impl InvoiceApp {
    pub(super) fn render_header_section(&self, invoice: &Invoice, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, danger) = (theme.border, theme.muted_foreground, theme.danger);

        let preview: AnyElement = match &self.logo {
            Some(path) => img(PathBuf::from(path))
                .w(px(210.))
                .h(px(86.))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => v_flex()
                .items_center()
                .gap_1()
                .child(
                    div()
                        .text_lg()
                        .child(if invoice.sender.name.is_empty() {
                            "Your name here".to_string()
                        } else {
                            invoice.sender.name.clone()
                        }),
                )
                .child(
                    div()
                        .max_w(px(210.))
                        .text_xs()
                        .text_color(muted)
                        .child("No logo: the sender name is used. Drag a logo here or click to choose one."),
                )
                .into_any_element(),
        };

        let logo_box = div()
            .id("logo-drop")
            .w(px(240.))
            .h(px(110.))
            .p_2()
            .flex()
            .items_center()
            .justify_center()
            .text_center()
            .border_1()
            .border_dashed()
            .border_color(border)
            .rounded_md()
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| this.choose_logo(cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _, cx| {
                if let Some(path) = paths.paths().first() {
                    this.set_logo_from(path, cx);
                }
            }))
            .child(preview);

        let has_logo = self.logo.is_some();
        let logo_actions = h_flex()
            .gap_2()
            .child(
                Button::new("logo-choose")
                    .small()
                    .outline()
                    .label("Choose logo")
                    .on_click(cx.listener(|this, _, _, cx| this.choose_logo(cx))),
            )
            .child(
                Button::new("logo-remove")
                    .small()
                    .ghost()
                    .label("Remove")
                    .disabled(!has_logo)
                    .on_click(cx.listener(|this, _, _, cx| this.remove_logo(cx))),
            )
            .child(
                Button::new("logo-default")
                    .small()
                    .ghost()
                    .label("Set as default")
                    .on_click(cx.listener(|this, _, _, cx| this.save_default_logo(cx))),
            );

        let date_note = |text: &str, danger: Hsla| div().text_xs().text_color(danger).child(text.to_string());
        let issue_bad = parse_date(&invoice.issue_date).is_none();
        let due_bad = parse_date(&invoice.due_date).is_none();

        h_flex()
            .items_start()
            .gap_6()
            .child(v_flex().gap_2().child(logo_box).child(logo_actions))
            .child(div().flex_1())
            .child(
                v_flex()
                    .w(px(240.))
                    .gap_3()
                    .child(field("Invoice No", &self.number, muted))
                    .child(field("Invoice Date (YYYY-MM-DD)", &self.issue_date, muted))
                    .children(issue_bad.then(|| date_note("Use the format YYYY-MM-DD", danger)))
                    .child(field("Due (YYYY-MM-DD)", &self.due_date, muted))
                    .children(due_bad.then(|| date_note("Use the format YYYY-MM-DD", danger))),
            )
    }

    pub(super) fn render_party_section(&self, is_sender: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted) = (theme.border, theme.muted_foreground);
        let inputs = if is_sender { &self.sender } else { &self.client };
        let (title, button_id, button_label) = if is_sender {
            ("From (Sender)", "default-sender", "Save as default sender")
        } else {
            ("To (Client)", "default-client", "Save as default client")
        };

        v_flex()
            .flex_1()
            .min_w_0()
            .gap_3()
            .p_4()
            .border_1()
            .border_color(border)
            .rounded_md()
            .child(
                h_flex()
                    .justify_between()
                    .child(div().font_semibold().child(title))
                    .child(
                        Button::new(button_id)
                            .small()
                            .outline()
                            .label(button_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_sender {
                                    this.save_default_sender(cx)
                                } else {
                                    this.save_default_client(cx)
                                }
                            })),
                    ),
            )
            .child(field("Name", &inputs.name, muted))
            .child(field("Contact", &inputs.contact_name, muted))
            .child(field("Address", &inputs.address, muted))
            .child(field("Postal code / City", &inputs.city, muted))
            .child(field("Country", &inputs.country, muted))
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().child(field("Email", &inputs.email, muted)))
                    .child(div().flex_1().child(field("Phone", &inputs.phone, muted))),
            )
            .child(field("Tax ID", &inputs.tax_id, muted))
    }
}

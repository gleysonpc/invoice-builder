//! Items table and Invoice Summary.

use gpui::*;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::Input;
use gpui_component::{h_flex, v_flex, ActiveTheme, Sizable, StyledExt};

use crate::model::{format_money, Invoice};

use super::app::InvoiceApp;

const QTY_W: f32 = 80.0;
const PRICE_W: f32 = 120.0;
const TAX_W: f32 = 110.0;
const TOTAL_W: f32 = 120.0;
const ACTION_W: f32 = 78.0;

impl InvoiceApp {
    pub(super) fn render_items_section(&self, invoice: &Invoice, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, muted, head_bg) = (theme.border, theme.muted_foreground, theme.table_head);

        let header = h_flex()
            .gap_2()
            .px_3()
            .py_2()
            .bg(head_bg)
            .text_xs()
            .font_semibold()
            .text_color(muted)
            .child(div().flex_1().child("Product"))
            .child(div().w(px(QTY_W)).child("Quantity"))
            .child(div().w(px(PRICE_W)).child("Unit Price"))
            .child(div().w(px(TAX_W)).child("Tax"))
            .child(div().w(px(TOTAL_W)).text_right().child("Total"))
            .child(div().w(px(ACTION_W)));

        let rows = self.items.iter().enumerate().map(|(index, row)| {
            let total = invoice.items.get(index).map(|i| i.total()).unwrap_or(0);
            let id = row.id;
            v_flex()
                .gap_2()
                .p_3()
                .border_t_1()
                .border_color(border)
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&row.product)))
                        .child(div().w(px(QTY_W)).child(Input::new(&row.quantity)))
                        .child(div().w(px(PRICE_W)).child(Input::new(&row.unit_price)))
                        .child(div().w(px(TAX_W)).child(Input::new(&row.tax)))
                        .child(div().w(px(TOTAL_W)).text_right().child(format_money(total)))
                        .child(
                            div().w(px(ACTION_W)).flex().justify_end().child(
                                Button::new(("remove-item", id))
                                    .small()
                                    .ghost()
                                    .label("Remove")
                                    .on_click(cx.listener(move |this, _, _, cx| this.remove_item(id, cx))),
                            ),
                        ),
                )
                .child(Input::new(&row.description))
        });

        v_flex()
            .gap_3()
            .child(div().font_semibold().child("Items"))
            .child(
                v_flex()
                    .border_1()
                    .border_color(border)
                    .rounded_md()
                    .overflow_hidden()
                    .child(header)
                    .children(rows),
            )
            .child(
                h_flex().child(
                    Button::new("add-item")
                        .outline()
                        .label("+ Add New Invoice Item")
                        .on_click(cx.listener(|this, _, window, cx| this.add_item(window, cx))),
                ),
            )
    }

    pub(super) fn render_summary(&self, invoice: &Invoice, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let (border, head_bg) = (theme.border, theme.table_head);
        let line = |label: &'static str, value: String| {
            h_flex()
                .justify_between()
                .px_3()
                .py_2()
                .border_t_1()
                .border_color(border)
                .child(label)
                .child(value)
        };

        h_flex().justify_end().child(
            v_flex()
                .w(px(340.))
                .border_1()
                .border_color(border)
                .rounded_md()
                .overflow_hidden()
                .child(
                    div()
                        .px_3()
                        .py_2()
                        .bg(head_bg)
                        .text_center()
                        .font_semibold()
                        .child("Invoice Summary"),
                )
                .child(line("Subtotal", format_money(invoice.subtotal())))
                .child(line("Tax", format_money(invoice.tax_total())))
                .child(line("Total (USD)", format_money(invoice.total())).font_semibold()),
        )
    }
}

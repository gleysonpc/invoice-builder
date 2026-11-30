//! Root view: state, actions (save, export, defaults, history) and layout.

use std::path::{Path, PathBuf};

use gpui::*;
use gpui_component::button::{Button, ButtonVariants};
use gpui_component::input::{InputEvent, InputState};
use gpui_component::{h_flex, v_flex, ActiveTheme, StyledExt};

use crate::model::{
    money_input_text, format_quantity, parse_money, parse_quantity, Cents, Invoice,
    Item, Party,
};
use crate::pdf;
use crate::storage::{InvoiceSummary, Storage};

#[derive(Clone)]
pub struct Status {
    pub text: String,
    pub error: bool,
}

pub struct PartyInputs {
    pub name: Entity<InputState>,
    pub contact_name: Entity<InputState>,
    pub address: Entity<InputState>,
    pub city: Entity<InputState>,
    pub country: Entity<InputState>,
    pub email: Entity<InputState>,
    pub phone: Entity<InputState>,
    pub tax_id: Entity<InputState>,
}

impl PartyInputs {
    fn new(
        party: &Party,
        window: &mut Window,
        cx: &mut Context<InvoiceApp>,
        subs: &mut Vec<Subscription>,
    ) -> Self {
        PartyInputs {
            name: new_input("Company or person name", &party.name, window, cx, subs),
            contact_name: new_input("Contact name", &party.contact_name, window, cx, subs),
            address: new_input("Street address", &party.address, window, cx, subs),
            city: new_input("Postal code and city", &party.city, window, cx, subs),
            country: new_input("Country", &party.country, window, cx, subs),
            email: new_input("Email", &party.email, window, cx, subs),
            phone: new_input("Phone", &party.phone, window, cx, subs),
            tax_id: new_input("Tax ID", &party.tax_id, window, cx, subs),
        }
    }

    fn all(&self) -> [&Entity<InputState>; 8] {
        [
            &self.name,
            &self.contact_name,
            &self.address,
            &self.city,
            &self.country,
            &self.email,
            &self.phone,
            &self.tax_id,
        ]
    }

    fn read(&self, cx: &App) -> Party {
        let v = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();
        Party {
            name: v(&self.name),
            contact_name: v(&self.contact_name),
            address: v(&self.address),
            city: v(&self.city),
            country: v(&self.country),
            email: v(&self.email),
            phone: v(&self.phone),
            tax_id: v(&self.tax_id),
        }
    }

    fn write(&self, party: &Party, window: &mut Window, cx: &mut Context<InvoiceApp>) {
        let values = [
            &party.name,
            &party.contact_name,
            &party.address,
            &party.city,
            &party.country,
            &party.email,
            &party.phone,
            &party.tax_id,
        ];
        for (input, value) in self.all().into_iter().zip(values) {
            set_text(input, value, window, cx);
        }
    }
}

pub struct ItemRow {
    pub id: usize,
    pub product: Entity<InputState>,
    pub description: Entity<InputState>,
    pub quantity: Entity<InputState>,
    pub unit_price: Entity<InputState>,
    pub tax: Entity<InputState>,
    _subs: Vec<Subscription>,
}

pub struct InvoiceApp {
    pub storage: Storage,
    pub number: Entity<InputState>,
    pub issue_date: Entity<InputState>,
    pub due_date: Entity<InputState>,
    pub sender: PartyInputs,
    pub client: PartyInputs,
    pub items: Vec<ItemRow>,
    pub logo: Option<String>,
    pub history: Vec<InvoiceSummary>,
    /// Number of the invoice currently loaded from / saved to history.
    pub loaded_number: Option<String>,
    pub confirm_delete: Option<String>,
    pub status: Option<Status>,
    last_export_dir: Option<PathBuf>,
    next_row_id: usize,
    _subs: Vec<Subscription>,
}

pub fn new_input(
    placeholder: &str,
    value: &str,
    window: &mut Window,
    cx: &mut Context<InvoiceApp>,
    subs: &mut Vec<Subscription>,
) -> Entity<InputState> {
    let placeholder = placeholder.to_string();
    let value = value.to_string();
    let state = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    });
    subs.push(cx.subscribe(&state, |this, _, event: &InputEvent, cx| {
        if matches!(event, InputEvent::Change) {
            this.status = None;
            cx.notify();
        }
    }));
    state
}

fn set_text(
    input: &Entity<InputState>,
    value: &str,
    window: &mut Window,
    cx: &mut Context<InvoiceApp>,
) {
    let value = value.to_string();
    input.update(cx, |state, cx| state.set_value(value, window, cx));
}

fn money_text(cents: Cents) -> String {
    if cents == 0 { String::new() } else { money_input_text(cents) }
}

impl InvoiceApp {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut startup_error = None;
        let storage = Storage::new().unwrap_or_else(|err| {
            startup_error = Some(format!("Could not open the config directory: {err}"));
            Storage::with_root(std::env::temp_dir().join("invoice-builder"))
                .expect("temporary directory must be writable")
        });

        let mut subs = Vec::new();
        let invoice = fresh_invoice(&storage);
        let number = new_input("0001", &invoice.number, window, cx, &mut subs);
        let issue_date = new_input("YYYY-MM-DD", &invoice.issue_date, window, cx, &mut subs);
        let due_date = new_input("YYYY-MM-DD", &invoice.due_date, window, cx, &mut subs);
        let sender = PartyInputs::new(&invoice.sender, window, cx, &mut subs);
        let client = PartyInputs::new(&invoice.client, window, cx, &mut subs);

        let mut app = InvoiceApp {
            history: storage.list_invoices(),
            storage,
            number,
            issue_date,
            due_date,
            sender,
            client,
            items: Vec::new(),
            logo: invoice.logo.clone(),
            loaded_number: None,
            confirm_delete: None,
            status: startup_error.map(|text| Status { text, error: true }),
            last_export_dir: None,
            next_row_id: 0,
            _subs: subs,
        };
        app.set_items(&invoice.items, window, cx);
        app
    }

    // ---- items -----------------------------------------------------------

    fn make_row(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) -> ItemRow {
        let mut subs = Vec::new();
        let id = self.next_row_id;
        self.next_row_id += 1;
        ItemRow {
            id,
            product: new_input("Product or service", &item.product, window, cx, &mut subs),
            description: new_input("Description (optional)", &item.description, window, cx, &mut subs),
            quantity: new_input("1", &format_quantity(item.quantity), window, cx, &mut subs),
            unit_price: new_input("0.00", &money_text(item.unit_price), window, cx, &mut subs),
            tax: new_input("0.00", &money_text(item.tax), window, cx, &mut subs),
            _subs: subs,
        }
    }

    fn set_items(&mut self, items: &[Item], window: &mut Window, cx: &mut Context<Self>) {
        let rows = items.iter().map(|i| self.make_row(i, window, cx)).collect();
        self.items = rows;
    }

    pub fn add_item(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let row = self.make_row(&Item::default(), window, cx);
        self.items.push(row);
        cx.notify();
    }

    pub fn remove_item(&mut self, id: usize, cx: &mut Context<Self>) {
        self.items.retain(|row| row.id != id);
        cx.notify();
    }

    // ---- collecting ------------------------------------------------------

    /// Reads the form into an `Invoice`, plus the list of blocking problems.
    pub fn collect(&self, cx: &App) -> (Invoice, Vec<String>) {
        let mut errors = Vec::new();
        let text = |e: &Entity<InputState>| e.read(cx).value().trim().to_string();

        let mut items = Vec::new();
        for (index, row) in self.items.iter().enumerate() {
            let n = index + 1;
            let quantity_text = text(&row.quantity);
            let quantity = if quantity_text.is_empty() {
                1.0
            } else {
                parse_quantity(&quantity_text).unwrap_or_else(|| {
                    errors.push(format!("Item {n}: invalid quantity"));
                    0.0
                })
            };
            let mut money = |field: &Entity<InputState>, label: &str| -> Cents {
                let value = text(field);
                if value.is_empty() {
                    0
                } else {
                    parse_money(&value).unwrap_or_else(|| {
                        errors.push(format!("Item {n}: invalid {label}"));
                        0
                    })
                }
            };
            let unit_price = money(&row.unit_price, "unit price");
            let tax = money(&row.tax, "tax");
            items.push(Item {
                product: text(&row.product),
                description: text(&row.description),
                quantity,
                unit_price,
                tax,
            });
        }

        let invoice = Invoice {
            number: text(&self.number),
            issue_date: text(&self.issue_date),
            due_date: text(&self.due_date),
            sender: self.sender.read(cx),
            client: self.client.read(cx),
            items,
            logo: self.logo.clone(),
        };
        errors.extend(invoice.validate());
        (invoice, errors)
    }

    // ---- loading ---------------------------------------------------------

    fn load_invoice(
        &mut self,
        invoice: &Invoice,
        loaded_number: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        set_text(&self.number, &invoice.number, window, cx);
        set_text(&self.issue_date, &invoice.issue_date, window, cx);
        set_text(&self.due_date, &invoice.due_date, window, cx);
        self.sender.write(&invoice.sender, window, cx);
        self.client.write(&invoice.client, window, cx);
        self.logo = invoice.logo.clone().filter(|p| Path::new(p).exists());
        let mut items = invoice.items.clone();
        if items.is_empty() {
            items.push(Item::default());
        }
        self.set_items(&items, window, cx);
        self.loaded_number = loaded_number;
        self.confirm_delete = None;
        self.status = None;
        cx.notify();
    }

    pub fn new_invoice(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let invoice = fresh_invoice(&self.storage);
        self.load_invoice(&invoice, None, window, cx);
    }

    pub fn open_history(&mut self, number: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.storage.load_invoice(number) {
            Ok(invoice) => {
                self.load_invoice(&invoice, Some(number.to_string()), window, cx);
            }
            Err(err) => self.set_status(format!("Could not open invoice {number}: {err}"), true, cx),
        }
    }

    pub fn duplicate_history(&mut self, number: &str, window: &mut Window, cx: &mut Context<Self>) {
        match self.storage.load_invoice(number) {
            Ok(mut invoice) => {
                let fresh = fresh_invoice(&self.storage);
                invoice.number = fresh.number;
                invoice.issue_date = fresh.issue_date;
                invoice.due_date = fresh.due_date;
                self.load_invoice(&invoice, None, window, cx);
                self.set_status(format!("Duplicated invoice {number} as a new draft"), false, cx);
            }
            Err(err) => self.set_status(format!("Could not duplicate invoice {number}: {err}"), true, cx),
        }
    }

    pub fn delete_history(&mut self, number: &str, cx: &mut Context<Self>) {
        if self.confirm_delete.as_deref() != Some(number) {
            self.confirm_delete = Some(number.to_string());
            cx.notify();
            return;
        }
        self.confirm_delete = None;
        match self.storage.delete_invoice(number) {
            Ok(()) => {
                if self.loaded_number.as_deref() == Some(number) {
                    self.loaded_number = None;
                }
                self.history = self.storage.list_invoices();
                self.set_status(format!("Deleted invoice {number}"), false, cx);
            }
            Err(err) => self.set_status(format!("Could not delete invoice {number}: {err}"), true, cx),
        }
    }

    // ---- status ----------------------------------------------------------

    pub fn set_status(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.status = Some(Status { text: text.into(), error });
        cx.notify();
    }

    // ---- persistence -----------------------------------------------------

    /// Saves to history. Returns `Err(message)` and shows it on failure.
    fn save_to_history(&mut self, invoice: &Invoice, cx: &mut Context<Self>) -> Result<(), String> {
        if invoice.number.is_empty() {
            return Err("Invoice number is required".into());
        }
        if self.storage.invoice_exists(&invoice.number)
            && self.loaded_number.as_deref() != Some(invoice.number.as_str())
        {
            return Err(format!(
                "An invoice numbered {} already exists. Change the number or open it from the history.",
                invoice.number
            ));
        }
        self.storage
            .save_invoice(invoice)
            .map_err(|e| format!("Could not save invoice: {e}"))?;
        self.loaded_number = Some(invoice.number.clone());
        self.history = self.storage.list_invoices();
        cx.notify();
        Ok(())
    }

    pub fn save(&mut self, cx: &mut Context<Self>) {
        let (invoice, errors) = self.collect(cx);
        // Saving a draft only needs a number; the other problems matter for export.
        if invoice.number.is_empty() {
            self.set_status("Invoice number is required", true, cx);
            return;
        }
        let _ = errors;
        match self.save_to_history(&invoice, cx) {
            Ok(()) => self.set_status(format!("Saved invoice {}", invoice.number), false, cx),
            Err(message) => self.set_status(message, true, cx),
        }
    }

    pub fn export_pdf(&mut self, cx: &mut Context<Self>) {
        let (invoice, errors) = self.collect(cx);
        if !errors.is_empty() {
            self.set_status(errors.join(" - "), true, cx);
            return;
        }
        let directory = self
            .last_export_dir
            .clone()
            .or_else(|| directories::UserDirs::new().and_then(|d| d.document_dir().map(Path::to_path_buf)))
            .unwrap_or_else(|| PathBuf::from("."));
        let suggested = format!("Invoice - {}.pdf", invoice.number);
        let receiver = cx.prompt_for_new_path(&directory, Some(&suggested));
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(path))) = receiver.await else { return };
            let result = pdf::render(&invoice)
                .and_then(|bytes| std::fs::write(&path, bytes).map_err(anyhow::Error::from));
            this.update(cx, |this, cx| match result {
                Ok(()) => {
                    this.last_export_dir = path.parent().map(Path::to_path_buf);
                    let saved = this.save_to_history(&invoice, cx);
                    let mut message = format!("Exported {}", path.display());
                    if let Err(note) = saved {
                        message.push_str(&format!(" (not added to history: {note})"));
                    }
                    this.set_status(message, false, cx);
                    cx.reveal_path(&path);
                }
                Err(err) => this.set_status(format!("Export failed: {err}"), true, cx),
            })
            .ok();
        })
        .detach();
    }

    pub fn save_default_sender(&mut self, cx: &mut Context<Self>) {
        let sender = self.sender.read(cx);
        let mut settings = self.storage.load_settings();
        settings.sender = sender;
        match self.storage.save_settings(&settings) {
            Ok(()) => self.set_status("Saved as the default sender", false, cx),
            Err(err) => self.set_status(format!("Could not save default sender: {err}"), true, cx),
        }
    }

    pub fn save_default_client(&mut self, cx: &mut Context<Self>) {
        let client = self.client.read(cx);
        let mut settings = self.storage.load_settings();
        settings.client = client;
        match self.storage.save_settings(&settings) {
            Ok(()) => self.set_status("Saved as the default client", false, cx),
            Err(err) => self.set_status(format!("Could not save default client: {err}"), true, cx),
        }
    }

    pub fn save_default_logo(&mut self, cx: &mut Context<Self>) {
        let mut settings = self.storage.load_settings();
        settings.logo = self.logo.clone();
        let message = if self.logo.is_some() { "Saved as the default logo" } else { "Default logo cleared" };
        match self.storage.save_settings(&settings) {
            Ok(()) => self.set_status(message, false, cx),
            Err(err) => self.set_status(format!("Could not save default logo: {err}"), true, cx),
        }
    }

    // ---- logo ------------------------------------------------------------

    pub fn set_logo_from(&mut self, path: &Path, cx: &mut Context<Self>) {
        match self.storage.import_logo(path) {
            Ok(managed) => {
                self.logo = Some(managed);
                self.status = None;
                cx.notify();
            }
            Err(err) => self.set_status(format!("Could not use that logo: {err}"), true, cx),
        }
    }

    pub fn remove_logo(&mut self, cx: &mut Context<Self>) {
        self.logo = None;
        cx.notify();
    }

    pub fn choose_logo(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose logo (PNG or JPEG)".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else { return };
            if let Some(path) = paths.into_iter().next() {
                this.update(cx, |this, cx| this.set_logo_from(&path, cx)).ok();
            }
        })
        .detach();
    }
}

/// A brand new invoice with the persisted defaults applied.
fn fresh_invoice(storage: &Storage) -> Invoice {
    let settings = storage.load_settings();
    let logo = settings.logo.filter(|p| Path::new(p).exists());
    Invoice {
        number: storage.suggest_number(),
        sender: settings.sender,
        client: settings.client,
        logo,
        ..Invoice::default()
    }
}

impl Render for InvoiceApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (invoice, _) = self.collect(cx);
        let theme = cx.theme();
        let (background, foreground, border, danger, success) = (
            theme.background,
            theme.foreground,
            theme.border,
            theme.danger,
            theme.success,
        );

        let status = self.status.clone().map(|status| {
            div()
                .flex_1()
                .min_w_0()
                .text_sm()
                .text_color(if status.error { danger } else { success })
                .child(status.text)
        });

        let top_bar = h_flex()
            .gap_3()
            .px_6()
            .py_3()
            .border_b_1()
            .border_color(border)
            .child(div().text_lg().font_semibold().child(format!(
                "Invoice {}",
                if invoice.number.is_empty() { "(no number)" } else { invoice.number.as_str() }
            )))
            .child(status.unwrap_or_else(|| div().flex_1()))
            .child(
                Button::new("save")
                    .outline()
                    .label("Save")
                    .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
            )
            .child(
                Button::new("export")
                    .primary()
                    .label("Export PDF")
                    .on_click(cx.listener(|this, _, _, cx| this.export_pdf(cx))),
            );

        let body = v_flex()
            .id("editor")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p_6()
            .gap_6()
            .child(self.render_header_section(&invoice, cx))
            .child(
                h_flex()
                    .items_start()
                    .gap_6()
                    .child(self.render_party_section(true, cx))
                    .child(self.render_party_section(false, cx)),
            )
            .child(self.render_items_section(&invoice, cx))
            .child(self.render_summary(&invoice, cx));

        h_flex()
            .size_full()
            .bg(background)
            .text_color(foreground)
            .items_start()
            .child(self.render_history(cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(top_bar)
                    .child(body),
            )
    }
}

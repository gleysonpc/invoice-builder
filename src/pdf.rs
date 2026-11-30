//! PDF rendering. The layout mirrors the reference "Invoice - 0051.pdf":
//! A4 page, sender name (or logo) top-left, "Invoice: NNNN" top-right,
//! From / To columns, items table, summary box and a "page / pages" footer.
//!
//! krilla uses a top-left origin where `y` grows downwards and text is drawn
//! from its baseline.

use std::sync::Arc;

use anyhow::{anyhow, Context, Result};
use krilla::color::rgb;
use krilla::geom::{PathBuilder, Point, Rect, Size, Transform};
use krilla::num::NormalizedF32;
use krilla::page::PageSettings;
use krilla::paint::{Fill, FillRule, Stroke};
use krilla::surface::Surface;
use krilla::text::{Font, TextDirection};
use krilla::image::Image;
use krilla::Document;

use crate::model::{format_money, format_quantity, Invoice, Item, Party};

const REGULAR_TTF: &[u8] = include_bytes!("../assets/fonts/Lato-Regular.ttf");
const BOLD_TTF: &[u8] = include_bytes!("../assets/fonts/Lato-Bold.ttf");

// Page geometry (points), A4.
const PAGE_W: f32 = 594.96;
const PAGE_H: f32 = 841.92;
const MARGIN: f32 = 28.0;
const RIGHT: f32 = PAGE_W - MARGIN;
const CONTENT_W: f32 = RIGHT - MARGIN;

// Colours.
const INK: [u8; 3] = [0x0a, 0x0a, 0x0c];
const MUTED: [u8; 3] = [0x7d, 0x82, 0x8b];
const HEADER_TEXT: [u8; 3] = [0x6a, 0x6f, 0x78];
const BAND: [u8; 3] = [0xe2, 0xe5, 0xeb];
const RULE: [u8; 3] = [0xe3, 0xe5, 0xe9];

// Typography.
const BODY: f32 = 10.9;
const BODY_BOLD: f32 = 11.4;
const NUMBER: f32 = 10.5;
const SMALL: f32 = 9.4;
const META: f32 = 9.1;
const FOOTER: f32 = 8.5;
const LINE: f32 = 15.6;

// Table columns (right edges / left edge).
const COL_PRODUCT_X: f32 = MARGIN + 3.0;
const COL_PRODUCT_W: f32 = 250.0;
const COL_QTY_R: f32 = 344.0;
const COL_PRICE_R: f32 = 435.0;
const COL_TAX_R: f32 = 475.0;
const COL_TOTAL_R: f32 = RIGHT - 2.0;

const TABLE_HEADER_H: f32 = 37.0;
const ROW_BASE_H: f32 = 42.0;
const ROW_TITLE_LINE: f32 = 13.0;
const ROW_DESC_LINE: f32 = 11.6;
const FIRST_PAGE_TABLE_TOP: f32 = 302.0;
const NEXT_PAGE_TABLE_TOP: f32 = 40.0;
const PAGE_BOTTOM: f32 = PAGE_H - 60.0;

const SUMMARY_X: f32 = 392.0;
const SUMMARY_HEADER_H: f32 = 35.5;
const SUMMARY_H: f32 = SUMMARY_HEADER_H + 12.0 + 3.0 * 19.5 + 6.0;

struct Fonts {
    regular: Font,
    bold: Font,
    regular_face: ttf_parser::Face<'static>,
    bold_face: ttf_parser::Face<'static>,
}

impl Fonts {
    fn load() -> Result<Self> {
        Ok(Fonts {
            regular: Font::new(Arc::new(REGULAR_TTF.to_vec()).into(), 0)
                .ok_or_else(|| anyhow!("invalid regular font"))?,
            bold: Font::new(Arc::new(BOLD_TTF.to_vec()).into(), 0)
                .ok_or_else(|| anyhow!("invalid bold font"))?,
            regular_face: ttf_parser::Face::parse(REGULAR_TTF, 0)?,
            bold_face: ttf_parser::Face::parse(BOLD_TTF, 0)?,
        })
    }

    fn font(&self, bold: bool) -> Font {
        if bold { self.bold.clone() } else { self.regular.clone() }
    }

    fn width(&self, text: &str, size: f32, bold: bool) -> f32 {
        let face = if bold { &self.bold_face } else { &self.regular_face };
        let upm = face.units_per_em() as f32;
        text.chars()
            .map(|c| {
                face.glyph_index(c)
                    .and_then(|g| face.glyph_hor_advance(g))
                    .unwrap_or((upm * 0.5) as u16) as f32
            })
            .sum::<f32>()
            * size
            / upm
    }

    /// Greedy word wrap; words longer than `max` are split by characters.
    fn wrap(&self, text: &str, size: f32, bold: bool, max: f32) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = String::new();
            for word in paragraph.split_whitespace() {
                let candidate = if current.is_empty() { word.to_string() } else { format!("{current} {word}") };
                if self.width(&candidate, size, bold) <= max {
                    current = candidate;
                    continue;
                }
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                let mut chunk = String::new();
                for ch in word.chars() {
                    let mut next = chunk.clone();
                    next.push(ch);
                    if self.width(&next, size, bold) > max && !chunk.is_empty() {
                        lines.push(std::mem::take(&mut chunk));
                    }
                    chunk.push(ch);
                }
                current = chunk;
            }
            lines.push(current);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }
}

fn fill(c: [u8; 3]) -> Fill {
    Fill {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        opacity: NormalizedF32::ONE,
        rule: FillRule::default(),
    }
}

fn stroke(c: [u8; 3], width: f32) -> Stroke {
    Stroke {
        paint: rgb::Color::new(c[0], c[1], c[2]).into(),
        width,
        ..Stroke::default()
    }
}

struct Canvas<'a, 'b> {
    surface: &'a mut Surface<'b>,
    fonts: &'a Fonts,
}

impl Canvas<'_, '_> {
    fn text(&mut self, x: f32, baseline: f32, size: f32, bold: bool, color: [u8; 3], s: &str) {
        if s.is_empty() {
            return;
        }
        self.surface.set_fill(Some(fill(color)));
        self.surface.set_stroke(None);
        self.surface.draw_text(
            Point::from_xy(x, baseline),
            self.fonts.font(bold),
            size,
            s,
            false,
            TextDirection::Auto,
        );
    }

    fn text_right(&mut self, right: f32, baseline: f32, size: f32, bold: bool, color: [u8; 3], s: &str) {
        let w = self.fonts.width(s, size, bold);
        self.text(right - w, baseline, size, bold, color, s);
    }

    fn rounded_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: [u8; 3]) {
        const K: f32 = 0.552_284_75;
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = r * K;
        let (x2, y2) = (x + w, y + h);
        let mut pb = PathBuilder::new();
        pb.move_to(x + r, y);
        pb.line_to(x2 - r, y);
        pb.cubic_to(x2 - r + k, y, x2, y + r - k, x2, y + r);
        pb.line_to(x2, y2 - r);
        pb.cubic_to(x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
        pb.line_to(x + r, y2);
        pb.cubic_to(x + r - k, y2, x, y2 - r + k, x, y2 - r);
        pb.line_to(x, y + r);
        pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        pb.close();
        if let Some(path) = pb.finish() {
            self.surface.set_fill(Some(fill(color)));
            self.surface.set_stroke(None);
            self.surface.draw_path(&path);
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [u8; 3]) {
        if let Some(rect) = Rect::from_xywh(x, y, w, h) {
            let mut pb = PathBuilder::new();
            pb.push_rect(rect);
            if let Some(path) = pb.finish() {
                self.surface.set_fill(Some(fill(color)));
                self.surface.set_stroke(None);
                self.surface.draw_path(&path);
            }
        }
    }

    fn hline(&mut self, x1: f32, x2: f32, y: f32, color: [u8; 3], width: f32) {
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y);
        pb.line_to(x2, y);
        if let Some(path) = pb.finish() {
            self.surface.set_fill(None);
            self.surface.set_stroke(Some(stroke(color, width)));
            self.surface.draw_path(&path);
        }
    }

    /// Small "bar chart" glyph used in the Invoice Summary header.
    fn chart_icon(&mut self, x: f32, y: f32, color: [u8; 3]) {
        // axes
        self.rect(x, y, 2.4, 17.0, color);
        self.rect(x, y + 14.6, 20.0, 2.4, color);
        // bars
        self.rect(x + 5.0, y + 7.5, 3.4, 5.5, color);
        self.rect(x + 10.0, y + 2.5, 3.4, 10.5, color);
        self.rect(x + 15.0, y + 5.5, 3.4, 7.5, color);
    }
}

struct RowLayout<'a> {
    item: &'a Item,
    title: Vec<String>,
    desc: Vec<String>,
    height: f32,
}

fn layout_row<'a>(fonts: &Fonts, item: &'a Item) -> RowLayout<'a> {
    let title = fonts.wrap(item.product.trim(), BODY_BOLD, true, COL_PRODUCT_W);
    let desc = if item.description.trim().is_empty() {
        Vec::new()
    } else {
        fonts.wrap(item.description.trim(), SMALL, false, COL_PRODUCT_W)
    };
    let height = ROW_BASE_H
        + ROW_TITLE_LINE * (title.len() as f32 - 1.0)
        + ROW_DESC_LINE * desc.len() as f32;
    RowLayout { item, title, desc, height }
}

/// Splits rows across pages. Returns, for each page, the rows it holds, and
/// whether the summary fits on the last page.
fn paginate<'a>(rows: Vec<RowLayout<'a>>) -> (Vec<Vec<RowLayout<'a>>>, bool) {
    let mut pages: Vec<Vec<RowLayout<'a>>> = vec![Vec::new()];
    let mut y = FIRST_PAGE_TABLE_TOP + TABLE_HEADER_H;
    for row in rows {
        if y + row.height > PAGE_BOTTOM && !pages.last().unwrap().is_empty() {
            pages.push(Vec::new());
            y = NEXT_PAGE_TABLE_TOP + TABLE_HEADER_H;
        }
        y += row.height;
        pages.last_mut().unwrap().push(row);
    }
    let summary_fits = y + 13.5 + SUMMARY_H <= PAGE_BOTTOM + 20.0;
    (pages, summary_fits)
}

fn load_logo(path: &str) -> Option<Image> {
    let bytes = std::fs::read(path).ok()?;
    let data: krilla::Data = bytes.clone().into();
    match image::guess_format(&bytes).ok()? {
        image::ImageFormat::Png => Image::from_png(data, true).ok(),
        image::ImageFormat::Jpeg => Image::from_jpeg(data, true).ok(),
        _ => None,
    }
}

fn draw_party_block(c: &mut Canvas, x: f32, top_baseline: f32, label: &str, party: &Party, max_w: f32) {
    c.text(x, top_baseline, BODY_BOLD, true, INK, label);
    let mut y = top_baseline + 16.3;
    for line in party.identity_lines() {
        for wrapped in c.fonts.wrap(line, BODY, false, max_w) {
            c.text(x, y, BODY, false, INK, &wrapped);
            y += LINE;
        }
    }
    let contacts = party.contact_lines();
    if !contacts.is_empty() {
        y += 4.0;
        for line in contacts {
            for wrapped in c.fonts.wrap(line, BODY, false, max_w) {
                c.text(x, y, BODY, false, INK, &wrapped);
                y += LINE;
            }
        }
    }
}

fn draw_page_header(c: &mut Canvas, invoice: &Invoice) {
    // Logo, or the sender name when no logo is available.
    let logo = invoice.logo.as_deref().and_then(load_logo);
    match logo {
        Some(image) => {
            let (iw, ih) = image.size();
            let (iw, ih) = (iw.max(1) as f32, ih.max(1) as f32);
            let scale: f32 = (170.0_f32 / iw).min(52.0_f32 / ih);
            let (w, h) = (iw * scale, ih * scale);
            let y: f32 = (56.0_f32 - h / 2.0).max(24.0);
            c.surface.push_transform(&Transform::from_translate(MARGIN, y));
            if let Some(size) = Size::from_wh(w, h) {
                c.surface.draw_image(image, size);
            }
            c.surface.pop();
        }
        None => {
            let name = invoice.sender.name.trim();
            let mut size = 15.5;
            while size > 10.0 && c.fonts.width(name, size, false) > 290.0 {
                size -= 0.5;
            }
            c.text(MARGIN, 64.0, size, false, INK, name);
        }
    }

    let title = format!("Invoice: {}", invoice.number.trim());
    let mut size = 24.5;
    while size > 12.0 && c.fonts.width(&title, size, false) > 250.0 {
        size -= 1.0;
    }
    c.text_right(RIGHT, 51.0, size, false, INK, &title);
    c.text_right(RIGHT, 73.0, META, false, MUTED, &format!("Issued on: {}", invoice.issue_date.trim()));
    c.text_right(RIGHT, 89.0, META, false, MUTED, &format!("Due by: {}", invoice.due_date.trim()));
}

fn draw_table_header(c: &mut Canvas, top: f32) {
    c.rounded_rect(MARGIN, top, CONTENT_W, TABLE_HEADER_H, 6.0, BAND);
    let base = top + TABLE_HEADER_H / 2.0 + 3.0;
    c.text(COL_PRODUCT_X, base, SMALL, true, HEADER_TEXT, "Product");
    c.text_right(COL_QTY_R, base, SMALL, true, HEADER_TEXT, "Quantity");
    c.text_right(COL_PRICE_R, base, SMALL, true, HEADER_TEXT, "Unit Price");
    c.text_right(COL_TAX_R, base, SMALL, true, HEADER_TEXT, "Tax");
    c.text_right(COL_TOTAL_R, base, SMALL, true, HEADER_TEXT, "Total");
}

fn draw_row(c: &mut Canvas, top: f32, row: &RowLayout) {
    let title_base = top + 22.5;
    let mut y = title_base;
    for line in &row.title {
        c.text(COL_PRODUCT_X, y, BODY_BOLD, true, INK, line);
        y += ROW_TITLE_LINE;
    }
    if !row.desc.is_empty() {
        let mut dy = title_base + ROW_TITLE_LINE * (row.title.len() as f32 - 1.0) + 14.2;
        for line in &row.desc {
            c.text(COL_PRODUCT_X, dy, SMALL, false, MUTED, line);
            dy += ROW_DESC_LINE;
        }
    }
    let num_base = top + row.height / 2.0 + 1.5 + if row.desc.is_empty() { 0.0 } else { 2.0 };
    let item = row.item;
    c.text_right(COL_QTY_R, num_base, NUMBER, false, INK, &format_quantity(item.quantity));
    c.text_right(COL_PRICE_R, num_base, NUMBER, false, INK, &format_money(item.unit_price));
    if item.tax != 0 {
        c.text_right(COL_TAX_R, num_base, NUMBER, false, INK, &format_money(item.tax));
    }
    c.text_right(COL_TOTAL_R, num_base, NUMBER, false, INK, &format_money(item.total()));
    c.hline(MARGIN, RIGHT, top + row.height, RULE, 0.8);
}

fn draw_summary(c: &mut Canvas, top: f32, invoice: &Invoice) {
    c.rounded_rect(SUMMARY_X, top, RIGHT - SUMMARY_X, SUMMARY_HEADER_H, 6.0, BAND);
    c.chart_icon(SUMMARY_X + 7.0, top + 8.0, HEADER_TEXT);
    c.text_right(RIGHT - 6.0, top + SUMMARY_HEADER_H / 2.0 + 3.8, 12.5, true, HEADER_TEXT, "Invoice Summary");

    let rows = [
        ("Subtotal", invoice.subtotal()),
        ("Tax", invoice.tax_total()),
        ("Total", invoice.total()),
    ];
    let mut y = top + SUMMARY_HEADER_H + 12.5;
    for (label, value) in rows {
        c.text(SUMMARY_X, y, BODY, false, INK, label);
        c.text_right(RIGHT - 1.0, y, NUMBER, false, INK, &format_money(value));
        y += 18.6;
    }
}

fn draw_footer(c: &mut Canvas, page: usize, pages: usize) {
    c.text_right(RIGHT, PAGE_H - 31.0, FOOTER, false, INK, &format!("{page} / {pages}"));
}

/// Renders the invoice to PDF bytes.
pub fn render(invoice: &Invoice) -> Result<Vec<u8>> {
    let fonts = Fonts::load()?;
    let rows: Vec<RowLayout> = invoice.visible_items().map(|i| layout_row(&fonts, i)).collect();
    let (pages, summary_fits) = paginate(rows);
    let total_pages = pages.len() + usize::from(!summary_fits);

    let mut document = Document::new();
    document.set_metadata(
        krilla::metadata::Metadata::new()
            .title(format!("Invoice {}", invoice.number.trim()))
            .creator("Invoice Builder".to_string())
            .authors(vec![invoice.sender.name.trim().to_string()]),
    );

    for (index, page_rows) in pages.iter().enumerate() {
        let settings = PageSettings::from_wh(PAGE_W, PAGE_H).context("invalid page size")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        {
            let mut c = Canvas { surface: &mut surface, fonts: &fonts };
            let mut table_top = NEXT_PAGE_TABLE_TOP;
            if index == 0 {
                draw_page_header(&mut c, invoice);
                draw_party_block(&mut c, MARGIN, 125.0, "From", &invoice.sender, 270.0);
                draw_party_block(&mut c, 310.0, 125.0, "To", &invoice.client, RIGHT - 310.0);
                table_top = FIRST_PAGE_TABLE_TOP;
            }
            draw_table_header(&mut c, table_top);
            let mut y = table_top + TABLE_HEADER_H;
            for row in page_rows {
                draw_row(&mut c, y, row);
                y += row.height;
            }
            if index == pages.len() - 1 && summary_fits {
                draw_summary(&mut c, y + 12.0, invoice);
            }
            draw_footer(&mut c, index + 1, total_pages);
        }
        surface.finish();
        page.finish();
    }

    if !summary_fits {
        let settings = PageSettings::from_wh(PAGE_W, PAGE_H).context("invalid page size")?;
        let mut page = document.start_page_with(settings);
        let mut surface = page.surface();
        {
            let mut c = Canvas { surface: &mut surface, fonts: &fonts };
            draw_summary(&mut c, NEXT_PAGE_TABLE_TOP, invoice);
            draw_footer(&mut c, total_pages, total_pages);
        }
        surface.finish();
        page.finish();
    }

    document.finish().map_err(|e| anyhow!("PDF generation failed: {e:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Item, Party};

    pub(crate) fn reference_invoice() -> Invoice {
        Invoice {
            number: "0051".into(),
            issue_date: "2026-10-28".into(),
            due_date: "2026-11-16".into(),
            sender: Party {
                name: "GC Tech solutions".into(),
                contact_name: "Gleyson".into(),
                address: "Rua Joao Cordeiro no 3069, Bairro Joaquim Tavora".into(),
                city: "60.110-535 Fortaleza".into(),
                country: "Brazil".into(),
                email: "gleyson_10@hotmail.com".into(),
                phone: "+5585997677067".into(),
                tax_id: "43.1826590001-19".into(),
            },
            client: Party {
                name: "Solvd Inc".into(),
                address: "970 Reserve Drive, Suite 205".into(),
                city: "95678 Roseville".into(),
                country: "United States of America".into(),
                email: "smysin@solvd.com".into(),
                phone: "+19167276727".into(),
                ..Party::default()
            },
            items: vec![
                Item { product: "Software Development Services".into(), quantity: 1.0, unit_price: 556_200, ..Item::default() },
                Item {
                    product: "Solvd Benefit Coworking".into(),
                    description: "Approved co-working amount 14 USD".into(),
                    quantity: 1.0,
                    unit_price: 1_400,
                    ..Item::default()
                },
            ],
            logo: None,
        }
    }

    fn write_sample(name: &str, invoice: &Invoice) {
        let bytes = render(invoice).expect("render");
        assert!(bytes.starts_with(b"%PDF"));
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join("samples");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(name), bytes).unwrap();
    }

    #[test]
    fn renders_reference_sample() {
        write_sample("reference.pdf", &reference_invoice());
    }

    #[test]
    fn renders_many_items_across_pages() {
        let mut inv = reference_invoice();
        inv.items = (1..=40)
            .map(|i| Item {
                product: format!("Service line number {i}"),
                description: if i % 3 == 0 { "A longer description that explains what was done, repeated several times so that it wraps across multiple lines inside the product column.".into() } else { String::new() },
                quantity: i as f64,
                unit_price: 12_345,
                tax: 100,
            })
            .collect();
        write_sample("many-items.pdf", &inv);
    }

    #[test]
    fn renders_with_unicode_and_no_items_fails_validation() {
        let mut inv = reference_invoice();
        inv.sender.name = "Ação Tecnologia Ltda".into();
        write_sample("unicode.pdf", &inv);
        inv.items.clear();
        assert!(!inv.validate().is_empty());
    }
}

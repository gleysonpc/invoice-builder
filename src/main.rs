mod model;
mod pdf;
mod storage;
mod ui;

use gpui::*;
use gpui_component::Root;

actions!(invoice_builder, [Quit]);

/// The app icon, embedded so the executable is self-contained.
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/images/invoice.png");

/// Sets the Dock icon. GPUI has no window-icon API, so this goes through AppKit.
#[cfg(target_os = "macos")]
#[allow(unexpected_cfgs)] // `objc` 0.2 macros probe a `cargo-clippy` cfg
fn set_app_icon() {
    use objc::runtime::Object;
    use objc::{class, msg_send, sel, sel_impl};
    use std::ffi::c_void;

    // SAFETY: called on the main thread after NSApplication exists. The
    // NSImage is retained by NSApplication, so it is intentionally not released.
    unsafe {
        let data: *mut Object = msg_send![class!(NSData),
            dataWithBytes: APP_ICON_PNG.as_ptr() as *const c_void
            length: APP_ICON_PNG.len()];
        let image: *mut Object = msg_send![class!(NSImage), alloc];
        let image: *mut Object = msg_send![image, initWithData: data];
        if !image.is_null() {
            let app: *mut Object = msg_send![class!(NSApplication), sharedApplication];
            let _: () = msg_send![app, setApplicationIconImage: image];
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn set_app_icon() {}

fn main() {
    let app = Application::new();
    app.run(move |cx| {
        set_app_icon();
        gpui_component::init(cx);

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1180.), px(720.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("Invoice Builder".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| ui::InvoiceApp::new(window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        })
        .expect("failed to open the main window");
        cx.activate(true);
    });
}

//! mishrip: rip open booster packs from across Magic's history.

// No console window next to the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod card;
mod images;
mod odds;
mod scene;
mod space;
mod spread;
mod star;
mod theme;
mod wrapper;

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    env_logger::init();
    let mut arguments = std::env::args().skip(1);
    let seed = match (arguments.next().as_deref(), arguments.next()) {
        (None, _) => None,
        (Some("--seed"), Some(seed)) if seed.parse::<u64>().is_ok() => seed.parse().ok(),
        _ => {
            eprintln!("usage: mishrip [--seed NUMBER]");
            std::process::exit(2);
        }
    };
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1280.0, 820.0])
            .with_min_inner_size([360.0, 520.0]),
        ..Default::default()
    };
    eframe::run_native(
        "mishrip",
        options,
        Box::new(move |cc| {
            let app = app::Mishrip::new(&cc.egui_ctx, cc.gl.clone(), images::from_scryfall, seed);
            Ok(Box::new(app))
        }),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use eframe::wasm_bindgen::JsCast as _;

    eframe::WebLogger::init(log::LevelFilter::Info).ok();
    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .and_then(|window| window.document())
            .expect("no document");
        let canvas = document
            .get_element_by_id("mishrip")
            .and_then(|element| element.dyn_into::<web_sys::HtmlCanvasElement>().ok())
            .expect("index.html has no canvas called mishrip");
        let started = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| {
                    // "?seed=42" repeats the same packs, like --seed on the desktop.
                    let query = &cc.integration_info.web_info.location.query_map;
                    let seed = query
                        .get("seed")
                        .and_then(|values| values.first()?.parse().ok());
                    let app =
                        app::Mishrip::new(&cc.egui_ctx, cc.gl.clone(), images::from_scryfall, seed);
                    Ok(Box::new(app))
                }),
            )
            .await;
        if let Some(status) = document.get_element_by_id("status") {
            match started {
                Ok(()) => status.remove(),
                Err(error) => {
                    log::error!("{error:?}");
                    let text = "mishrip could not start. It needs a browser with WebGL.";
                    status.set_text_content(Some(text));
                }
            }
        }
    });
}

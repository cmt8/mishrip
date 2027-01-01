//! Fetches pictures from Scryfall's image host and keeps them as textures.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, Sender, channel};

use eframe::egui::{ColorImage, Context, Rect, TextureFilter, TextureHandle, TextureOptions, vec2};
use image::RgbaImage;
use mishrip_core::{Flaw, ImageRef, Pull, Side};

#[cfg(not(target_arch = "wasm32"))]
use crate::keep;
use crate::{mirage, plate, star};

/// Scryfall has no limit on image downloads, but a pack is only 16 pictures.
const MAX_IN_FLIGHT: usize = 6;

pub const SMOOTH: TextureOptions = TextureOptions {
    // Without mipmaps, text on small pictures shimmers as they move.
    mipmap_mode: Some(TextureFilter::Linear),
    ..TextureOptions::LINEAR
};

/// Starts loading a picture and reports back once it has arrived.
pub type Loader = fn(Scan, Done);
pub type Done<T = ColorImage> = Box<dyn FnOnce(Arrival<T>) + Send>;
/// Hands over the picture. On the web this is also what decodes it.
pub type Arrival<T = ColorImage> = Box<dyn FnOnce() -> Result<T, String> + Send>;

/// A scan before adding the star or the serial number. All copies share the file.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Scan {
    image: ImageRef,
    original: bool,
}

impl Scan {
    fn url(&self) -> String {
        if self.original {
            self.image.original_url()
        } else {
            self.image.url()
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn file_name(&self) -> String {
        let (id, version) = (&self.image.id, self.image.version);
        let side = match self.image.side {
            Side::Front => "",
            Side::Back => "-back",
            Side::Apart => return format!("{id}.jpg"),
        };
        // The stems must differ too. keep::store replaces the extension with ".part".
        let suffix = if self.original {
            "-original.png"
        } else {
            ".webp"
        };
        format!("{id}-{version}{side}{suffix}")
    }
}

/// A picture together with what is different on the card that it is for. Cards that look exactly
/// alike share one.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Print {
    scan: Scan,
    /// Foils have a little star.
    foil: bool,
    /// Which one of how many it is.
    number: Option<(u32, u32)>,
}

impl Print {
    fn new(image: &ImageRef, pull: &Pull) -> Self {
        Self {
            scan: Scan {
                image: image.clone(),
                // Both faces of a serialized card get the original. The number goes on the front.
                original: pull.serial.is_some() && image.side != Side::Apart,
            },
            // The common back has no star, and is the same for foils.
            foil: pull.finish.is_foil() && image.side != Side::Apart,
            number: pull.serial.filter(|_| image.side == Side::Front),
        }
    }
}

pub enum Picture {
    Loading,
    /// With the place of the plate that has a number on it, in pixels.
    Ready(TextureHandle, Option<Rect>),
    Failed,
}

pub struct Images {
    ctx: Context,
    loader: Loader,
    pictures: HashMap<Print, Picture>,
    queue: VecDeque<Print>,
    in_flight: usize,
    sender: Sender<(Print, bool, Arrival)>,
    receiver: Receiver<(Print, bool, Arrival)>,
}

impl Images {
    pub fn new(ctx: Context, loader: Loader) -> Self {
        let (sender, receiver) = channel();
        Self {
            ctx,
            loader,
            pictures: HashMap::new(),
            queue: VecDeque::new(),
            in_flight: 0,
            sender,
            receiver,
        }
    }

    /// Queues a picture unless it is already here or on its way.
    pub fn request(&mut self, image: &ImageRef, pull: &Pull) {
        let print = Print::new(image, pull);
        if !self.pictures.contains_key(&print) {
            self.pictures.insert(print.clone(), Picture::Loading);
            self.queue.push_back(print);
        }
    }

    /// Gets these pictures, and lets go of all others.
    pub fn keep<'a>(&mut self, wanted: impl Iterator<Item = (&'a ImageRef, &'a Pull)>) {
        let wanted: Vec<_> = wanted.collect();
        let prints: HashSet<_> = wanted
            .iter()
            .map(|(image, pull)| Print::new(image, pull))
            .collect();
        self.pictures.retain(|print, _| prints.contains(print));
        self.queue.retain(|print| prints.contains(print));
        for (image, pull) in wanted {
            self.request(image, pull);
        }
    }

    pub fn get(&self, image: &ImageRef, pull: &Pull) -> &Picture {
        let picture = self.pictures.get(&Print::new(image, pull));
        picture.unwrap_or(&Picture::Loading)
    }

    /// Asks again for everything that did not arrive.
    pub fn retry_failed(&mut self) {
        for (print, picture) in &mut self.pictures {
            if matches!(picture, Picture::Failed) {
                *picture = Picture::Loading;
                self.queue.push_back(print.clone());
            }
        }
    }

    /// Makes room for the next pack.
    pub fn clear(&mut self) {
        self.pictures.clear();
        self.queue.clear();
    }

    /// Call once per frame: takes in what has arrived and starts what is next.
    pub fn update(&mut self) {
        // One at a time, because each takes a moment and a whole pack would hold up the frame.
        if let Ok((print, original, arrival)) = self.receiver.try_recv() {
            self.in_flight -= 1;
            // It may have been cleared while it was on its way.
            if let Some(picture) = self.pictures.get_mut(&print) {
                match arrival() {
                    Ok(mut pixels) => {
                        let plate = finish(&print, &mut pixels);
                        let texture = self.ctx.load_texture(&print.scan.image.id, pixels, SMOOTH);
                        *picture = Picture::Ready(texture, plate);
                    }
                    // Also covers decode errors on the web. Leave the picture loading while we
                    // try the display scan, which may already be cached from an earlier version.
                    Err(error) if original => {
                        log::debug!("{}: {error}", print.scan.url());
                        self.start(print, false);
                    }
                    Err(error) => {
                        log::warn!("{}: {error}", print.scan.image.url());
                        *picture = Picture::Failed;
                    }
                }
            }
            self.ctx.request_repaint();
        }
        while self.in_flight < MAX_IN_FLIGHT
            && let Some(print) = self.queue.pop_front()
        {
            let original = print.scan.original;
            self.start(print, original);
        }
    }

    fn start(&mut self, print: Print, original: bool) {
        self.in_flight += 1;
        let (sender, ctx) = (self.sender.clone(), self.ctx.clone());
        let scan = Scan {
            image: print.scan.image.clone(),
            original,
        };
        let done: Done = Box::new(move |arrival| {
            // Fails only when the app is closing.
            sender.send((print, original, arrival)).ok();
            ctx.request_repaint();
        });
        (self.loader)(scan, done);
    }
}

/// Adds what Scryfall's picture does not have. Returns where the plate with the number is, if the
/// card has one.
fn finish(print: &Print, pixels: &mut ColorImage) -> Option<Rect> {
    if print.foil {
        star::stamp(pixels);
    }
    match print.scan.image.flaw {
        Some(Flaw::Mirage) => mirage::stamp(pixels),
        None => {}
    }
    print.number.and_then(|number| plate::stamp(pixels, number))
}

/// Loads from the disk cache if possible, otherwise from Scryfall.
#[cfg(not(target_arch = "wasm32"))]
pub fn from_scryfall(scan: Scan, done: Done) {
    std::thread::spawn(move || {
        let cached = keep::downloads().map(|folder| folder.join(scan.file_name()));
        if let Some(bytes) = cached.as_ref().and_then(|path| std::fs::read(path).ok())
            && let Ok(picture) = decode_card(&bytes)
        {
            return done(Box::new(|| Ok(picture)));
        }
        let mut request = ehttp::Request::get(scan.url());
        request
            .headers
            .insert("User-Agent", mishrip_core::USER_AGENT);
        let result = download(&request).and_then(|bytes| {
            let picture = decode_card(&bytes)?;
            if let Some(path) = cached
                && let Err(error) = keep::store(&path, &bytes)
            {
                log::warn!("could not cache {}: {error}", path.display());
            }
            Ok(picture)
        });
        done(Box::new(|| result));
    });
}

/// Does without `ehttp::fetch_blocking`, which fails if any header is more than plain ASCII.
/// Scryfall sends the name of the file in one, and some hold a number like "7†".
#[cfg(not(target_arch = "wasm32"))]
fn download(request: &ehttp::Request) -> Result<Vec<u8>, String> {
    let mut response = request.fetch_raw_native(true)?;
    let status = response.status();
    if !status.is_success() {
        return Err(status.to_string());
    }
    let body = response.body_mut().read_to_vec();
    body.map_err(|error| error.to_string())
}

/// Loads from Scryfall. The browser does the caching.
#[cfg(target_arch = "wasm32")]
pub fn from_scryfall(scan: Scan, done: Done) {
    fetch(scan.url(), decode_card, done);
}

/// A web page has no other thread to decode on, so that waits until it is the picture's turn.
#[cfg(target_arch = "wasm32")]
pub fn fetch<T: 'static>(url: String, decode: fn(&[u8]) -> Result<T, String>, done: Done<T>) {
    ehttp::fetch(ehttp::Request::get(url), move |response| {
        done(Box::new(move || match response {
            Ok(response) if response.ok => decode(&response.bytes),
            Ok(response) => Err(format!("{} {}", response.status, response.status_text)),
            Err(error) => Err(error),
        }));
    });
}

/// A picture of a card, transparent outside its round corners.
fn decode_card(bytes: &[u8]) -> Result<ColorImage, String> {
    let mut picture = decode_pixels(bytes)?;
    // Scans of new cards come like that. Those of old ones have white there instead.
    if picture.get_pixel(0, 0)[3] == 255 {
        cut_corners(&mut picture);
    }
    Ok(to_egui(&picture))
}

fn cut_corners(picture: &mut RgbaImage) {
    let (right, bottom) = (picture.width() - 1, picture.height() - 1);
    let corners = |x: u32, y: u32| {
        [
            (x, y),
            (right - x, y),
            (x, bottom - y),
            (right - x, bottom - y),
        ]
    };
    // Alpha cards are rounder than any since, so white reaches further in there.
    let width = picture.width() as f32;
    let inset = (width / 61.0) as u32;
    let mut behind = corners(0, 0).into_iter().chain(corners(inset, inset));
    let is_alpha = behind.all(|(x, y)| picture.get_pixel(x, y).0.iter().all(|&part| part > 200));
    // Just inside the edge of the card, to lose the seam as well.
    let radius = width * if is_alpha { 0.0765 } else { 0.051 };
    for y in 0..radius as u32 {
        for x in 0..radius as u32 {
            let from_center = vec2(radius - x as f32 - 0.5, radius - y as f32 - 0.5).length();
            let inside = (radius - from_center + 0.5).clamp(0.0, 1.0);
            for (x, y) in corners(x, y) {
                picture.get_pixel_mut(x, y)[3] = (inside * 255.0) as u8;
            }
        }
    }
}

pub fn decode(bytes: &[u8]) -> Result<ColorImage, String> {
    decode_pixels(bytes).map(|picture| to_egui(&picture))
}

/// Takes display WebP, lossless PNG, and JPEG for the common back.
fn decode_pixels(bytes: &[u8]) -> Result<RgbaImage, String> {
    image::load_from_memory(bytes)
        .map(|picture| picture.into_rgba8())
        .map_err(|error| error.to_string())
}

fn to_egui(picture: &RgbaImage) -> ColorImage {
    let size = [picture.width() as usize, picture.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, picture.as_raw())
}

#[cfg(test)]
mod tests {
    use std::io::{Cursor, Read as _, Write as _};
    use std::net::TcpListener;
    use std::path::Path;

    use super::*;
    use eframe::egui::Color32;
    use image::{ImageFormat, RgbImage};
    use mishrip_core::Finish;

    fn pull(finish: Finish) -> Pull {
        Pull {
            card: 0,
            finish,
            slot: 0,
            stray: false,
            serial: None,
        }
    }

    #[test]
    fn pictures_with_unusual_names_arrive() {
        let answer = |head: &str| {
            let server = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/", server.local_addr().unwrap());
            let head = format!("HTTP/1.1 {head}\r\nContent-Length: 4\r\n\r\n");
            let serve = std::thread::spawn(move || {
                let (mut stream, _) = server.accept().unwrap();
                assert!(stream.read(&mut [0; 1024]).unwrap() > 0);
                stream.write_all(head.as_bytes()).unwrap();
                stream.write_all(b"card").unwrap();
            });
            let result = download(&ehttp::Request::get(url));
            serve.join().unwrap();
            result
        };
        let name = "Content-Disposition: inline; filename=\"arn-7†-moorish-cavalry.webp\"";
        assert_eq!(answer(&format!("200 OK\r\n{name}")), Ok(b"card".to_vec()));
        assert_eq!(answer("404 Not Found"), Err("404 Not Found".to_owned()));
    }

    #[test]
    fn a_foil_and_a_plain_card_do_not_share_a_picture() {
        let card = ImageRef {
            id: "0aeebaf5".to_owned(),
            version: 7,
            side: Side::Front,
            flaw: None,
        };
        let print = |image, finish| Print::new(image, &pull(finish));
        let plain = print(&card, Finish::Nonfoil);
        assert_ne!(print(&card, Finish::Foil), plain);
        assert_eq!(print(&card, Finish::GoldStamped), plain);
        let back = ImageRef::common_back();
        assert_eq!(print(&back, Finish::Foil), print(&back, Finish::Nonfoil));
    }

    #[test]
    fn only_the_pictures_that_are_wanted_stay() {
        let blank: Loader =
            |_, done| done(Box::new(|| Ok(ColorImage::filled([2, 3], Color32::GRAY))));
        let mut images = Images::new(Context::default(), blank);
        let card = |i: u32| ImageRef {
            id: format!("{i}aeebaf5"),
            version: 7,
            side: Side::Front,
            flaw: None,
        };
        let (cards, plain) = ([1, 2, 3].map(card), pull(Finish::Nonfoil));
        let show = |images: &mut Images, wanted: &[usize]| {
            images.keep(wanted.iter().map(|&i| (&cards[i], &plain)));
            (0..4).for_each(|_| images.update());
            let is_here = |card| matches!(images.get(card, &plain), Picture::Ready(..));
            cards.each_ref().map(is_here)
        };
        assert_eq!(show(&mut images, &[0, 1]), [true, true, false]);
        assert_eq!(show(&mut images, &[1, 2]), [false, true, true]);
        assert_eq!(show(&mut images, &[]), [false, false, false]);
    }

    #[test]
    fn each_numbered_card_has_a_front_of_its_own() {
        let front = ImageRef {
            id: "0aeebaf5".to_owned(),
            version: 7,
            side: Side::Front,
            flaw: None,
        };
        let back = ImageRef {
            side: Side::Back,
            ..front.clone()
        };
        let print = |image, number| {
            let serial = Some((number, 500));
            let pull = Pull {
                serial,
                ..pull(Finish::DoubleRainbow)
            };
            Print::new(image, &pull)
        };
        assert_ne!(print(&front, 12), print(&front, 13));
        assert_eq!(print(&back, 12), print(&back, 13));
        assert_eq!(print(&front, 12).scan, print(&front, 13).scan);
        assert_eq!(print(&back, 12).number, None);
    }

    #[test]
    fn both_faces_of_the_serialized_printing_get_the_original_scan() {
        let numbered = Pull {
            serial: Some((47, 500)),
            ..pull(Finish::DoubleRainbow)
        };
        let id = "40307bcf-199c-4487-bfab-cb5fb841dee8";
        for (side, face) in [(Side::Front, "front"), (Side::Back, "back")] {
            let image = ImageRef {
                id: id.to_owned(),
                version: 1783916906,
                side,
                flaw: None,
            };
            let scan = Print::new(&image, &numbered).scan;
            assert_eq!(
                scan.url(),
                format!("https://cards.scryfall.io/png/{face}/4/0/{id}.png?1783916906")
            );
            let ordinary = Print::new(&image, &pull(Finish::DoubleRainbow)).scan;
            assert_eq!(
                ordinary.url(),
                format!("https://cards.scryfall.io/display/{face}/4/0/{id}.webp?1783916906")
            );
        }
        let back = ImageRef::common_back();
        assert_eq!(
            Print::new(&back, &numbered),
            Print::new(&back, &pull(Finish::Nonfoil))
        );
    }

    #[test]
    fn a_missing_or_corrupt_original_falls_back_once_to_the_display_scan() {
        let numbered = Pull {
            serial: Some((47, 500)),
            ..pull(Finish::DoubleRainbow)
        };
        let image = ImageRef {
            id: "40307bcf-199c-4487-bfab-cb5fb841dee8".to_owned(),
            version: 1783916906,
            side: Side::Back,
            flaw: None,
        };
        let mut images = Images::new(Context::default(), |scan, done| {
            assert_eq!(scan.image.side, Side::Back);
            done(Box::new(move || {
                if scan.original {
                    decode_card(b"not an image")
                } else {
                    Ok(ColorImage::filled([2, 3], Color32::GRAY))
                }
            }));
        });
        images.request(&image, &numbered);
        images.update();
        images.update();
        assert!(matches!(images.get(&image, &numbered), Picture::Loading));
        images.update();
        assert!(matches!(
            images.get(&image, &numbered),
            Picture::Ready(_, None)
        ));
        assert_eq!(images.in_flight, 0);

        images.clear();
        images.loader = |_, done| done(Box::new(|| Err("offline".to_owned())));
        images.request(&image, &numbered);
        (0..3).for_each(|_| images.update());
        assert!(matches!(images.get(&image, &numbered), Picture::Failed));
        assert_eq!(images.in_flight, 0);
        images.retry_failed();
        images.update();
        images.update();
        assert!(matches!(images.get(&image, &numbered), Picture::Loading));
    }

    #[test]
    fn png_pixels_are_kept_at_their_original_resolution() {
        for width in [744, 745] {
            let mut scan = RgbaImage::new(width, 1040);
            scan.put_pixel(103, 509, image::Rgba([39, 51, 78, 255]));
            let mut bytes = Cursor::new(Vec::new());
            scan.write_to(&mut bytes, ImageFormat::Png).unwrap();
            let picture = decode_card(bytes.get_ref()).unwrap();
            assert_eq!(picture.resolution(), [width as usize, 1040]);
            assert_eq!(picture[(103, 509)], Color32::from_rgb(39, 51, 78));
            assert_eq!(picture[(0, 0)], Color32::TRANSPARENT);
        }
    }

    #[test]
    fn a_misprint_has_a_picture_of_its_own_but_shares_the_file() {
        let plain = ImageRef {
            id: "0aeebaf5".to_owned(),
            version: 7,
            side: Side::Front,
            flaw: None,
        };
        let misprint = ImageRef {
            flaw: Some(Flaw::Mirage),
            ..plain.clone()
        };
        let pictures = [&plain, &misprint].map(|image| Print::new(image, &pull(Finish::Nonfoil)));
        assert_ne!(pictures[0], pictures[1]);
        assert_eq!(pictures[0].scan.file_name(), pictures[1].scan.file_name());
    }

    #[test]
    fn the_sides_of_a_card_do_not_share_a_file() {
        let file = |side, original| {
            Scan {
                image: ImageRef {
                    id: "0aeebaf5".to_owned(),
                    version: 7,
                    side,
                    flaw: None,
                },
                original,
            }
            .file_name()
        };
        let files = [
            file(Side::Front, false),
            file(Side::Back, false),
            file(Side::Apart, false),
            file(Side::Front, true),
            file(Side::Back, true),
        ];
        // The name that fronts have always had, so that nobody has to download them again.
        assert_eq!(files[0], "0aeebaf5-7.webp");
        assert_eq!(files[1], "0aeebaf5-7-back.webp");
        assert_eq!(files[2], "0aeebaf5.jpg");
        assert_eq!(files[3], "0aeebaf5-7-original.png");
        assert_eq!(files[4], "0aeebaf5-7-back-original.png");
        // Until it is complete, a file has another ending.
        let unfinished = files
            .each_ref()
            .map(|file| Path::new(&file).with_extension("part"));
        assert_eq!(
            unfinished.into_iter().collect::<HashSet<_>>().len(),
            files.len()
        );
    }

    /// How far outside a card with round corners a point is.
    fn outside(radius: f32, x: u32, y: u32) -> f32 {
        let (x, y) = (x.min(671 - x) as f32 + 0.5, y.min(935 - y) as f32 + 0.5);
        vec2((radius - x).max(0.0), (radius - y).max(0.0)).length() - radius
    }

    #[test]
    fn only_the_corners_are_cut_off() {
        const BLACK: [u8; 4] = [20, 16, 16, 255];
        const WHITE: [u8; 4] = [250, 250, 248, 255];
        // Measured on Scryfall's scans.
        for (set, radius, behind, border) in [
            ("Alpha", 45.9, WHITE, BLACK),
            ("Beta", 28.8, WHITE, BLACK),
            ("Unlimited", 29.0, BLACK, WHITE),
            ("Reality Fracture", 32.0, BLACK, BLACK),
        ] {
            let mut picture = RgbaImage::from_fn(672, 936, |x, y| {
                image::Rgba(if outside(radius, x, y) > 0.0 {
                    behind
                } else {
                    border
                })
            });
            cut_corners(&mut picture);
            for (x, y, pixel) in picture.enumerate_pixels() {
                let outside = outside(radius, x, y);
                assert!(outside < 0.0 || pixel[3] < 255, "{set}: ({x}, {y}) is left");
                assert!(
                    outside > -3.0 || pixel[3] == 255,
                    "{set}: ({x}, {y}) is cut"
                );
            }
        }
    }

    /// It is a JPEG, in which the white behind the card blurs into the border.
    #[test]
    fn no_white_is_left_around_the_common_back() {
        let picture = RgbImage::from_fn(672, 936, |x, y| {
            // Measured on Scryfall's picture.
            image::Rgb(if outside(28.7, x, y) > 0.0 {
                [250, 249, 242]
            } else {
                [16, 12, 0]
            })
        });
        let mut jpeg = Cursor::new(Vec::new());
        picture.write_to(&mut jpeg, ImageFormat::Jpeg).unwrap();
        let picture = decode_card(jpeg.get_ref()).unwrap();
        let brightest = picture.pixels().iter().map(|pixel| pixel.r()).max();
        assert!(brightest < Some(60), "{brightest:?}");
    }
}

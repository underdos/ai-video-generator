//! Animated Still camera motion (US 71): pan, zoom, and parallax over one
//! image, spread over exactly the Scene's duration.
//!
//! The still is first scaled to twice the frame size, so the `zoompan`
//! crop moves in half-pixel steps of the output and the motion stays
//! smooth. Everything before `zoompan` runs on the single input frame, so
//! the blur and mask of the parallax layers are computed once per Scene.

/// The camera move of an Animated Still.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    /// Slow push in towards the centre.
    ZoomIn,
    /// Slow pull back from the centre.
    ZoomOut,
    /// The camera slides to the left.
    PanLeft,
    /// The camera slides to the right.
    PanRight,
    /// A sharp centre layer drifts over a blurred background layer that
    /// moves the other way, so the subject seems to stand in front.
    Parallax,
}

impl Motion {
    pub const ALL: [Motion; 5] = [
        Motion::ZoomIn,
        Motion::PanRight,
        Motion::Parallax,
        Motion::ZoomOut,
        Motion::PanLeft,
    ];

    /// The move for the Scene at `index`: neighbouring Scenes never share
    /// one.
    pub fn for_scene(index: usize) -> Motion {
        Self::ALL[index % Self::ALL.len()]
    }
}

/// How far a zoom travels (1.0 = the full frame).
const ZOOM: f64 = 0.15;
/// The fixed zoom a pan runs at; the slack around the frame is the pan's
/// travel.
const PAN_ZOOM: f64 = 1.12;

/// The filter chain that turns input `input` (one still image) into
/// `frames` frames of `motion` at `width` × `height`, labelled
/// `[v{index}]`.
pub(crate) fn scene_filter(
    input: usize,
    index: usize,
    motion: Motion,
    frames: u32,
    (width, height, fps): (u32, u32, u32),
) -> String {
    let (big_w, big_h) = (width * 2, height * 2);
    // Progress through the Scene, 0 → 1.
    let last = frames.saturating_sub(1).max(1);
    let p = format!("(on/{last})");
    let fill = format!(
        "[{input}:v]scale={big_w}:{big_h}:force_original_aspect_ratio=increase,\
         crop={big_w}:{big_h},setsar=1"
    );
    let zoompan = |z: &str, x: &str, y: &str| {
        format!("zoompan=z='{z}':x='{x}':y='{y}':d={frames}:s={width}x{height}:fps={fps}")
    };
    let centre_x = "(iw-iw/zoom)/2";
    let centre_y = "(ih-ih/zoom)/2";
    let tail = "setsar=1,format=yuv420p";
    match motion {
        Motion::ZoomIn => format!(
            "{fill},{},{tail}[v{index}]",
            zoompan(&format!("1+{ZOOM:.3}*{p}"), centre_x, centre_y)
        ),
        Motion::ZoomOut => format!(
            "{fill},{},{tail}[v{index}]",
            zoompan(
                &format!("{:.3}-{ZOOM:.3}*{p}", 1.0 + ZOOM),
                centre_x,
                centre_y
            )
        ),
        Motion::PanRight => format!(
            "{fill},{},{tail}[v{index}]",
            zoompan(
                &format!("{PAN_ZOOM:.3}"),
                &format!("(iw-iw/zoom)*{p}"),
                centre_y
            )
        ),
        Motion::PanLeft => format!(
            "{fill},{},{tail}[v{index}]",
            zoompan(
                &format!("{PAN_ZOOM:.3}"),
                &format!("(iw-iw/zoom)*(1-{p})"),
                centre_y
            )
        ),
        Motion::Parallax => {
            // A soft ellipse: opaque in the middle, fading out to the edges.
            let mask = format!(
                "color=c=black:s={}x{}:d=1:r=1,format=gray,\
                 geq=lum='255*clip((1-hypot((X-W/2)/(W*0.5),(Y-H/2)/(H*0.45)))*2.5,0,1)',\
                 scale={big_w}:{big_h}[mask{index}]",
                (width / 5).max(2),
                (height / 5).max(2),
            );
            let background = zoompan(
                &format!("{:.3}", PAN_ZOOM + 0.06),
                &format!("(iw-iw/zoom)*(1-{p})"),
                centre_y,
            );
            let foreground = zoompan(
                &format!("{PAN_ZOOM:.3}+0.06*{p}"),
                &format!("(iw-iw/zoom)*{p}"),
                centre_y,
            );
            format!(
                "{fill},split[bg{index}][fg{index}];{mask};\
                 [bg{index}]scale={width}:{height},gblur=sigma={blur},{background},\
                 setsar=1[bgz{index}];\
                 [fg{index}]format=yuva420p[fgy{index}];\
                 [fgy{index}][mask{index}]alphamerge,{foreground},setsar=1[fgz{index}];\
                 [bgz{index}][fgz{index}]overlay=format=auto,{tail}[v{index}]",
                blur = (width.min(height) / 90).max(2),
            )
        }
    }
}

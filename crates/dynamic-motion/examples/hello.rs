//! The smallest useful Dynamic Motion program.
//!
//! ```sh
//! cargo run --release --example hello                         # live preview
//! cargo run --release --example hello -- render -o out/hello.mp4
//! ```

use dynamic_motion::prelude::*;

fn main() {
    App::new()
        .composition(Composition::new("Hello", 1280, 720, 60.0, 150, |ctx| {
            let pop = ctx.spring(Spring::new().config(SpringConfig::wobbly()).delay(10.0));
            let fade = ctx.interpolate(&[120.0, 149.0], &[1.0, 0.0]);
            group([
                ctx.background(Paint::linear(
                    135.0,
                    [Color::hex("#0f172a"), Color::hex("#312e81")],
                )),
                text("Hello, world")
                    .font_size(110.0)
                    .weight(800)
                    .pos(ctx.center())
                    .scale(pop)
                    .opacity(fade),
            ])
        }))
        .run();
}

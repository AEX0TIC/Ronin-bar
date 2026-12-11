# Ronin Bar · Slint preview

The next interface for Ronin Bar, built with [Slint](https://slint.dev). It has the bar and the
media player so far; the rest of the popups come over one by one until it can replace the egui
interface (planned for 2.0).

- **`ui/`**: the whole look, in Slint markup with built-in animation. Change colours, spacing and
  motion here without touching Rust; the Slint extension for VS Code shows a live preview.
  - `look.slint`: the theme palette (filled from Ronin Bar's theme at start), motion timings, icons
  - `led.slint`: the LED board the song title runs along
  - `bar.slint`: the bar: Ronin mark, clock-and-media notch, CPU, memory, volume, battery
  - `player.slint`: the media player that opens from the notch
- **`src/main.rs`**: feeds the interface live readings and carries out its clicks. The Windows side
  is the same code the egui bar uses (`crates/app/src`), shared file for file.

## How it draws

DirectX 12 through wgpu (Slint's `femtovg-wgpu` renderer), on the power-saving graphics card, the
same route as the egui bar. If DirectX 12 cannot start on a PC, the preview starts itself again with
`--gl` and draws with OpenGL instead. To try OpenGL directly: `ronin-bar-slint --gl`.

## Try it (Windows)

Quit Ronin Bar first (Settings → Quit the bar), then from the repository:

```
cargo run --release -p ronin-bar-slint
```

It uses your Ronin Bar theme, reserves the top of the screen like the real bar, and lets it go when
you close it (Alt+F4 with the bar focused, or end it in Task Manager).

Slint is used under its Royalty-free Desktop licence, which asks for credit: "Made with Slint".

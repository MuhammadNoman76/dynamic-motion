# The dmotion command

Inside a project that has `dynamic-motion` installed, run it as `npx dmotion …`. The first
run downloads the renderer for the platform (Windows x64, Linux x64, macOS) and caches
it; nothing else needs to be installed for it.

## Commands

```sh
npx dmotion list    <entry>                 # compositions: id, size, fps, length
npx dmotion still   <entry> [id] --frame N -o out/frame.png
npx dmotion render  <entry> [id] -o out/video.mp4
npx dmotion dev     <entry> [id]            # live preview window with hot reload (needs a display)
npx dmotion bench   <entry> [id]            # render speed without encoding
npx dmotion transcribe <audio or video>     # speech to captions (Whisper, runs locally)
npx dynamic-motion new <name> --react       # scaffold a project
npx dmotion skill install                   # copy this skill into .claude/skills
```

`<entry>` is the file that calls `registerRoot`, usually `src/index.tsx`. Without an
`id`, the first composition is used.

## Render options

| Option | Meaning |
|--------|---------|
| `-o, --output FILE` | Output file. The extension picks the format: `.mp4` (H.264), `.webm` (VP9), `.mov` (ProRes), `.gif`. Default `out/<id>.mp4`. |
| `--codec NAME` | `h264`, `h265`, `vp9`, `av1`, `prores`, `prores4444`, `gif`, `png` (a folder of frames). |
| `--frames A-B` | Render only this range, for example `0-59`. |
| `--scale S` | Resolution multiplier: `0.5` for drafts, `2` for 4K from a 1080p composition. |
| `--props JSON\|file` | Override the composition's props: `--props '{"title": "Hi"}'` or `--props data.json`. |
| `--transparent` | Transparent background. Use with `prores4444`, `vp9`/`.webm`, `png` or `gif`. |
| `--motion-blur [N]` | Motion blur from N sub-frames (default 8). Slower by about that factor. |
| `--crf N` | Quality; lower is better and larger. |
| `--no-audio` | Leave the soundtrack out. |
| `-j N` | Render threads. Default: all cores. |
| `-q` | No progress output. |

`still` takes `--frame N`, `-o file.png`, `--scale`, `--props`, `--transparent`.

On Windows `cmd.exe`, JSON for `--props` needs double quotes escaped; putting the JSON in
a file and passing its path is simpler.

## Common formats

| Use | Composition size | Notes |
|-----|------------------|-------|
| Landscape video | 1920×1080, 30 fps | Default choice. |
| Vertical (Shorts, Reels, TikTok) | 1080×1920, 30 fps | Keep text inside the middle 80%. |
| Square | 1080×1080, 30 fps | |
| GIF | any, then `--scale 0.5 -o out.gif` | Keep it short; GIFs get large. |
| Overlay for an editor | any, `--transparent -o out.mov --codec prores4444` | |

## Transcribing

```sh
npx dmotion transcribe talk.mp4                 # writes talk.captions.json, one caption per word
npx dmotion transcribe talk.mp4 --model small --language ur --srt talk.srt
```

Models: `tiny`, `base` (default), `small`, `medium`, `large-v3`, `large-v3-turbo`; add
`.en` for English-only versions, which are faster. The model is downloaded on first use.
On Windows x64 the Whisper program is downloaded too; on macOS and Linux install
whisper.cpp first (`brew install whisper-cpp`).

## Troubleshooting

| Message or symptom | Cause and fix |
|--------------------|---------------|
| `cannot run ffmpeg` | FFmpeg is not on PATH. Install it, or render a still or `--codec png` instead. |
| `HTML layers need Chrome, Chromium or Edge` | No browser found. Install one or set `DMOTION_CHROME` to its executable. In a container also set `DMOTION_CHROME_NO_SANDBOX=1`. |
| `… need react-dom` | A browser-rendered component is used. Run `npm install react-dom`. |
| `no composition "X"` | The id is wrong; run `npx dmotion list <entry>`. |
| `… did not call registerRoot()` | The entry file must call `registerRoot(Root)`. |
| `<div> is an HTML element and can only be used inside <Html>` | HTML was used among native nodes. Wrap it in `<Html>` or use native nodes. |
| `Text "…" must be wrapped in <Text>` | A bare string was placed in a group. |
| `interpolate: inputRange must be strictly increasing` | Two equal or descending input values. |
| Text or shapes in the top-left corner | `x` and `y` were not set. |
| An animation overshoots or runs backwards before it starts | `interpolate` without clamping. |
| Wrong font | Call `loadGoogleFont` or `loadFont`, and use the family name it provides. |
| Very slow render | Frames with `<Html>` or web components need a browser capture each. Use native nodes where possible, mark unchanging layers `animated={false}`, and layers without sound `silent`. |
| The video is silent | Sound needs FFmpeg, a supported output (`mp4`, `webm`, `mov`; not `gif` or `png`), and `<Audio>`/`<Video>` nodes that are on screen in the rendered range. |

// Imported media files resolve to their path, ready to be used as `src`:
//
//   /// <reference types="@dynamic-motion/react/assets" />
//   import logo from './logo.png';
//   <Image src={logo} />
declare module '*.png' { const src: string; export default src; }
declare module '*.jpg' { const src: string; export default src; }
declare module '*.jpeg' { const src: string; export default src; }
declare module '*.webp' { const src: string; export default src; }
declare module '*.gif' { const src: string; export default src; }
declare module '*.svg' { const src: string; export default src; }
declare module '*.mp4' { const src: string; export default src; }
declare module '*.mov' { const src: string; export default src; }
declare module '*.webm' { const src: string; export default src; }
declare module '*.mp3' { const src: string; export default src; }
declare module '*.wav' { const src: string; export default src; }
declare module '*.m4a' { const src: string; export default src; }
declare module '*.ogg' { const src: string; export default src; }
declare module '*.ttf' { const src: string; export default src; }
declare module '*.otf' { const src: string; export default src; }
// Text files are imported as strings, handy for `<Html css={styles}>`.
declare module '*.css' { const text: string; export default text; }
declare module '*.html' { const text: string; export default text; }
declare module '*.riv' { const src: string; export default src; }
declare module '*.srt' { const text: string; export default text; }
declare module '*.vtt' { const text: string; export default text; }

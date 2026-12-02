import { createElement, useMemo, type ReactElement } from 'react';
import { useCurrentFrame, useVideoConfig } from './core/context.js';
import { Group, Text } from './nodes/components.js';
import type { TextProps } from './nodes/types.js';

/** A stretch of speech. Usually one word, or one subtitle line when read from a file. */
export interface Caption {
  text: string;
  startMs: number;
  endMs: number;
  /** How sure the speech recogniser was, `0..1`, when known. */
  confidence?: number | null;
}

export interface CaptionToken {
  text: string;
  startMs: number;
  endMs: number;
}

/** Captions that are shown together. */
export interface CaptionPage {
  text: string;
  startMs: number;
  endMs: number;
  tokens: CaptionToken[];
}

function parseTime(value: string): number {
  // 00:01:02,345 (SRT) or 01:02.345 / 00:01:02.345 (WebVTT)
  const match = /^(?:(\d+):)?(\d{1,2}):(\d{1,2})[.,](\d{1,3})$/.exec(value.trim());
  if (!match) throw new Error(`Cannot read caption time ${JSON.stringify(value)}`);
  const [, h, m, s, ms] = match;
  return ((Number(h ?? 0) * 60 + Number(m)) * 60 + Number(s)) * 1000 + Number(ms!.padEnd(3, '0'));
}

function parseCues(input: string): Caption[] {
  const captions: Caption[] = [];
  const blocks = input.replace(/^﻿/, '').replace(/\r/g, '').split(/\n{2,}/);
  for (const block of blocks) {
    const lines = block.split('\n').filter((l) => l.trim() !== '');
    const at = lines.findIndex((l) => l.includes('-->'));
    if (at < 0) continue;
    const [from, rest] = lines[at]!.split('-->');
    const to = (rest ?? '').trim().split(/\s+/)[0] ?? '';
    const text = lines
      .slice(at + 1)
      .join('\n')
      // Drop markup such as <i>, <b> and WebVTT voice/timestamp tags.
      .replace(/<[^>]+>/g, '')
      .trim();
    if (text) captions.push({ text, startMs: parseTime(from!), endMs: parseTime(to) });
  }
  return captions;
}

/** Read SubRip (`.srt`) subtitles. */
export function parseSrt(input: string): Caption[] {
  return parseCues(input);
}

/** Read WebVTT (`.vtt`) subtitles. */
export function parseVtt(input: string): Caption[] {
  const body = input.replace(/^﻿?WEBVTT[^\n]*\n/, '');
  return parseCues(body.replace(/(^|\n\n)(NOTE|STYLE|REGION)[^\n]*\n(?:[^\n]+\n?)*/g, '$1'));
}

function formatTime(ms: number): string {
  const total = Math.max(0, Math.round(ms));
  const pad = (v: number, n = 2) => String(v).padStart(n, '0');
  return `${pad(Math.floor(total / 3_600_000))}:${pad(Math.floor(total / 60_000) % 60)}:${pad(
    Math.floor(total / 1000) % 60,
  )},${pad(total % 1000, 3)}`;
}

/** Write captions (or pages) as SubRip (`.srt`). */
export function serializeSrt(captions: readonly (Caption | CaptionPage)[]): string {
  return captions
    .map((c, i) => `${i + 1}\n${formatTime(c.startMs)} --> ${formatTime(c.endMs)}\n${c.text.trim()}\n`)
    .join('\n');
}

/**
 * Convert a speech-to-text transcript to captions. Understands the JSON written by
 * whisper.cpp (`--output-json`, ideally with `--max-len 1` for word timing) and the
 * `verbose_json` response of OpenAI's transcription API (with word timestamps when
 * requested, otherwise segments).
 */
export function whisperToCaptions(transcript: unknown): Caption[] {
  const t = transcript as Record<string, any>;
  if (Array.isArray(t?.transcription)) {
    return t.transcription
      .map((item: any) => ({
        text: String(item.text ?? ''),
        startMs: Number(item.offsets?.from ?? 0),
        endMs: Number(item.offsets?.to ?? 0),
      }))
      .filter((c: Caption) => c.text.trim() !== '');
  }
  const seconds = (list: any[], key: string): Caption[] =>
    list
      .map((item) => ({
        text: String(item[key] ?? ''),
        startMs: Math.round(Number(item.start) * 1000),
        endMs: Math.round(Number(item.end) * 1000),
        ...(typeof item.probability === 'number' ? { confidence: item.probability } : {}),
      }))
      .filter((c) => c.text.trim() !== '');
  if (Array.isArray(t?.words)) return seconds(t.words, 'word');
  if (Array.isArray(t?.segments)) return seconds(t.segments, 'text');
  throw new Error('Unrecognised transcript: expected whisper.cpp JSON or an OpenAI verbose_json response');
}

export interface CaptionPageOptions {
  captions: readonly Caption[];
  /**
   * Words that start within this many milliseconds of the first word of a page share the
   * page. Small values give one-word "TikTok" captions, large values whole sentences.
   * Default 1200.
   */
  combineWithinMs?: number;
  /** Start a new page before it grows beyond this many characters. */
  maxChars?: number;
}

/** Group word-level captions into pages that are shown together. */
export function createCaptionPages(options: CaptionPageOptions): CaptionPage[] {
  const { captions, combineWithinMs = 1200, maxChars = Infinity } = options;
  const pages: CaptionPage[] = [];
  let current: CaptionPage | null = null;
  for (const caption of captions) {
    const word = caption.text.replace(/\s+/g, ' ').trim();
    if (!word) continue;
    const fits =
      current !== null &&
      caption.startMs - current.startMs < combineWithinMs &&
      current.text.length + 1 + word.length <= maxChars;
    if (!current || !fits) {
      current = { text: '', startMs: caption.startMs, endMs: caption.endMs, tokens: [] };
      pages.push(current);
    }
    current.text = current.text ? `${current.text} ${word}` : word;
    current.endMs = Math.max(current.endMs, caption.endMs);
    current.tokens.push({ text: word, startMs: caption.startMs, endMs: caption.endMs });
  }
  // A page stays on screen until the next one starts unless there is a real pause.
  for (let i = 0; i < pages.length - 1; i++) {
    const gap = pages[i + 1]!.startMs - pages[i]!.endMs;
    if (gap > 0 && gap < 400) pages[i]!.endMs = pages[i + 1]!.startMs;
  }
  return pages;
}

export interface ActiveCaption {
  page: CaptionPage;
  /** Index of the page. */
  index: number;
  /** Index of the token being spoken, or of the last one spoken. `-1` before the first. */
  activeToken: number;
  /** `0..1` through the page. */
  progress: number;
}

/** The page that is on screen at `timeMs`, if any. */
export function captionAt(pages: readonly CaptionPage[], timeMs: number): ActiveCaption | null {
  for (let index = 0; index < pages.length; index++) {
    const page = pages[index]!;
    if (timeMs < page.startMs) return null;
    if (timeMs >= page.endMs) continue;
    let activeToken = -1;
    for (let i = 0; i < page.tokens.length; i++) {
      if (timeMs >= page.tokens[i]!.startMs) activeToken = i;
    }
    const length = Math.max(page.endMs - page.startMs, 1);
    return { page, index, activeToken, progress: (timeMs - page.startMs) / length };
  }
  return null;
}

/** The caption page for the current frame. Works in native and in web components. */
export function useCaption(pages: readonly CaptionPage[]): ActiveCaption | null {
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  return captionAt(pages, (frame / fps) * 1000);
}

export interface CaptionsProps extends Omit<TextProps, 'text' | 'children' | 'glyph' | 'reveal'> {
  /** Word-level captions (from `whisperToCaptions`) or subtitle lines (from `parseSrt`). */
  captions: readonly Caption[];
  /** See `createCaptionPages`. Default 1200. */
  combineWithinMs?: number;
  maxChars?: number;
  /** Color of the word being spoken. */
  highlightColor?: string;
  /** Color of words that have not been spoken yet. Default: the fill color. */
  upcomingColor?: string;
  /** How much the spoken word grows, e.g. `1.12`. Default `1` (no pop). */
  highlightScale?: number;
  /** Shift every caption by this many milliseconds. */
  offsetMs?: number;
}

/**
 * Subtitles with the spoken word highlighted, drawn as native text. Place it where the
 * captions should sit and pass word-level captions:
 *
 * ```tsx
 * <Captions captions={whisperToCaptions(transcript)} x={960} y={900} fontSize={64}
 *           fontWeight={800} highlightColor="#facc15" stroke="#000" strokeWidth={8} />
 * ```
 */
export function Captions(props: CaptionsProps): ReactElement | null {
  const {
    captions,
    combineWithinMs,
    maxChars,
    highlightColor = '#facc15',
    upcomingColor,
    highlightScale = 1,
    offsetMs = 0,
    ...text
  } = props;
  const frame = useCurrentFrame();
  const { fps } = useVideoConfig();
  const pages = useMemo(
    () => createCaptionPages({ captions, combineWithinMs, maxChars }),
    [captions, combineWithinMs, maxChars],
  );
  const active = captionAt(pages, (frame / fps) * 1000 - offsetMs);
  if (!active) return null;

  // Which token each character of the page belongs to (spaces belong to none).
  const owner: number[] = [];
  active.page.tokens.forEach((token, i) => {
    if (i > 0) owner.push(-1);
    for (const _ of token.text) owner.push(i);
  });
  const { stroke, strokeWidth, lineJoin, shadow, glow, ...rest } = text;
  const base = { fontSize: 64, fontWeight: 800, ...rest };
  const style = (color: boolean) => ({ index }: { index: number }) => {
    const token = owner[index] ?? -1;
    if (token === active.activeToken) {
      return color ? { color: highlightColor, scale: highlightScale } : { scale: highlightScale };
    }
    if (color && token > active.activeToken && upcomingColor) return { color: upcomingColor };
    return undefined;
  };
  const front = createElement(Text, { key: 'fill', ...base, glyph: style(true) }, active.page.text);
  if (!stroke) {
    return createElement(Text, { ...base, shadow, glow, glyph: style(true) }, active.page.text);
  }
  // The outline goes behind the letters so it frames them instead of eating into them.
  const back = createElement(
    Text,
    {
      key: 'outline',
      ...base,
      fill: null,
      stroke,
      strokeWidth: strokeWidth ?? 8,
      lineJoin: lineJoin ?? 'round',
      shadow,
      glow,
      glyph: style(false),
    },
    active.page.text,
  );
  return createElement(Group, null, back, front);
}

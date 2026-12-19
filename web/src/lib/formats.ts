// The film formats (SPEC 5, Format; settings.rs film_format): the frame's
// size, for Ratio's shape. Frame finding has the same sizes (frames.rs).

export type FilmFormat = '35mm' | '645' | '6x6' | '6x7' | '6x8' | '6x9' | '4x5';

/** Each format, its key's label, and the picture's length along the film
 *  over its height across it (120 pictures are 56 mm across). */
export const FORMATS: { id: FilmFormat; label: string; shape: number }[] = [
  { id: '35mm', label: '35', shape: 36 / 24 },
  { id: '645', label: '645', shape: 41.5 / 56 },
  { id: '6x6', label: '6x6', shape: 1 },
  { id: '6x7', label: '6x7', shape: 70 / 56 },
  { id: '6x8', label: '6x8', shape: 76 / 56 },
  { id: '6x9', label: '6x9', shape: 84 / 56 },
  { id: '4x5', label: '4x5', shape: 120 / 96 },
];

/** A format's shape, width over height, as a box along the film shows it. */
export const shapeOf = (f: FilmFormat): number => FORMATS.find((x) => x.id === f)?.shape ?? 1.5;

/** A format's picture across the film, in millimeters (frames.rs). */
export const acrossMm = (f: FilmFormat): number => (f === '35mm' ? 24 : f === '4x5' ? 96 : 56);

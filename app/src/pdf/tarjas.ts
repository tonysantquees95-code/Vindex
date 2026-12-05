// Tarjas da ferramenta Censurar: retângulos em fração da página como ela aparece (0 a 1, de cima para baixo). Lógica pura.
export interface Tarja { p: number; x: number; y: number; w: number; h: number }
export const MAX_TARJAS = 300;
const fracao = (n: unknown): number | null => (typeof n === "number" && Number.isFinite(n) ? Math.min(1, Math.max(0, n)) : null);

/** Tarja do ponto A ao ponto B (a pessoa pode arrastar para qualquer lado). Devolve null se for só um toque. */
export function tarjaEntre(p: number, ax: number, ay: number, bx: number, by: number): Tarja | null {
  const x = fracao(Math.min(ax, bx))!, y = fracao(Math.min(ay, by))!;
  const w = fracao(Math.max(ax, bx))! - x, h = fracao(Math.max(ay, by))! - y;
  return w < 0.01 || h < 0.005 ? null : { p, x, y, w, h };
}

/** Lê o JSON guardado no campo; descarta o que não é válido. */
export function lerTarjas(valor: unknown): Tarja[] {
  let lista: unknown;
  try { lista = JSON.parse(String(valor || "[]")); } catch { return []; }
  if (!Array.isArray(lista)) return [];
  const r: Tarja[] = [];
  for (const t of lista.slice(0, MAX_TARJAS) as Partial<Tarja>[]) {
    const p = Number(t?.p), x = fracao(t?.x), y = fracao(t?.y), w = fracao(t?.w), h = fracao(t?.h);
    if (Number.isInteger(p) && p >= 1 && x !== null && y !== null && w && h) r.push({ p, x, y, w, h });
  }
  return r;
}

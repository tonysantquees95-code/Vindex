// Busca, recentes e favoritos das ferramentas de PDF. Fica só no aparelho (nada vai para o servidor).

const CHAVE_FAVORITAS = "vindex.pdf.favoritas";
const CHAVE_RECENTES = "vindex.pdf.recentes";
export const MAX_RECENTES = 4;

/** "Págínas" e "paginas" são a mesma busca. */
export const semAcento = (t: string): string => t.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();

/** Todas as palavras digitadas precisam aparecer no nome ou na explicação; quem bate no nome vem primeiro. */
export function buscar<T extends { nome: string; texto: string }>(lista: T[], termo: string): T[] {
  const palavras = semAcento(termo).split(/\s+/).filter(Boolean);
  if (!palavras.length) return lista;
  const tem = (t: string) => palavras.every((p) => semAcento(t).includes(p));
  const noNome = lista.filter((x) => tem(x.nome));
  return [...noNome, ...lista.filter((x) => !noNome.includes(x) && tem(`${x.nome} ${x.texto}`))];
}

export function lerLista(bruto: string | null): string[] {
  try { const l: unknown = JSON.parse(bruto ?? "[]"); return Array.isArray(l) ? l.filter((x): x is string => typeof x === "string") : []; } catch { return []; }
}
export const comRecente = (lista: string[], id: string): string[] => [id, ...lista.filter((x) => x !== id)].slice(0, MAX_RECENTES);
export const alternarNa = (lista: string[], id: string): string[] => (lista.includes(id) ? lista.filter((x) => x !== id) : [...lista, id]);

const ler = (chave: string): string[] => { try { return lerLista(localStorage.getItem(chave)); } catch { return []; } };
const gravar = (chave: string, l: string[]): void => { try { localStorage.setItem(chave, JSON.stringify(l)); } catch { /* sem armazenamento: vale só agora */ } };
export const lerFavoritas = (): string[] => ler(CHAVE_FAVORITAS);
export const lerRecentes = (): string[] => ler(CHAVE_RECENTES);
export const gravarFavoritas = (l: string[]): void => gravar(CHAVE_FAVORITAS, l);
export const anotarRecente = (id: string): void => gravar(CHAVE_RECENTES, comRecente(lerRecentes(), id));

/** Leva o item da posição `de` para a posição `para`. */
export function mover<T>(lista: T[], de: number, para: number): T[] {
  if (de === para || de < 0 || para < 0 || de >= lista.length || para >= lista.length) return lista;
  const l = [...lista];
  const [x] = l.splice(de, 1);
  l.splice(para, 0, x!);
  return l;
}

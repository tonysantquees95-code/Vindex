// Atualização do Vlop Clean: pergunta ao servidor da Mayvis AI qual é a versão mais nova e compara com a que está instalada.
export interface InfoVersao { numero: number; tag: string; notas: string; tamanho: number; sha256: string; url: string }

/** Número do build (run do CI) gravado no app na hora de compilar. 0 = desenvolvimento/demonstração. */
export const BUILD: number = (() => {
  const bruto = (import.meta as unknown as { env?: Record<string, string> }).env?.VITE_BUILD;
  const n = Number(bruto);
  return Number.isInteger(n) && n > 0 ? n : 0;
})();

export const haNovaVersao = (instalada: number, nova: number | undefined | null): boolean => instalada > 0 && !!nova && nova > instalada;

/** Passou tempo suficiente desde a última conferência? */
export const precisaConferir = (ultimo: number, agora: number, horas = 6): boolean => !ultimo || agora - ultimo >= horas * 3_600_000 || agora < ultimo;

/** Repositórios aceitos na transição de nomes: o novo e o antigo (o servidor pode mandar qualquer um dos dois por um tempo). */
export const REPOS_DO_VLOP = ["vlop-clean", "Vindex-"];
const ARQUIVOS_DO_VLOP = ["Vindex.apk", "VindexSetup.exe", "Vindex.deb", "VlopClean.apk", "VlopCleanSetup.exe", "VlopClean.deb"];
export interface OpcoesVersao {
  /** nomes de repositório (sem o dono) aceitos; padrão: os do Vlop Clean, novo e antigo */
  repos?: string[];
  /** nomes de arquivo aceitos; sem isto, qualquer `.apk` (apps da suíte, conferidos também pela assinatura no Android) */
  arquivos?: string[];
  /** Mayvis AI (repositório privado): o servidor entrega endereço assinado do GitHub, válido por poucos minutos */
  enderecoAssinado?: boolean;
}

/**
 * Valida o que veio do servidor antes de usar. Só aceita
 * https://github.com/tonysantquees95-code/<repositório esperado>/releases/download/<tag>/<arquivo esperado>,
 * com SHA-256 obrigatório: sem o código de conferência, a versão é recusada (nada de baixar no escuro).
 */
export function versaoValida(v: unknown, opcoes: OpcoesVersao = {}): InfoVersao | null {
  if (!v || typeof v !== "object") return null;
  const o = v as Record<string, unknown>;
  if (typeof o.numero !== "number" || !Number.isInteger(o.numero) || typeof o.url !== "string") return null;
  if (typeof o.sha256 !== "string" || !/^[0-9a-f]{64}$/i.test(o.sha256)) return null;
  let u: URL;
  try { u = new URL(o.url); } catch { return null; }
  if (u.protocol !== "https:" || u.username || u.password || u.port) return null;
  const partes = u.pathname.split("/").filter(Boolean).map((x) => { try { return decodeURIComponent(x); } catch { return x; } });
  const arquivo = partes[partes.length - 1] ?? "";
  const arquivos = opcoes.arquivos ?? (opcoes.repos ? undefined : ARQUIVOS_DO_VLOP);
  const arquivoOk = arquivos ? arquivos.some((a) => a.toLowerCase() === arquivo.toLowerCase()) : /\.apk$/i.test(arquivo);
  if (!arquivoOk) return null;
  const assinado = opcoes.enderecoAssinado && u.hostname.toLowerCase().endsWith(".githubusercontent.com");
  if (!assinado) {
    const repos = (opcoes.repos ?? REPOS_DO_VLOP).map((r) => r.toLowerCase());
    const [dono, repo, releases, download, tag] = partes;
    if (u.hostname !== "github.com" || u.search || u.hash || partes.length !== 6) return null;
    if (dono !== "tonysantquees95-code" || !repos.includes((repo ?? "").toLowerCase())) return null;
    if (releases !== "releases" || download !== "download" || !tag) return null;
  }
  return {
    numero: o.numero, tag: String(o.tag ?? ""), notas: String(o.notas ?? "").slice(0, 600), tamanho: Number(o.tamanho) || 0,
    sha256: o.sha256.toLowerCase(), url: o.url,
  };
}

export type AppDoVindexial = "vindex-android" | "vindex-windows" | "vindex-linux";
export const appDoVindexial = (plataforma: string, sistema?: string): AppDoVindexial => (plataforma === "android" ? "vindex-android" : sistema === "linux" ? "vindex-linux" : "vindex-windows");

const REPOSITORIO = "tonysantquees95-code/vlop-clean";

/** Plano B: pergunta direto ao GitHub (o repositório do Vlop Clean é público), caso o servidor da Mayvis AI não responda. */
export async function versaoDoGithub(app: AppDoVindexial): Promise<InfoVersao | null> {
  const r = await fetch(`https://api.github.com/repos/${REPOSITORIO}/releases/latest`, { cache: "no-store", headers: { Accept: "application/vnd.github+json" } });
  if (!r.ok) return null;
  const o = (await r.json()) as { tag_name?: string; body?: string; assets?: { name?: string; size?: number; digest?: string; browser_download_url?: string }[] };
  const m = /^v?1\.(\d+)$/.exec(o.tag_name ?? "");
  const esperado = app === "vindex-android" ? ["Vindex.apk", "VlopClean.apk"] : app === "vindex-linux" ? ["Vindex.deb", "VlopClean.deb"] : ["VindexSetup.exe", "VlopCleanSetup.exe"];
  const arq = (o.assets ?? []).find((a) => esperado.includes(a.name ?? ""));
  if (!m || !arq) return null;
  const dig = String(arq.digest ?? "");
  return versaoValida({ numero: Number(m[1]), tag: o.tag_name, notas: o.body, tamanho: arq.size, sha256: dig.toLowerCase().startsWith("sha256:") ? dig.slice(7) : "", url: arq.browser_download_url });
}

export async function procurarVersao(servidor: string, app: AppDoVindexial): Promise<InfoVersao | null> {
  try {
    const r = await fetch(`${servidor}/atualizacao?app=${app}`, { cache: "no-store" });
    if (r.ok) { const v = versaoValida(await r.json()); if (v) return v; }
  } catch { /* cai para o GitHub */ }
  try {
    const v = await versaoDoGithub(app);
    if (v) return v;
  } catch { /* sem internet */ }
  throw new Error("Não consegui consultar as atualizações agora. Confira a internet e tente de novo.");
}

// Última versão de cada app da suíte, pelo servidor da Mayvis AI (com o GitHub como plano B).

import { SERVIDOR } from "./conta";
import { versaoValida } from "./atualizacao";
import { ultimaVersao, type VersaoPublicada } from "./suite";

const APP_NO_SERVIDOR: Record<string, string> = {
  "tech.vetorial.vindex": "vindex-android", "tech.vetorial.vortex": "vortex-android", "tech.vetorial.velox": "velox-android", "tech.vetorial.vyntem": "vyntem-android", "tech.vetorial.drive": "drive-android", "tech.vetorial.vetogoshi": "vetogoshi-android", "com.tonimarques.sextafeira": "venus",
};

/** Repositório de cada app da suíte: nome novo e antigo, para aceitar o endereço que o servidor mandar na transição. */
const REPOS_POR_PACOTE: Record<string, string[]> = {
  "tech.vetorial.vindex": ["vlop-clean", "Vindex-"],
  "tech.vetorial.vortex": ["royalhub", "Vortex"],
  "tech.vetorial.velox": ["15-browser", "velox-gaming-search"],
  "tech.vetorial.vyntem": ["vyntenial", "Vyntem"],
  "tech.vetorial.drive": ["vetorial-drive", "Vetorial-Drive"],
  "com.tonimarques.sextafeira": ["mayvis-ai", "Venus-core"],
};

/** Pergunta primeiro ao servidor da Mayvis AI (guarda cópia e serve a Mayvis AI, que é privada); os públicos têm o GitHub como plano B. */
export async function versaoDaSuite(pacote: string, repo: string): Promise<VersaoPublicada | null> {
  const id = APP_NO_SERVIDOR[pacote];
  if (id) {
    try {
      const r = await fetch(`${SERVIDOR}/atualizacao?app=${id}`, { cache: "no-store" });
      if (r.ok) {
        const v = versaoValida(await r.json(), { repos: REPOS_POR_PACOTE[pacote] ?? [], enderecoAssinado: pacote === "com.tonimarques.sextafeira" });
        if (v) return v;
      }
    } catch { /* cai para o GitHub */ }
  }
  if (pacote === "com.tonimarques.sextafeira") return null;
  return ultimaVersao(repo).catch(() => null);
}

import type { Motor } from "./tipos";
import { nomeDoArquivo } from "../formato";
import { EXTENSOES_DO_LEITOR } from "../leitor/formatos";

/** Imprime uma página HTML com o diálogo de impressão do Windows, sem abrir janela nova. */
export function imprimirNaJanela(html: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const f = document.createElement("iframe");
    f.setAttribute("aria-hidden", "true");
    f.style.cssText = "position:fixed;right:0;bottom:0;width:0;height:0;border:0;visibility:hidden";
    f.onload = () => {
      try {
        f.contentWindow?.focus(); f.contentWindow?.print();
        window.setTimeout(() => { f.remove(); resolve(); }, 1500);
      } catch (e) { f.remove(); reject(e instanceof Error ? e : new Error("Não consegui abrir a impressão.")); }
    };
    document.body.appendChild(f);
    f.srcdoc = html;
  });
}

/** Computador (Windows e Linux): fala com o motor em Rust pelo comando "motor" do Tauri. */
export async function motorTauri(): Promise<Motor> {
  const { invoke } = await import("@tauri-apps/api/core");
  const { open } = await import("@tauri-apps/plugin-dialog");
  const c = <T>(comando: string, args: Record<string, unknown> = {}) => invoke<T>("motor", { comando, args });
  // o CSS usa para corrigir detalhes do navegador embutido do Linux
  if (/linux/i.test(navigator.userAgent)) document.documentElement.dataset.so = "linux";
  return {
    plataforma: "windows",
    sistema: /linux/i.test(navigator.userAgent) ? "linux" : "windows",
    recursos: { extrair: true, defender: true, inicializacao: true, desempenho: true, abrirPasta: true, leitor: true, compartilhar: false, abrirArquivos: true, arquivosSuspeitos: true, verificarApps: false, suite: false, permissoes: false, atualizaSozinho: true, desinstalar: true, restosDeProgramas: true, desinstalarSilencioso: true },
    diagnostico: (processos = 8) => c("diagnostico", { processos }),
    video: () => c("video"),
    otimizarTudo: (simulacao = false) => c("otimizar_tudo", { simulacao }),
    escolherPasta: async () => {
      const r = await open({ directory: true, multiple: false });
      return typeof r === "string" ? r : null;
    },
    varrer: (raizes) => c("varrer", { raizes }),
    duplicados: (raizes, min_bytes = 1024) => c("duplicados", { raizes, min_bytes }),
    gigantes: (raizes, min_bytes = 500 * 1024 * 1024, parado_dias = 90) => c("gigantes", { raizes, min_bytes, parado_dias }),
    organizarCategorias: (raizes, simulacao) => c("organizar_categorias", { raizes, simulacao }),
    aplicarRegras: (raizes, regras, simulacao) => c("aplicar_regras", { raizes, regras, simulacao }),
    duplicadoParaQuarentena: (raizes, manter, simulacao) => c("duplicados_para_quarentena", { raizes, manter, simulacao }),
    desfazer: (movidos) => c("desfazer", { movidos }),
    alvosDeLimpeza: () => c("alvos_limpeza"),
    planejarLimpeza: (alvos) => c("planejar_limpeza", { alvos }),
    executarLimpeza: (alvos, simulacao = false) => c("executar_limpeza", { alvos, simulacao }),
    otimizarMemoria: () => c("otimizar_memoria"),
    painel: { estado: async () => ({ ligado: await invoke<boolean>("widget_aberto"), permissao: true }), alternar: async () => ({ ligado: await invoke<boolean>("widget_alternar"), permissao: true }) },
    pastasConhecidas: () => c("pastas_conhecidas"),
    escolherArquivo: async () => {
      const r = await open({ multiple: false, filters: [{ name: "Arquivos compactados", extensions: ["zip", "7z", "rar", "tar", "gz", "tgz", "bz2", "xz", "tbz2", "txz", "cbz", "cbr", "jar"] }] });
      return typeof r === "string" ? r : null;
    },
    escolherItens: async () => {
      const r = await open({ multiple: true, directory: false });
      return Array.isArray(r) ? r : typeof r === "string" ? [r] : [];
    },
    listarCompactado: (origem, senha) => c("listar_arquivo", { origem, senha: senha ?? "" }),
    pastaSugerida: (origem) => c("pasta_sugerida", { origem }),
    extrair: (origem, destino, senha, selecionados) => c("extrair", { origem, destino, senha: senha ?? "", ...(selecionados ? { selecionados } : {}) }),
    compactar: (origens, destino, formato, senha) => c("compactar", { origens, destino, formato, senha: senha ?? "" }),
    progressoArquivo: () => c("progresso_arquivo"),
    cancelarArquivo: async () => { await c("cancelar_arquivo"); },
    inicioPeloMenu: () => invoke("argumento_inicial"),
    documentos: {
      pedido: async () => { const i = await invoke<{ modo: string; arquivo: string } | null>("argumento_inicial"); return i?.modo === "abrir" ? { caminho: i.arquivo, nome: nomeDoArquivo(i.arquivo), externo: false } : null; },
      escolher: async () => {
        const p = await open({ multiple: false, filters: [{ name: "Documentos", extensions: EXTENSOES_DO_LEITOR }] });
        return typeof p === "string" ? { caminho: p, nome: nomeDoArquivo(p), externo: false } : null;
      },
      ler: async (caminho) => new Uint8Array(await invoke<ArrayBuffer>("ler_bytes", { caminho })),
      gravar: async (caminho, dados) => { await invoke("gravar_bytes", dados, { headers: { caminho: encodeURIComponent(caminho) } }); },
      salvarCopia: async (dados, nome) => {
        const { save } = await import("@tauri-apps/plugin-dialog");
        const alvo = await save({ defaultPath: nome });
        if (!alvo) return null;
        await invoke("gravar_bytes", dados, { headers: { caminho: encodeURIComponent(alvo) } });
        return alvo;
      },
      imprimirHtml: (html) => imprimirNaJanela(html)
    },
    armazenamentos: () => c("explorar_armazenamentos"),
    listarPasta: (caminho, ocultos = false) => c("explorar_listar", { caminho, ocultos }),
    recentes: (raizes, limite = 60) => c("explorar_recentes", { raizes, limite }),
    colecao: (raizes, categoria, limite = 200) => c("explorar_colecao", { raizes, categoria, limite }),
    buscarNome: (caminho, texto) => c("explorar_buscar", { caminho, texto }),
    novaPasta: (caminho, nome) => c("explorar_nova_pasta", { caminho, nome }),
    renomear: (caminho, nome) => c("explorar_renomear", { caminho, nome }),
    paraLixeira: (caminhos) => c("explorar_lixeira", { caminhos }),
    apagarDeVez: (caminhos) => c("explorar_apagar", { caminhos }),
    quarentenas: (raizes) => c("explorar_quarentenas", { raizes }),
    abrirPasta: (caminho) => invoke("abrir_pasta", { caminho }),
    abrirArquivo: (caminho) => invoke("abrir_arquivo", { caminho }),
    abrirLink: (url) => invoke("abrir_link", { url }),
    estadoProtecao: () => c("seguranca_estado"),
    defenderVarrer: (pasta) => c("defender_varrer", { pasta: pasta ?? "" }),
    verificarArquivos: (raizes) => c("verificar_arquivos", { raizes }),
    programasIniciais: () => c("programas_iniciais"),
    inicializacao: () => c("inicializacao_analisar"),
    definirInicio: (local, nome, ligado) => c("inicializacao_definir", { local, nome, ligado }),
    discos: () => c("discos_listar"),
    analisarDisco: (letra) => c("disco_analisar", { letra }),
    otimizarDisco: (letra) => c("disco_otimizar", { letra }),
    ramEstado: (quantos = 8) => c("ram_estado", { quantos }),
    verificarHosts: () => c("verificar_hosts"),
    permissoes: async () => [],
    pedirPermissao: async () => undefined,
    abrirConfiguracao: async () => undefined,
    verificarApps: async () => ({ analisados: 0, achados: [] }),
    appsDaSuite: async () => [],
    instalarDaSuite: async () => { throw new Error("Só no Android."); },
    verificarApks: async () => ({ analisados: 0, achados: [] }),
    appsInstalados: async () => [],
    programas: () => c("programas_listar"),
    desinstalarPrograma: (id, silencioso) => c("programas_desinstalar", { id, silencioso }),
    limparRestos: (id) => c("programas_limpar_restos", { id }),
    detalhesPrograma: async (_id, local) => { if (local) await invoke("abrir_pasta", { caminho: local }); },
    instalarAtualizacao: (url, sha256) => invoke("instalar_atualizacao", { url, sha256 }),
    baixarAtualizacao: (url, sha256, tamanho) => invoke("baixar_atualizacao", { url, sha256, tamanho }),
    progressoAtualizacao: () => invoke("progresso_atualizacao"),
    instalarBaixada: () => invoke("instalar_atualizacao_baixada")
  };
}

// Os produtos da Vetorial Tech que aparecem na vitrine do PDFácil. Só entram os que já estão no site público.
export const SITE = "https://venus-servidor.tonysantquees95.workers.dev";

export type Selo = "gratis" | "teste" | "breve";
export interface AppDaSuite {
  id: string; nome: string; frase: string; pontos: string[]; selo: Selo; seloTexto: string;
  pagina: string; botao: string; icone: string; cores: [string, string]; plataformas: string;
}

/** Os grátis vêm primeiro: é o que a pessoa pode usar agora. */
export const SUITE: AppDaSuite[] = [
  { id: "velox", nome: "15 Browser", frase: "O navegador gamer, rápido e sem anúncios.", pontos: ["Bloqueio de anúncios e rastreadores", "Cofre de senhas e favoritos sincronizados", "Modo gamer com barra de atalhos"], selo: "gratis", seloTexto: "Grátis", pagina: `${SITE}/velox.html`, botao: "Usar o 15 Browser grátis", icone: "suite/velox.png", cores: ["#0e7490", "#1d4ed8"], plataformas: "Android e Windows" },
  { id: "vyntem", nome: "Vyntenial", frase: "Suas finanças com inteligência artificial.", pontos: ["Lance gastos escrevendo ou fotografando a nota", "Veja para onde vai o seu dinheiro", "Converse com a IA sobre as suas contas"], selo: "gratis", seloTexto: "Grátis", pagina: `${SITE}/vyntem.html`, botao: "Usar o Vyntenial grátis", icone: "suite/vyntem.png", cores: ["#047857", "#a16207"], plataformas: "Android e Windows" },
  { id: "venus", nome: "Mayvis AI", frase: "A assistente que cuida do seu negócio.", pontos: ["Atende os clientes no WhatsApp", "Cuida do estoque e cria a sua loja", "Faz os seus posts para as redes"], selo: "teste", seloTexto: "7 dias grátis", pagina: `${SITE}/`, botao: "Conhecer a Mayvis AI", icone: "suite/venus.png", cores: ["#be185d", "#6d28d9"], plataformas: "Android, Windows e web" },
  { id: "vindex", nome: "Vlop Clean", frase: "Cuida do seu aparelho e dos seus arquivos.", pontos: ["Saúde do aparelho e limpeza", "Leitor e editor de PDF, Word e Excel", "Cofre de senhas cifrado"], selo: "teste", seloTexto: "7 dias grátis", pagina: `${SITE}/vindex.html`, botao: "Conhecer o Vlop Clean", icone: "suite/vindex.png", cores: ["#0891b2", "#a21caf"], plataformas: "Android e Windows" },
  { id: "vortex", nome: "RoyalHub", frase: "Seus jogos retrô num só lugar.", pontos: ["Acha e organiza os seus jogos", "Emulação embutida", "Saves guardados na nuvem"], selo: "teste", seloTexto: "7 dias grátis", pagina: `${SITE}/vortex.html`, botao: "Conhecer o RoyalHub", icone: "suite/vortex.png", cores: ["#c2410c", "#6d28d9"], plataformas: "Android e Windows" },
];
